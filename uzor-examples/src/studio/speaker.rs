//! A reusable PCM queue. Only the pump touches WinMM handles. The edit
//! thread can replace an interval without reopening the playback device.
use std::sync::{Arc,Mutex,atomic::{AtomicBool,AtomicUsize,Ordering}};
use std::thread::JoinHandle;

type Frame=[i16;2];
const SIZE:usize=480;
const DEPTH:usize=3;

struct Tape {
    data:Vec<Frame>,
    at:usize,
    repeat:bool,
    shots:Vec<(Vec<Frame>,usize)>,
    blend:bool,
    last:Frame,
}

impl Tape {
    fn read(&mut self,out:&mut [Frame])->usize{
        let mut count=0;
        for pair in out.iter_mut(){
            if self.at==self.data.len(){
                if !self.repeat{break;}
                self.at=0;
            }
            let mut p=self.data[self.at];
            self.at+=1;
            if self.blend&&count<96{
                for (v,prev) in p.iter_mut().zip(self.last){
                    *v=((prev as i32*(96-count as i32)+*v as i32*count as i32)/96) as i16;
                }
            }
            for (voice,i) in &mut self.shots{
                if let Some(q)=voice.get(*i){
                    for k in 0..2{p[k]=p[k].saturating_add(q[k]);}
                    *i+=1;
                }
            }
            *pair=p;
            count+=1;
        }
        self.blend=false;
        if count>0{self.last=out[count-1];}
        self.shots.retain(|(v,i)|*i<v.len());
        count
    }
}


pub(super) struct Speaker{
    tape:Arc<Mutex<Tape>>,
    done:Arc<AtomicBool>,
    count:Arc<AtomicUsize>,
    played:Arc<AtomicUsize>,
    job:Option<JoinHandle<()>>,
}

impl Speaker{
    pub fn open(data:Vec<Frame>,repeat:bool)->Option<Self>{
        if data.is_empty(){return None;}
        let tape=Arc::new(Mutex::new(Tape{data,at:0,repeat,shots:Vec::new(),blend:false,last:[0;2]}));
        let done=Arc::new(AtomicBool::new(false));
        let count=Arc::new(AtomicUsize::new(0));
        let played=Arc::new(AtomicUsize::new(0));
        let completed=played.clone();
        let (play,stop,counter)=(tape.clone(),done.clone(),count.clone());
        let (tx,rx)=std::sync::mpsc::sync_channel(1);
        let job=std::thread::Builder::new().name("studio-pcm".into()).spawn(move||{
            pump(&play,&stop,&counter,&completed,tx);
        }).ok()?;
        let player=Self{tape,done,count,played,job:Some(job)};
        rx.recv().ok().filter(|v|*v).map(|_|player)
    }
    pub fn patch(&self,first:usize,data:&[Frame],blend:bool){
        if let Ok(mut tape)=self.tape.lock(){
            let end=(first+data.len()).min(tape.data.len());
            if end>first{
                tape.data[first..end].copy_from_slice(&data[..end-first]);
                tape.blend|=blend;
            }
        }
    }
    pub fn shot(&self,data:Vec<Frame>){
        if let Ok(mut tape)=self.tape.lock(){
            if tape.shots.len()>=8{tape.shots.remove(0);}
            tape.shots.push((data,0));
        }
    }
    pub fn submitted(&self)->usize{self.count.load(Ordering::Relaxed)}
    pub fn elapsed(&self)->Option<u64>{
        let n=self.played.load(Ordering::Relaxed);
        // A failed device must not freeze the visual transport.
        if self.job.as_ref().is_some_and(JoinHandle::is_finished){
            let t=self.tape.lock().ok()?;
            if t.repeat || n<t.data.len(){return None;}
        }
        Some(n as u64)
    }
}
impl Drop for Speaker{
    fn drop(&mut self){
        self.done.store(true,Ordering::Release);
        if let Some(job)=self.job.take(){let _=job.join();}
    }
}

