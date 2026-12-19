//! One loopback consumer. Reads and writes are non-blocking on the game
//! thread. A slow editor can hold one frame and never stalls the simulation.
use std::{cell::RefCell, io::{Read,Write,ErrorKind},net::{TcpListener,TcpStream,Ipv4Addr}};

thread_local! { static FEED:RefCell<Option<Feed>>=const{RefCell::new(None)}; }

struct Feed {
    socket:TcpListener,
    peer:Option<TcpStream>,
    hello:usize,
    bytes:Vec<u8>,
    sent:usize,
}

impl Feed {
    fn open(port:u16)->std::io::Result<Self> {
        let socket=TcpListener::bind((Ipv4Addr::LOCALHOST,port))?;
        socket.set_nonblocking(true)?;
        Ok(Self{socket,peer:None,hello:0,bytes:Vec::new(),sent:0})
    }

    fn update(&mut self,mut apply:impl FnMut(u8))->std::io::Result<()> {
        if self.peer.is_none() {
            if let Ok((peer,_))=self.socket.accept() {
                peer.set_nonblocking(true)?;
                peer.set_nodelay(true)?;
                self.peer=Some(peer);
                self.hello=0;
                self.bytes.clear();
                self.sent=0;
            }
        }
        let Some(peer)=&mut self.peer else {return Ok(());};
        let mut commands=[0u8;32];
        match peer.read(&mut commands) {
            Ok(0)=>return Err(ErrorKind::UnexpectedEof.into()),
            Ok(n)=>for &op in &commands[..n] {
                if self.hello<8 {
                    if op!=b"UZORCAM1"[self.hello] {return Err(ErrorKind::InvalidData.into());}
                    self.hello+=1;
                } else if (1..=13).contains(&op) {apply(op);}
            },
            Err(e) if e.kind()==ErrorKind::WouldBlock=>{},
            Err(e)=>return Err(e),
        }
        if self.sent < self.bytes.len() {
            match peer.write(&self.bytes[self.sent..]) {
                Ok(0)=>return Err(ErrorKind::WriteZero.into()),
                Ok(n)=>self.sent+=n,
                Err(e) if e.kind()==ErrorKind::WouldBlock=>{},
                Err(e)=>return Err(e),
            }
        }
        Ok(())
    }

    fn ready(&self)->bool { self.peer.is_some() && self.hello==8 && self.sent==self.bytes.len() }
}

pub fn process(apply:impl FnMut(u8)) {
    FEED.with(|cell|if let Some(feed)=cell.borrow_mut().as_mut(){
        if feed.update(apply).is_err(){feed.peer=None;}
    });
}

#[no_mangle]
pub extern "C" fn courier_link(port:i32)->i32 {
    FEED.with(|cell|{
        let mut slot=cell.borrow_mut();
        match port {
            -1=>i32::from(slot.as_ref().is_some_and(Feed::ready)),
            0=>{*slot=None;0},
            1024..=65535=>match Feed::open(port as u16) {
                Ok(feed)=>{*slot=Some(feed);1}
                Err(_)=>-1,
            },
            _=>-1,
        }
    })
}

/// # Safety
/// Unreal supplies exactly 768 x 432 readable BGRA8 pixels on the game thread.
#[no_mangle]
pub unsafe extern "C" fn courier_frame(ptr:*const u8) {
    if ptr.is_null(){return;}
    FEED.with(|cell|{
        let mut slot=cell.borrow_mut();
        let Some(feed)=slot.as_mut().filter(|v|v.ready()) else{return;};
        let pixels=unsafe {std::slice::from_raw_parts(ptr,768*432*4)};
        feed.bytes.clear();
        feed.sent=0;
        feed.bytes.extend(b"UZORCAM1");
        super::RUN.with(|run|for v in run.borrow().1 {
            feed.bytes.extend(v.to_le_bytes());
        });
        feed.bytes.extend_from_slice(pixels);
    })
}
