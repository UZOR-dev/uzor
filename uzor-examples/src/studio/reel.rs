//! Frame sources and the common programme painter. Input paths only come
//! from the launch directory. A clip can seek independently of its siblings.
use super::{err, File, Path, PathBuf, Read, Seek, SeekFrom, Value, json};
use std::collections::BTreeMap;
use std::cell::RefCell;
use uzor::{Rect,render::{RenderContext, TextAlign, TextBaseline}};
use uzor_framework::production::edit::{Clip, Film, Pose};

pub(super) const WIDTH:u32=1920;
pub(super) const HEIGHT:u32=1080;

pub(super) struct Reel {
    pub film:Film,
    pub root:PathBuf,
    files:BTreeMap<String,File>,
    #[cfg(all(feature="studio-web",target_arch="wasm32"))]
    packed:Option<std::rc::Rc<Packed>>,
    // At most the current decoded images are retained. The same source can
    // be used at two different times within one frame.
    images:BTreeMap<(String,u32),Vec<u8>>,
    pub selected:usize,
    pub hidden:u8,
    thumbnails:RefCell<BTreeMap<u32,Vec<u8>>>,
}

pub(super) fn compile(score:&Value,frames:u32)->Result<Film,String>{
    let f:Film=serde_json::from_value(score["film"].clone()).map_err(err)?;
    f.validate(frames)?;
    Ok(f)
}

/// Cut an edit without baking new rounded endpoints. The two slices share
/// the same transform and sample clocks. A join only removes this boundary.
pub(super) fn splice(score:&mut Value,film:&Film,i:usize,at:u32,join:bool)->Result<(),String>{
    let c=&film.clips[i];
    let [a,b]=c.span;
    let [offset,length]=c.slice.unwrap_or([0,b-a]);
    let clips=score["film"]["clips"].as_array_mut().ok_or("missing clips")?;
    if join{
        let same=|mut v:Value|{
            for k in ["span","slice","id"] {v.as_object_mut().unwrap().remove(k);}
            v
        };
        // Other layers may sit between neighbours in the saved clip list.
        let (j,next)=film.clips.iter().enumerate().find(|(j,next)|{
            next.track==c.track&&next.span[0]==b&&next.slice==Some([offset+b-a,length])
                &&same(clips[i].clone())==same(clips[*j].clone())
        }).ok_or("select the left part of an unchanged split")?;
        clips[i]["span"]=json!([a,next.span[1]]);
        if offset==0 && next.span[1]-a==length {clips[i].as_object_mut().unwrap().remove("slice");}
        clips.remove(j);
    }else{
        if at<=a||at>=b{return Err("move inside the selected clip".into());}
        let name=(1..=257).map(|k|format!("split_{k}"))
            .find(|name|!film.clips.iter().any(|c|&c.id==name)).ok_or("too many cuts")?;
        let mut rhs=clips[i].clone();
        rhs["id"]=json!(name);
        rhs["span"]=json!([at,b]);
        rhs["slice"]=json!([offset+at-a,length]);
        clips[i]["span"]=json!([a,at]);
        clips[i]["slice"]=json!([offset,length]);
        clips.insert(i+1,rhs);
    }
    Ok(())
}

impl Reel {
    pub fn open(root:&Path,score:&Value,frames:u32)->Result<Self,String>{
        let film=compile(score,frames)?;
        let mut files=BTreeMap::new();
        for (id,spec) in &film.sources {
            let path=root.join(format!("{id}.rgba"));
            let file=File::open(&path).map_err(|why|format!("{id}: {why}"))?;
            let n=spec.width as u64*spec.height as u64*4*spec.frames as u64;
            if file.metadata().map_err(err)?.len()!=n {return Err(format!("media length mismatch: {id}"));}
            files.insert(id.clone(),file);
        }
        let mut reel=Self{film,root:root.into(),files,images:BTreeMap::new(),selected:0,thumbnails:RefCell::default(),
            hidden:score["hiddenLayers"].as_u64().unwrap_or(0) as u8,
            #[cfg(all(feature="studio-web",target_arch="wasm32"))]
            packed:None};
        reel.seek(0)?;
        Ok(reel)
    }