type Handle=*mut std::ffi::c_void;
#[repr(C,packed(2))]
struct Format{tag:u16,channels:u16,rate:u32,bytes:u32,align:u16,bits:u16,extra:u16}
#[repr(C)]
struct Header{
    data:*mut u8,len:u32,recorded:u32,user:usize,flags:u32,loops:u32,next:*mut Header,reserved:usize,
}
#[link(name="winmm")]
extern "system"{
    fn waveOutOpen(handle:*mut Handle,id:u32,format:*const Format,callback:usize,instance:usize,flags:u32)->u32;
    fn waveOutPrepareHeader(h:Handle,hdr:*mut Header,n:u32)->u32;
    fn waveOutWrite(h:Handle,hdr:*mut Header,n:u32)->u32;
    fn waveOutReset(h:Handle)->u32;
    fn waveOutUnprepareHeader(h:Handle,hdr:*mut Header,n:u32)->u32;
    fn waveOutClose(h:Handle)->u32;
}
#[link(name="kernel32")]
extern "system"{
    fn CreateEventW(attr:Handle,manual:i32,initial:i32,name:*const u16)->Handle;
    fn WaitForSingleObject(event:Handle,timeout:u32)->u32;
    fn CloseHandle(h:Handle)->i32;
}

fn pump(tape:&Mutex<Tape>,stop:&AtomicBool,count:&AtomicUsize,played:&AtomicUsize,
        ready:std::sync::mpsc::SyncSender<bool>){
    use std::ptr::{null,null_mut,addr_of};
    let format=Format{tag:1,channels:2,rate:48000,bytes:192000,align:4,bits:16,extra:0};
    let mut device=null_mut();
    let size=std::mem::size_of::<Header>() as u32;
    // SAFETY: this thread alone owns the event, device and pinned storage.
    // A queued header is never modified until the driver sets WHDR_DONE.
    // On teardown reset returns in-flight headers before unprepare/free.
    unsafe{
        let event=CreateEventW(null_mut(),0,0,null());
        if event.is_null(){return;}
        if waveOutOpen(&mut device,u32::MAX,&format,event as usize,0,0x50000)!=0{
            CloseHandle(event);
            return;
        }
        let mut samples:[Box<[Frame;SIZE]>;DEPTH]=std::array::from_fn(|_|Box::new([[0;2];SIZE]));
        let mut headers:Box<[Header;DEPTH]>=Box::new(std::array::from_fn(|i|Header{
            data:samples[i].as_mut_ptr().cast(),len:(SIZE*4) as u32,recorded:0,user:0,
            flags:0,loops:0,next:null_mut(),reserved:0,
        }));
        let list=headers.as_mut_ptr();
        let mut prepared=0;
        while prepared<DEPTH && waveOutPrepareHeader(device,list.add(prepared),size)==0{
            prepared+=1;
        }
        let mut queued=[false;DEPTH];
        let mut slot=0;
        let mut ending=false;
        let mut notify=Some(ready);
        while prepared==DEPTH && !stop.load(Ordering::Acquire){
            let h=list.add(slot);
            if queued[slot]{
                if addr_of!((*h).flags).read_volatile()&1==0{
                    WaitForSingleObject(event,20);
                    continue;
                }
                queued[slot]=false;
                played.fetch_add((*h).len as usize/4,Ordering::Relaxed);
            }
            if !ending{
                let Ok(mut t)=tape.lock() else{break};
                let n=t.read(&mut samples[slot][..]);
                drop(t);
                if n>0{
                    (*h).len=(n*4) as u32;
                    if waveOutWrite(device,h,size)!=0{break;}
                    queued[slot]=true;
                    count.fetch_add(n,Ordering::Relaxed);
                    if let Some(tx)=notify.take(){let _=tx.send(true);}
                }
                ending=n<SIZE;
            }
            if ending && !queued.iter().any(|b|*b){break;}
            slot=(slot+1)%DEPTH;
        }
        waveOutReset(device);
        let mut returned=true;
        for i in 0..prepared{
            returned &= waveOutUnprepareHeader(device,list.add(i),size)==0;
        }
        if waveOutClose(device)==0{CloseHandle(event);}
        if !returned{
            std::mem::forget(headers);
            std::mem::forget(samples);
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn updating_one_buffer_preserves_the_clock_and_wraps_a_monitor_voice(){
        let mut t=Tape{data:vec![[75,-75];800],at:0,repeat:true,shots:Vec::new(),blend:false,last:[0;2]};
        let mut out=[[0;2];SIZE];
        assert_eq!(t.read(&mut out),SIZE);
        t.data[480..].fill([120,-120]);
        t.blend=true;
        t.shots.push((vec![[10,11];400],0));
        assert_eq!(t.read(&mut out),SIZE);
        assert_eq!(out[0],[85,-64]);
        assert_eq!(out[250],[130,-109]);
        assert_eq!(out[320],[85,-64]);
        assert_eq!(out[460],[75,-75]);
        assert_eq!(t.at,160);
        assert!(t.shots.is_empty());
    }
}
