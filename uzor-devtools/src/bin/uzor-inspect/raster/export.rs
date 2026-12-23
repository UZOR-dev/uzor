//! Write only selected full-resolution evidence. Contact sheets always reuse measured planes.
use super::*;
use std::io::BufWriter;

const BG:[u8;4]=[18,25,38,255];
const PANEL:[u8;4]=[29,39,56,255];
const WHITE:[u8;4]=[239,244,251,255];
const MINT:[u8;4]=[68,220,181,255];
const PEACH:[u8;4]=[255,133,98,255];
const BLUE:[u8;4]=[87,167,255,255];
const MUTED:[u8;4]=[154,176,202,255];

impl Image {
    fn blank(w:usize,h:usize)->Self {Self{w,h,data:BG.repeat(w*h)}}
    fn save(&self,path:&Path)->Result<()> {
        let mut writer=png::Encoder::new(BufWriter::new(fs::File::create(path)?),self.w as u32,self.h as u32);
        writer.set_color(png::ColorType::Rgba);
        writer.set_depth(png::BitDepth::Eight);
        writer.set_compression(png::Compression::Fast);
        let mut png=writer.write_header()?;
        png.write_image_data(&self.data)?;
        png.finish()?;
        Ok(())
    }
    fn put(&mut self,x:usize,y:usize,color:[u8;4]){
        if x>=self.w || y>=self.h{return;}
        let j=(y*self.w+x)*4;
        self.data[j..j+4].copy_from_slice(&color);
    }
    fn fill(&mut self,x:usize,y:usize,w:usize,h:usize,color:[u8;4]){
        for j in y..y+h{for i in x..x+w{self.put(i,j,color);}}
    }
    fn crop(&self,area:[usize;4])->Self{
        let [x,y,w,h]=area;
        let mut v=Self::blank(w,h);
        for row in 0..h{
            let i=((y+row)*self.w+x)*4;
            v.data[row*w*4..(row+1)*w*4].copy_from_slice(&self.data[i..i+4*w]);
        }
        v
    }
    fn tile(&mut self,src:&Image,left:usize,top:usize,w:usize,h:usize){
        let s=(w as f64/src.w as f64).min(h as f64/src.h as f64);
        let (dw,dh)=((s*src.w as f64) as usize,(s*src.h as f64) as usize);
        for y in 0..dh{
            for x in 0..dw{
                let i=((y*src.h/dh)*src.w+x*src.w/dw)*4;
                self.put(left+(w-dw)/2+x,top+(h-dh)/2+y,src.data[i..i+4].try_into().unwrap());
            }
        }
    }
    fn text(&mut self,x:usize,y:usize,s:&str,size:usize,limit:usize,ink:[u8;4]){
        for (i,c) in s.chars().take(limit).enumerate(){
            let glyph=glyph(c.to_ascii_uppercase());
            for (row,bits) in glyph.iter().enumerate(){for col in 0..5{
                if bits&(16>>col)!=0{self.fill(x+(i*6+col)*size,y+row*size,size,size,ink);}
            }}
        }
    }
}