    pub fn invalidate(&mut self){self.thumbnails.get_mut().clear();}

    /// Render the actual programme on a separate seek cursor. No preview
    /// operation changes the monitor, playback clock or current image set.
    pub fn thumbnail(&self,c:&mut dyn RenderContext,b:Rect,frame:u32,fps:u32)->Result<(),String>{
        if c.image_painter().is_none(){return Ok(());}
        let mut cache=self.thumbnails.borrow_mut();
        if !cache.contains_key(&frame){
            let mut reader=Self{film:self.film.clone(),root:self.root.clone(),files:BTreeMap::new(),hidden:self.hidden,
                #[cfg(all(feature="studio-web",target_arch="wasm32"))]
                packed:self.packed.clone(),
                images:BTreeMap::new(),selected:0,thumbnails:RefCell::default()};
            for (id,file) in &self.files{reader.files.insert(id.clone(),file.try_clone().map_err(err)?);}
            reader.seek(frame)?;
            let thumb=super::frame_output::draw(192,108,|c|{
                reader.draw(c,frame,fps,Rect::new(0.,0.,192.,108.));
            })?;
            if cache.len()>=96{cache.clear();}
            cache.insert(frame,uzor_framework::offscreen::straight_rgba(&thumb));
        }
        let fit=uzor::ui::widgets::universal::performance::Mount::fit(b,192.,108.).bounds;
        c.image_painter().ok_or("no picture renderer")?.draw_image_rgba(
            &cache[&frame],192,108,fit.x,fit.y,fit.width,fit.height);
        Ok(())
    }

