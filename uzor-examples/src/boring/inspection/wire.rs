//! The operator chooses transports. A document can never start a helper.
use super::*;
use std::{io::{self,BufRead,BufReader,Read,Write},process::{Child,Command,Stdio},
    sync::mpsc::{self,Receiver,SyncSender},thread,time::Duration};
use uzor_framework::parity::Lab;

pub(super) fn program(path:&Path)->Command{
    let mut cmd=Command::new(path);
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd
}

fn read_message(src:&mut impl BufRead)->Result<Value,String>{
    let mut buf=Vec::new();
    src.take(64<<20).read_until(b'\n',&mut buf).map_err(err)?;
    if buf.last()!=Some(&b'\n'){return Err("guest disconnected or exceeded message limit".into())}
    serde_json::from_slice(&buf).map_err(err)
}

pub(super) struct Pipe {
    child:Child,
    tx:Option<SyncSender<Value>>,
    rx:Receiver<Result<Value,String>>,
}
impl Pipe {
    fn start(exe:&Path)->Result<Self,String>{
        let mut child=program(exe).arg("--stdio").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(err)?;
        let mut input=child.stdin.take().ok_or("no child input")?;
        let mut output=BufReader::new(child.stdout.take().ok_or("no child output")?);
        let (tx,commands)=mpsc::sync_channel::<Value>(1);
        let (results,rx)=mpsc::sync_channel(1);
        thread::spawn(move || {
            for request in commands {
                let r=writeln!(input,"{request}").and_then(|_|input.flush()).map_err(err)
                    .and_then(|_|read_message(&mut output));
                let stop=r.is_err();
                if results.send(r).is_err() || stop {break}
            }
        });
        Ok(Self{child,tx:Some(tx),rx})
    }
}
impl Drop for Pipe {
    fn drop(&mut self){
        // Close stdin to signal EOF to the selected adapter. Never terminate
        // a caller's binary or an unrelated desktop instance.
        self.tx.take();
        let _=self.child.try_wait();
    }
}

pub(super) enum Session { Local(Box<Lab>,bool), External(Pipe) }
impl Session {
    pub fn new(c:&Value,guest:Option<&Path>)->Result<Self,String>{
        if let Some(exe)=guest {return Ok(Self::External(Pipe::start(exe)?))}
        let rows=c["component"]==panel::COMPONENT;
        if !rows && c["component"]!="settings" {return Err("component needs an explicit guest".into())}
        let lab=if rows{Lab::with_factory(panel::factory)}else{Lab::default()};
        Ok(Self::Local(Box::new(lab),rows))
    }
    pub fn request(&mut self,mut req:Value)->Result<Value,String>{
        req["version"]=json!(1);
        let r=match self {
            Self::Local(_,true) if req["op"]=="capabilities"=>json!({"version":1,"capabilities":[
                "nodes","actions","routes","reset","time"],"synthetic":true,"effects":"recorder",
                "fixture":"rows-1","value_classes":["fixture"],"input_source":"uzor-dev"}),
            Self::Local(lab,_)=>lab.command(req),
            Self::External(pipe)=>{
                pipe.tx.as_ref().ok_or("closed guest")?.try_send(req).map_err(err)?;
                pipe.rx.recv_timeout(Duration::from_secs(30)).map_err(err)??
            }
        };
        if r["version"]!=1 {return Err("guest did not return v1".into())}
        Ok(r)
    }
    pub fn load(&mut self,c:&Value,images:bool)->Result<Value,String>{
        let r=self.request(json!({"op":"load","case":c,"images":images}))?;
        complete(&r)?;
        if r["case_id"]!=c["id"] || r["position"]!=0 {return Err("unexpected guest case or position".into())}
        Ok(r)
    }
    pub fn inspect(&mut self)->Result<Value,String>{self.request(json!({"op":"inspect","images":true}))}
}

pub(super) fn complete(r:&Value)->Result<(),String>{
    if !array(&r["missing"]).is_empty(){return Err(format!("missing evidence {}",r["missing"]))}
    if r["inspection"]["truncated"]==true || r["inspection"]["dropped_frames"].as_u64().unwrap_or(0)>0 {
        return Err("guest reported truncated evidence".into())
    }
    Ok(())
}

pub(super) fn stdio()->Result<(),String>{
    let mut session=Session::new(&panel::example(false),None)?;
    let mut input=io::stdin().lock();
    let mut out=io::stdout().lock();
    while !input.fill_buf().map_err(err)?.is_empty() {
        let q=read_message(&mut input)?;
        let r=(||{
            if q["version"]!=1 {return Err("unsupported version".to_owned())}
            if q["op"]=="load" {session=Session::new(&q["case"],None)?;}
            session.request(q)
        })().unwrap_or_else(|e|json!({"version":1,"status":"incomplete","missing":[e]}));
        writeln!(out,"{r}").and_then(|_|out.flush()).map_err(err)?;
    }
    Ok(())
}

/// Serve exactly one isolated HUS replay of this in-memory component. Only the
/// operator-selected HUS receives the ephemeral port. No command starts a guest.
pub(super) fn mount(case:Value,guest:Option<PathBuf>,trace:PathBuf)->Result<u16,String>{
    use std::net::{Ipv4Addr,TcpListener};
    let listener=TcpListener::bind((Ipv4Addr::LOCALHOST,0)).map_err(err)?;
    let port=listener.local_addr().map_err(err)?.port();
    listener.set_nonblocking(true).map_err(err)?;
    thread::spawn(move ||->Result<(),String>{
        let mut log=fs::OpenOptions::new().create_new(true).write(true).open(trace).map_err(err)?;
        let start=std::time::Instant::now();
        let (mut socket,_)=loop{
            match listener.accept(){
                Ok(pair)=>break pair,
                Err(e) if e.kind()==io::ErrorKind::WouldBlock && start.elapsed()<Duration::from_secs(12)=>
                    thread::sleep(Duration::from_millis(12)),
                Err(e)=>return Err(err(e))
            }
        };
        drop(listener);
        // Accepted sockets inherit the listening socket's nonblocking flag on Windows.
        // A HUS checkpoint can spend time encoding planes before sending its next step.
        socket.set_nonblocking(false).map_err(err)?;
        socket.set_read_timeout(Some(Duration::from_secs(10))).map_err(err)?;
        socket.set_write_timeout(Some(Duration::from_secs(10))).map_err(err)?;
        let mut reader=BufReader::new(socket.try_clone().map_err(err)?);
        let mut s=Session::new(&case,guest.as_deref())?;
        let mut current=Value::Null;
        for _ in 0..256{
            if reader.fill_buf().map_err(err)?.is_empty(){break}
            let q=read_message(&mut reader)?;
            writeln!(log,"request {}",q["op"]).map_err(err)?;
            match q["op"].as_str(){
                Some("load") if q["case"]==case && current.is_null()=>{
                    if guest.is_some(){explore::negotiate(&mut s,&case)?;}
                }
                Some("step") if !current.is_null()=>{
                    let index=current["position"].as_u64().ok_or("missing position")? as usize;
                    explore::permission(&current,&case["steps"][index])?;
                }
                _=>return Err("unexpected HUS request".into()),
            }
            current=s.request(q)?;
            let bytes=format!("{current}\n");
            writeln!(log,"response {} {} {}",current["position"],current["status"],bytes.len()).map_err(err)?;
            socket.write_all(bytes.as_bytes()).map_err(err)?;
        }
        Ok(())
    });
    Ok(port)
}
