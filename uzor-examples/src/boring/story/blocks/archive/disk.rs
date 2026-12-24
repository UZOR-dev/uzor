//! UZCHAT01 | manifest byte count (u32 LE) | UTF-8 manifest | CRC32 LE |
//! ordered media, each followed by its CRC32 LE. Read only bounded slices.
//! The native decoder opens a Blob slice directly, without extraction.
use super::*;
use std::io::{self,Read,Write,Seek,SeekFrom};
use std::path::PathBuf;
use std::fs::{File,OpenOptions};
use std::time::{SystemTime,UNIX_EPOCH};

const MAGIC:&[u8;8]=b"UZCHAT01";
const MAX_MANIFEST:usize=2*1024*1024;

#[derive(Clone)]
pub(in crate::boring::story::blocks) struct Source{
    pub(in crate::boring::story::blocks) path:PathBuf,
    part:Option<(u64,u64,String)>,
}
impl Source{
    pub(in crate::boring::story::blocks) fn from_file(path:PathBuf)->Self{Self{path,part:None}}
    pub(in crate::boring::story::blocks) fn slice(&self)->Value{json!(self.part)}
}
impl Library{
    pub(super) fn run(&mut self,job:impl FnOnce()->Result<Outcome,String>+Send+'static){
        let (tx,rx)=std::sync::mpsc::channel();
        self.task=Some(rx);
        std::thread::spawn(move||{let _=tx.send(job());});
    }
}
pub(super) fn folder()->Result<PathBuf,String>{
    std::env::var_os("UZOR_BORING_CHAT_DIR").map(PathBuf::from).or_else(||
        std::env::var_os("UZOR_BORING_MEDIA_DIR").map(|d|PathBuf::from(d).join("chats")))
        .filter(|p|p.is_absolute()).ok_or_else(||"Не задана папка чатов".into())
}
pub(super) fn recent()->Vec<String>{
    let Ok(items)=folder().and_then(|p|std::fs::read_dir(p).map_err(|e|e.to_string()))else{return vec![]};
    let mut names:Vec<_>=items.flatten().filter(|e|e.file_type().is_ok_and(|f|f.is_file()))
        .filter_map(|e|e.file_name().into_string().ok())
        .filter(|s|s.ends_with(".uzchat")&&s.starts_with("Chat-")).collect();
    names.sort_unstable_by(|a,b|b.cmp(a));names.truncate(5);
    names
}
fn filename()->String{
    let ms=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let mut year=1970;
    let mut day=ms/86400000;
    let leap=|y|y%4==0&&(y%100!=0||y%400==0);
    while day>=365+leap(year) as u128{day-=365+leap(year) as u128;year+=1;}
    let mut month=1;
    for days in [31,28+leap(year) as u128,31,30,31,30,31,31,30,31,30,31]{
        if day<days{break}
        day-=days;month+=1;
    }
    format!("Chat-{year}-{month:02}-{:02}-{:02}{:02}{:02}-{:03}Z.uzchat",day+1,
        ms/3600000%24,ms/60000%60,ms/1000%60,ms%1000)
}
fn transfer(input:&mut File,mut n:u64,out:&mut impl Write)->io::Result<u32>{
    let mut hasher=crc32fast::Hasher::new();
    let mut buf=vec![0u8;256*1024];
    while n>0{
        let len=n.min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..len])?;
        hasher.update(&buf[..len]);
        out.write_all(&buf[..len])?;
        n-=len as u64;
    }
    Ok(hasher.finalize())
}
pub(super) fn write(chat:&mut Chat,sources:Vec<(u16,Source)>)->Result<Outcome,String>{
    let dir=folder()?;
    let mut files=Vec::new();
    for (id,s) in sources{
        let mut file=File::open(&s.path).map_err(|_|format!("Не найден исходный файл блока {id}"))?;
        let len=file.metadata().map_err(|e|e.to_string())?.len();
        let (start,size,ext)=s.part.unwrap_or_else(||(0,len,
            s.path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()));
        if start>len||size>len-start||file.seek(SeekFrom::Start(start)).is_err(){
            return Err(format!("Не удалось прочитать вложение {id}"))
        }
        files.push(file);
        chat.assets.push(Asset{id,size,ext});
    }
    let bytes=serde_json::to_vec(&chat).map_err(|e|e.to_string())?;
    if bytes.len()>MAX_MANIFEST{return Err("Слишком большой заголовок чата".into())}
    chat.check()?;
    let name=filename();
    let save=||->io::Result<()>{
        std::fs::create_dir_all(&dir)?;
        let dest=dir.join(&name);
        let temp=dir.join(format!("{name}.part"));
        let mut out=OpenOptions::new().write(true).create_new(true).open(&temp)?;
        out.write_all(MAGIC)?;
        out.write_all(&(bytes.len() as u32).to_le_bytes())?;
        out.write_all(&bytes)?;
        out.write_all(&crc32fast::hash(&bytes).to_le_bytes())?;
        for (mut file,a) in files.into_iter().zip(&chat.assets){
            let hash=transfer(&mut file,a.size,&mut out)?;
            out.write_all(&hash.to_le_bytes())?;
        }
        out.sync_all()?;
        drop(out);
        if dest.exists(){return Err(io::Error::from(io::ErrorKind::AlreadyExists))}
        std::fs::rename(temp,dest)
    };
    save().map_err(|e|format!("Не удалось сохранить чат · {e}"))?;
    Ok(Outcome::Saved(name,chat.assets.len()))
}
pub(super) fn ranges(path:&str,chat:&Chat,mut offset:u64)->BTreeMap<u16,Source>{
    chat.assets.iter().map(|a|{
        let s=Source{path:PathBuf::from(path),part:Some((offset,a.size,a.ext.clone()))};
        offset+=a.size+4;
        (a.id,s)
    }).collect()
}
pub(super) fn read(path:PathBuf)->Result<Outcome,String>{
    fn u32le(f:&mut File)->io::Result<u32>{
        let mut buf=[0;4];f.read_exact(&mut buf)?;Ok(u32::from_le_bytes(buf))
    }
    let mut file=File::open(&path).map_err(|_|"Не удалось открыть чат")?;
    let valid=||INVALID.to_string();
    let io=|_:io::Error|valid();
    let mut magic=[0;8];file.read_exact(&mut magic).map_err(io)?;
    let len=u32le(&mut file).map_err(io)? as usize;
    if &magic!=MAGIC||len>MAX_MANIFEST{return Err(valid())}
    let mut bytes=vec![0;len];
    file.read_exact(&mut bytes).map_err(io)?;
    if crc32fast::hash(&bytes)!=u32le(&mut file).map_err(io)?{return Err(valid())}
    let chat:Chat=serde_json::from_slice(&bytes).map_err(|_|valid())?;
    let offset=len as u64+16;
    let mut left=file.metadata().map_err(io)?.len().checked_sub(offset).ok_or_else(valid)?;
    if left>LIMIT+48*4||chat.assets.len()>48{return Err(valid())}
    for a in &chat.assets{
        if a.size==0||a.size>left||left-a.size<4{return Err(valid())}
        left-=a.size+4;
        if transfer(&mut file,a.size,&mut io::sink()).map_err(io)?!=u32le(&mut file).map_err(io)?{
            return Err(format!("Повреждено вложение {}. Текущий чат оставлен открытым",a.id))
        }
    }
    if left!=0{return Err(valid())}
    Ok(Outcome::Opened(path.to_str().ok_or("Недопустимый путь")?.to_owned(),chat,offset))
}