    pub fn seek(&mut self,frame:u32)->Result<(),String>{
        let mut wanted=BTreeMap::new();
        for (clip,p) in self.film.visible(frame) {
            if self.hidden&(1<<clip.track)!=0{continue;}
            if let Some(id)=&clip.source {
                let spec=&self.film.sources[id];
                wanted.insert((id.clone(),p.source_frame),spec.width as usize*spec.height as usize*4);
            }
        }
        if let Some(spec)=self.film.sources.get("actor_camera").filter(|src|frame<src.frames){
            wanted.insert(("actor_camera".to_string(),frame),spec.width as usize*spec.height as usize*4);
        }
        if wanted.values().sum::<usize>()>256*1024*1024 {return Err("too many simultaneous images".into());}
        // Keep the previous frame intact if a read fails.
        let mut next=BTreeMap::new();
        for (key,n) in &wanted {
            if !self.images.contains_key(key) {
                #[cfg(all(feature="studio-web",target_arch="wasm32"))]
                if let Some(media)=&self.packed{
                    let chunk=media.frames.get(&key.0).and_then(|v|v.get(key.1 as usize)).ok_or("missing frame")?;
                    let data=miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&media.data[chunk.clone()],*n)
                        .map_err(|_|"invalid frame data")?;
                    if data.len()!=*n{return Err("incorrect frame size".into());}
                    next.insert(key.clone(),data);
                    continue;
                }
                let file=self.files.get_mut(&key.0).ok_or("media inventory changed")?;
                file.seek(SeekFrom::Start(*n as u64*key.1 as u64)).map_err(err)?;
                let mut data=vec![0;*n];
                file.read_exact(&mut data).map_err(err)?;
                next.insert(key.clone(),data);
            }
        }
        self.images.retain(|key,_|wanted.contains_key(key));
        self.images.append(&mut next);
        Ok(())
    }

    pub(super) fn source_input(&self,frame:u32)->Option<(&[u8],u32,u32)>{
        let spec=self.film.sources.get("source")?;
        let image=self.images.get(&("source".into(),frame))?;
        Some((image,spec.width,spec.height))
    }

    pub(super) fn camera_input(&self,frame:u32)->Option<(&[u8],u32,u32)>{
        let spec=self.film.sources.get("actor_camera")?;
        let image=self.images.get(&("actor_camera".into(),frame))?;
        Some((image,spec.width,spec.height))
    }

    pub fn state(&self,frame:u32)->Value{
        Value::Object(self.film.visible(frame).into_iter().filter(|(clip,_)|self.hidden&(1<<clip.track)==0).map(|(clip,p)|{
            (clip.id.clone(),json!({"track":clip.track,"source":clip.source,"frame":p.source_frame,
                "position":[p.x,p.y,p.size],"opacity":p.alpha}))
        }).collect())
    }

    fn media(&self,c:&mut dyn RenderContext,clip:&Clip,id:&str,p:Pose)->bool{
        let spec=&self.film.sources[id];
        let [x,y,w,h]=clip.crop.unwrap_or([0,0,spec.width,spec.height]);
        let width=p.size;
        let height=width*h as f64/w as f64;
        let (left,top)=(p.x-width/2.,p.y-height/2.);
        if left+width<=0.||top+height<=0.||left>=WIDTH as f64||top>=HEIGHT as f64{return false;}
        let Some(data)=self.images.get(&(id.into(),p.source_frame)) else{return false;};
        let mut sub=vec![];
        let pixels=if clip.crop.is_some(){
            sub.reserve_exact(w as usize*h as usize*4);
            for row in y..y+h{
                let i=((row*spec.width+x)*4) as usize;
                sub.extend_from_slice(&data[i..i+w as usize*4]);
            }
            &sub
        }else{data};
        #[cfg(all(feature="studio-web",target_arch="wasm32"))]
        uzor_render_canvas2d::Canvas2dRenderContext::invalidate_bitmap(pixels);
        if clip.radius>0. {
            for j in (1..=6).rev(){
                let grow=j as f64*3.5;
                c.set_global_alpha(0.038*p.alpha);
                c.set_fill_color("#090b14");
                c.fill_rounded_rect(left-grow,top-grow+grow*0.88,width+grow*2.,height+grow*2.,clip.radius+grow);
            }
        }
        if let Some(line)=&clip.ink {
            c.set_global_alpha(p.alpha*0.76);
            c.set_fill_color(line);
            c.fill_rounded_rect(left-1.6,top-1.6,width+3.2,height+3.2,clip.radius+1.6);
        }
        if clip.radius>0.{
            c.begin_path(); c.rounded_rect(left,top,width,height,clip.radius); c.clip();
        }
        c.set_global_alpha(p.alpha);
        let Some(images)=c.image_painter() else{return false;};
        images.draw_image_rgba(pixels,w,h,left,top,width,height);
        true
    }

    /// The output and the inline monitor use the same local geometry.
    pub fn draw(&self,c:&mut dyn RenderContext,frame:u32,fps:u32,b:Rect)->Vec<String>{
        let mut painted=Vec::new();
        let secs=frame as f64/fps as f64;
        c.save();
        if b.width!=WIDTH as f64 || b.height!=HEIGHT as f64 {
            c.clip_rect(b.x,b.y,b.width,b.height);
        }
        c.translate(b.x,b.y);
        c.scale(b.width/WIDTH as f64,b.height/HEIGHT as f64);
        c.set_fill_color(&self.film.paper);
        c.fill_rect(0.,0.,1920.,1080.);
        if let Some(glow)=&self.film.glow{
            c.begin_path();c.rect(0.,0.,1920.,1080.);
            let cx=1360.+440.*(secs*0.29).cos();
            let cy=550.+360.*(secs*0.5).sin();
            c.fill_radial_gradient(cx,cy,1600.,&[(0.,glow),(1.,&self.film.paper)],0.,0.,1920.,1080.);
        }
        if let Some(ink)=&self.film.lines{
            c.save();
            c.set_stroke_color(ink);
            c.set_stroke_width(1.35);
            for i in 0..28 {
                let t=i as f64/27.;
                c.set_global_alpha(0.12+0.28*t);
                c.begin_path();
                for j in 0..=96 {
                    let x=j as f64/96.;
                    let y=760.+t*294.+(x*5.2-t*1.1+secs*0.26).sin()*(148.+t*118.)-x*x*295.;
                    if j==0 {c.move_to(0.,y);} else {c.line_to(1920.*x,y);}
                }
                c.stroke();
            }
            c.restore();
        }
        for (clip,p) in self.film.visible(frame){
            if self.hidden&(1<<clip.track)!=0{continue;}
            c.save();
            if let Some(id)=&clip.source{
                if self.media(c,clip,id,p){painted.push(clip.id.clone());}
            }else if let Some(text)=&clip.text{
                c.set_font(&format!("{}{}px Inter",if clip.bold{"bold "}else{""},p.size.round()));
                c.set_text_align(match clip.align.as_deref(){Some("left")=>TextAlign::Left,
                    Some("right")=>TextAlign::Right,_=>TextAlign::Center});
                c.set_text_baseline(TextBaseline::Middle);
                c.set_global_alpha(p.alpha);
                c.set_fill_color(clip.ink.as_deref().unwrap_or("#ffffff"));
                c.fill_text(text,p.x,p.y);
            }
            c.restore();
        }
        c.restore();
        painted
    }
}