// Five by seven uppercase glyphs keep the index legible on clean build machines.
fn glyph(c:char)->[u8;7]{
    match c{
        'A'=>[14,17,17,31,17,17,17],'B'=>[30,17,17,30,17,17,30],'C'=>[15,16,16,16,16,16,15],
        'D'=>[30,17,17,17,17,17,30],'E'=>[31,16,16,30,16,16,31],'F'=>[31,16,16,30,16,16,16],
        'G'=>[15,16,16,23,17,17,15],'H'=>[17,17,17,31,17,17,17],'I'=>[14,4,4,4,4,4,14],
        'J'=>[7,2,2,2,2,18,12],'K'=>[17,18,20,24,20,18,17],'L'=>[16,16,16,16,16,16,31],
        'M'=>[17,27,21,21,17,17,17],'N'=>[17,25,25,21,19,19,17],'O'=>[14,17,17,17,17,17,14],
        'P'=>[30,17,17,30,16,16,16],'Q'=>[14,17,17,17,21,18,13],'R'=>[30,17,17,30,20,18,17],
        'S'=>[15,16,16,14,1,1,30],'T'=>[31,4,4,4,4,4,4],'U'=>[17,17,17,17,17,17,14],
        'V'=>[17,17,17,17,17,10,4],'W'=>[17,17,17,21,21,21,10],'X'=>[17,17,10,4,10,17,17],
        'Y'=>[17,17,10,4,4,4,4],'Z'=>[31,1,2,4,8,16,31],
        '0'=>[14,17,19,21,25,17,14],'1'=>[4,12,4,4,4,4,14],'2'=>[14,17,1,2,4,8,31],
        '3'=>[30,1,1,14,1,1,30],'4'=>[2,6,10,18,31,2,2],'5'=>[31,16,16,30,1,1,30],
        '6'=>[14,16,16,30,17,17,14],'7'=>[31,1,2,4,8,8,8],'8'=>[14,17,17,14,17,17,14],
        '9'=>[14,17,17,15,1,1,14],'.'=>[0,0,0,0,0,0,4],'/'=>[1,2,2,4,8,8,16],
        '-'=>[0,0,0,31,0,0,0],'_'=>[0,0,0,0,0,0,31],' '=>[0;7],_=>[0,0,4,0,4,0,0],
    }
}
pub struct Card(Image,Option<&'static str>);

fn heatmap(a:&Image,b:&Image,t:u8)->Image{
    let mut heat=Image::blank(a.w,a.h);
    for ((x,y),px) in a.data.chunks_exact(4).zip(b.data.chunks_exact(4)).zip(heat.data.chunks_exact_mut(4)){
        let d=delta(x,y);
        px.copy_from_slice(&if d>t{[255,224u8.saturating_sub(d),88u8.saturating_sub(d),255]}
            else{[16+x[0]/7,22+x[1]/7,36+x[2]/7,255]});
    }
    heat
}

fn diagrams(ab:&Pair,prev:Option<&Pair>,t:u8,mask:&[[usize;4]])->[Image;4] {
    let [a,b]=ab;
    let mut heat=Image::blank(a.w,a.h);
    let mut signed=heat.clone();
    let mut motion=heat.clone();
    let mut clean=heat.clone();
    for (i,(x,y)) in a.data.chunks_exact(4).zip(b.data.chunks_exact(4)).enumerate(){
        let (u,v)=(i%a.w,i/a.w);
        let d=delta(x,y);
        let background=[16+x[0]/7,22+x[1]/7,36+x[2]/7,255];
        let grade=if d>t{[255,224u8.saturating_sub(d),88u8.saturating_sub(d),255]}else{background};
        heat.put(u,v,grade);
        if !mask.is_empty(){
            clean.put(u,v,if mask.iter().any(|r|u>=r[0]&&u<r[0]+r[2]&&v>=r[1]&&v<r[1]+r[3]){PANEL}else{grade});
        }
        let lum=|z:&[u8]|54*z[0] as i32+183*z[1] as i32+19*z[2] as i32;
        signed.put(u,v,if d<=t{background}else if lum(x)>lum(y){BLUE}else if lum(x)<lum(y){PEACH}else{MINT});
        if let Some([l,r])=prev{
            let j=i*4;
            motion.put(u,v,match (delta(&l.data[j..j+4],x)>t,delta(&r.data[j..j+4],y)>t){
                (true,false)=>BLUE,(false,true)=>PEACH,(true,true)=>MINT,_=>background
            });
        }
    }
    [heat,signed,motion,clean]
}

pub fn export(b:&Bundle,i:usize,out:&Path,prefix:&str,t:u8,old:Option<&Bundle>,view:&V)->Result<Option<Card>> {
    let f=&b.frames[i];
    if !f["a"].is_string(){return Ok(None);}
    let ab=pair(b,f,["a","b"])?;
    let [a,c]=&ab;
    let before=if i>0 && b.frames[i-1]["a"].is_string(){
        Some(pair(b,&b.frames[i-1],["a","b"])?).filter(|p|p[0].same(a))
    }else{None};
    let mask=masks(f,a);
    let [heat,signed,motion,clean]=diagrams(&ab,before.as_ref(),t,&mask);
    let save=|key:&str,img:&Image|img.save(&out.join(format!("{prefix}-{key}.png")));
    save("a",a)?;save("b",c)?;save("delta",&heat)?;save("direction",&signed)?;
    if !mask.is_empty(){save("content",&clean)?;}
    if let Some(prev)=&before {save("motion",&motion)?;save("before-a",&prev[0])?;save("before-b",&prev[1])?;}
    let mut hits=None;
    if f["hits"].is_string(){
        let image=Image::decode(&bytes(&b.dir,&f["hits"])?)?;
        save("hits",&image)?;
        hits=Some(image);
    }
    let mut gpu_card=None;
    if view["gpu"].is_object(){
        let gpu=pair(b,f,["gpu_a","gpu_b"])?;
        save("gpu-a",&gpu[0])?;save("gpu-b",&gpu[1])?;
        save("gpu-delta",&heatmap(&gpu[0],&gpu[1],t))?;
        if a.same(&gpu[0]){
            save("raster-b",&heatmap(c,&gpu[1],t))?;
        }
        if let Some(base)=old.filter(|_|view["baseline"]["gpu_a"].is_object()){
            let earlier=pair(base,&base.frames[i],["gpu_a","gpu_b"])?;
            let changed=|side:&str|num(&view["baseline"][side]["changed"])>0;
            let side=if changed("gpu_a"){0}else{1};
            if changed("gpu_a") || changed("gpu_b"){
                let mut card=Image::blank(1000,164);
                card.tile(&earlier[side],4,4,236,156);
                card.tile(&gpu[side],254,4,236,156);
                gpu_card=Some(Card(card,Some(if side==0{"A"}else{"B"})));
            }
            for (j,key) in ["a","b"].into_iter().enumerate(){
                let map=heatmap(&earlier[j],&gpu[j],t);
                save(&format!("baseline-gpu-{key}"),&earlier[j])?;
                save(&format!("regression-gpu-{key}"),&map)?;
                if let Some(card)=&mut gpu_card{card.0.tile(&map,504+j*250,4,236,156);}
            }
        }
    }
    if let Some(base)=old {
        if let Some(earlier)=base.frames.get(i).filter(|v|v["step_id"]==f["step_id"] && v["a"].is_string()){
            let base_ab=pair(base,earlier,["a","b"])?;
            if a.same(&base_ab[0]){
                save("baseline",&base_ab[1])?;
                save("regression",&heatmap(&base_ab[1],c,t))?;
            }
        }
    }
    let report=&b.report;
    let ev=b.event(f);
    let target=audit::target(ev);
    let hit=&report["hits"]["examples"][0];
    let dpr=report["dpr"].as_f64().unwrap_or(1.);
    let anchor=stats(a,c,t,&[])["bounds"].clone();
    let area=rect(&anchor,1.,a)
        .or_else(||rect(&json!([hit["x"],hit["y"],1,1]),dpr,a))
        .or_else(||rows(&b.obs(f,"a")["interaction"]["bounds"]).iter().find(|q|q["name"]==target).and_then(|n|rect(&n["clipped"],dpr,a)))
        .unwrap_or([0,0,a.w,a.h]);
    let x=area[0].saturating_sub(32);
    let y=area[1].saturating_sub(32);
    let region=[x,y,(area[0]+area[2]+32).min(a.w)-x,(area[1]+area[3]+32).min(a.h)-y];
    let crop=c.crop(region);
    save("crop-a",&a.crop(region))?; save("crop-b",&crop)?;
    let mut card=Image::blank(1000,164);
    let show_hit=num(&report["hits"]["changed"])>0 && hits.is_some();
    let third=if show_hit{hits.as_ref().unwrap()}else{&heat};
    let fourth=if before.is_some(){&motion}else{&crop};
    for (j,pic) in [a,c,third,fourth].iter().enumerate(){
        card.fill(j*250,0,244,164,PANEL);
        card.tile(pic,j*250+4,4,236,156);
    }
    Ok(gpu_card.or(Some(Card(card,None))))
}

pub fn sheet(chosen:&[(usize,usize,&Card)],cases:&[V],out:&Path)->Result<()>{
    let mut img=Image::blank(1056,128+chosen.len()*230);
    img.text(30,26,"UZOR / BORING",3,24,MINT);
    img.text(336,31,"INTERFACE REVIEW",2,30,WHITE);
    img.text(817,31,&format!("{} CASE{}",cases.len(),if cases.len()==1{""}else{"S"}),2,18,MUTED);
    if chosen.iter().all(|(_,_,card)|card.1.is_some()){
        img.text(30,72,"GPU BASELINE / SAME SIDE AND STEP ACROSS RUNS",2,70,MUTED);
    }else{
        img.text(30,72,"MOTION",2,12,MUTED);
        for (j,(title,ink)) in [("A ONLY",BLUE),("B ONLY",PEACH),("BOTH",MINT)].iter().enumerate(){
            img.fill(166+j*160,72,14,14,*ink);
            img.text(190+j*160,72,title,2,10,WHITE);
        }
    }
    for (k,(case,idx,card)) in chosen.iter().enumerate(){
        let c=&cases[*case];
        let v=&c["views"][*idx];
        let y=110+k*230;
        let ink=if c["status"]=="pass"{MINT}else{PEACH};
        img.fill(30,y,992,1,PANEL);
        img.text(30,y+13,name(&c["status"]),2,11,ink);
        img.text(182,y+13,name(&c["id"]),2,28,WHITE);
        img.text(540,y+13,name(&v["step_id"]),2,21,MUTED);
        img.text(808,y+13,&format!("{} MS",num(&v["t_ms"])),2,16,WHITE);
        img.tile(&card.0,30,y+38,1000,164);
        let map=if num(&c["hit_changes"])>0 && v["hits"]==true{"HIT MAP"}else{"RGBA DELTA"};
        let labels=match card.1{
            Some("A")=>["GPU A / BASELINE","GPU A / CURRENT","GPU A REGRESSION","GPU B REGRESSION"],
            Some(_)=>["GPU B / BASELINE","GPU B / CURRENT","GPU A REGRESSION","GPU B REGRESSION"],
            None=>["A / REFERENCE","B / CANDIDATE",map,if v["motion"].is_null(){"DETAIL"}else{"MOTION"}],
        };
        for (col,label) in labels.iter().enumerate(){
            img.text(30+col*250,y+209,label,1,32,MUTED);
        }
    }
    img.save(&out.join("overview.png"))
}