#[cfg(all(feature="studio-web",target_arch="wasm32"))]
struct Packed{
    data:Vec<u8>,
    frames:BTreeMap<String,Vec<std::ops::Range<usize>>>,
}

#[cfg(all(feature="studio-web",target_arch="wasm32"))]
impl Reel {
    /// Full-size RGBA frames, independently compressed, indexed in source name order.
    pub fn from_bytes(score:&Value,count:u32,bytes:Vec<u8>)->Result<Self,String>{
        let film=compile(score,count)?;
        if !bytes.starts_with(b"UZR1")||bytes.len()>160*1024*1024{return Err("invalid web reel".into());}
        let mut offset=4;
        let mut frames=BTreeMap::new();
        let word=|i:&mut usize|->Result<usize,String>{
            let chunk=bytes.get(*i..*i+4).ok_or("short frame header")?;
            *i+=4;
            Ok(u32::from_le_bytes(chunk.try_into().unwrap()) as usize)
        };
        for (id,spec) in &film.sources{
            let mut ranges:Vec<std::ops::Range<usize>>=vec![];
            for _ in 0..spec.frames{
                let size=word(&mut offset)?;
                let range=if size==0{
                    ranges.get(word(&mut offset)?).ok_or("invalid frame reference")?.clone()
                }else{
                    let end=offset.checked_add(size).filter(|v|*v<=bytes.len()).ok_or("short frame body")?;
                    let chunk=offset..end;
                    offset=end;
                    chunk
                };
                ranges.push(range);
            }
            frames.insert(id.clone(),ranges);
        }
        if offset!=bytes.len(){return Err("unexpected trailing media".into());}
        let mut reel=Self{film,root:PathBuf::new(),files:BTreeMap::new(),images:BTreeMap::new(),selected:0,
            hidden:score["hiddenLayers"].as_u64().unwrap_or(0) as u8,
            thumbnails:RefCell::default(),packed:Some(std::rc::Rc::new(Packed{data:bytes,frames}))};
        reel.seek(0)?;
        Ok(reel)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn cutting_and_joining_an_eased_reverse_shot_is_lossless(){
        let mut score=json!({"film":{"paper":"#102030","sources":{"take":{"width":80,"height":40,"frames":60}},
            "clips":[{"id":"a","track":0,"span":[6,33],"source":"take","range":[57,3],
                "keys":[[0,50,40,90,1],[9,270,220,70,0.6],[26,130,80,40,1]]}]}});
        let before=score.clone();
        let full=compile(&score,36).unwrap();
        splice(&mut score,&full,0,17,false).unwrap();
        let slices=compile(&score,36).unwrap();
        for f in 6..33 {assert_eq!(slices.visible(f)[0].1,full.visible(f)[0].1);}
        splice(&mut score,&slices,0,0,true).unwrap();
        assert_eq!(score,before);
    }
}
