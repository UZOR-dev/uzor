//! Beat windows use the project's pinned clock. A timed child contributes
//! pixels and hit rectangles over the same half-open interval.
use super::*;

pub(super) struct Cue {
    beats: Option<[f64;2]>,
    to: Option<[f64;4]>,
    pub paper: Option<String>,
    pub card: Option<Card>,
    pub effect: Option<Effect>,
}

#[derive(Clone, Copy)]
pub(super) enum Effect { Crush, Glitch, Ascii }

fn paint_color(v:&Value)->Result<String,String>{
    v.as_str().filter(|s|s.len()==7 && s.starts_with('#') && s[1..].bytes().all(|b|b.is_ascii_hexdigit()))
        .map(str::to_owned).ok_or_else(||"expected #rrggbb".into())
}

impl Cue {
    pub fn load(v:&Value,depth:usize)->Result<Self,String>{
        let beats=v.get("beats").map(|pair|{
            serde_json::from_value::<[f64;2]>(pair.clone()).ok().filter(|[a,b]|*a>=0. && a<b && *b<=500000.)
                .ok_or("expected an increasing beat interval")
        }).transpose()?;
        let to=v.get("to").map(|slot|{
            serde_json::from_value::<[f64;4]>(slot.clone()).ok()
                .filter(|[x,y,w,h]|depth>0 && beats.is_some() && *x>=0. && *y>=0. && *w>=0.01 && *h>=0.01
                    && x+w<=1.00001 && y+h<=1.00001).ok_or("move needs beats and an in-bounds box")
        }).transpose()?;
        let effect=match v.get("fx"){
            None=>None,
            Some(i) if i=="crush"=>Some(Effect::Crush),
            Some(i) if i=="glitch"=>Some(Effect::Glitch),
            Some(i) if i=="ascii"=>Some(Effect::Ascii),
            _=>return Err("unknown visual effect".into()),
        };
        Ok(Self{beats,to,effect,paper:v.get("paper").map(paint_color).transpose()?,
            card:v.get("card").map(Card::load).transpose()?})
    }

    pub fn placement(&self,s:&Studio,slot:[f64;4])->Option<[f64;4]>{
        let Some([a,b])=self.beats else{return Some(slot)};
        let (first,end)=(s.time.frame(a),s.time.frame(b));
        if s.frame<first || s.frame>=end{return None;}
        let Some(to)=self.to else{return Some(slot)};
        let u=(s.frame-first) as f64/(end-first-1).max(1) as f64;
        let smooth=u*u*(3.-2.*u);
        Some(std::array::from_fn(|i|slot[i]+(to[i]-slot[i])*smooth))
    }
}

// Pixel effects use a local render target so that native recording, live
// editing and a direct feed receive the same layer. Keep semantic geometry
// in the coordinates of the original control.
pub(super) fn filtered(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize,effect:Effect){
    if d.c.image_painter().is_none(){
        super::layer(d,s,shot,id);
        return;
    }
    let (w,h)=s.deck.size(id);
    let scale=match effect{Effect::Glitch=>1.,Effect::Crush=>0.25,Effect::Ascii=>0.5};
    let (u,v)=((w as f64*scale).ceil() as u32,(h as f64*scale).ceil() as u32);
    // Commit input geometry once, only after the offscreen pass succeeds.
    let mut hits=Vec::new();
    let mut geometry=None;
    let result=frame_output::draw(u,v,|c|{
        c.scale(scale,scale);
        let mut sub=Surface{c,scale:d.scale,x:d.x,y:d.y,hits:vec![],hot:d.hot,geometry:None};
        super::layer(&mut sub,s,shot,id);
        hits=sub.hits;
        geometry=sub.geometry;
    });
    let Ok(mut buffer)=result else{return super::layer(d,s,shot,id);};
    d.hits.extend(hits);
    if let Some(paths)=geometry{d.geometry.get_or_insert_with(Vec::new).extend(paths);}
    // The ASCII ramp computes alpha-weighted luminance on premultiplied bytes.
    if !matches!(effect,Effect::Ascii){offscreen::unpremultiply(buffer.pixels_mut());}
    let pixels=buffer.pixels();
    let (cols,rows)=(u as usize,v as usize);
    let mut out=vec![0u8;pixels.len()];
    let drum=s.mix.levels[s.frame as usize][0];
    let straight=|at:usize,k:usize|pixels[at+k];
    match effect{
        Effect::Ascii=>{
            // A 3 by 5 terminal ramp. Average luminance over each cell.
            let ramp=[[0,0,0,0,0],[0,0,0,0,2],[0,0,0,7,0],[0,2,7,2,0],
                [1,1,2,4,4],[5,2,7,2,5],[5,7,5,7,5],[7,5,7,5,7],[7,7,7,7,7]];
            for y in (0..rows).step_by(6){
                for x in (0..cols).step_by(4){
                    let mut sum=0;
                    let mut alpha=0;
                    for j in y..(y+6).min(rows){
                        for i in x..(x+4).min(cols){
                            let p=&pixels[(j*cols+i)*4..];
                            sum+=p[0] as usize*3+p[1] as usize*6+p[2] as usize;
                            alpha+=p[3] as usize;
                        }
                    }
                    if alpha==0{continue;}
                    let index=((sum as f64/(10*alpha) as f64).sqrt()*8.6) as usize;
                    let glyph=ramp[index.min(8)];
                    let ink=if index>=7{[242,255,194,255]}else if index>=5{[200,255,38,255]}
                        else{[28,70+index as u8*42,95,255]};
                    for j in 0..6.min(rows-y){
                        for i in 0..4.min(cols-x){
                            let at=((y+j)*cols+x+i)*4;
                            let lit=j<5 && i<3 && glyph[j]&(4>>i)!=0;
                            let a=pixels[at+3];
                            out[at..at+4].copy_from_slice(&if lit{[ink[0],ink[1],ink[2],a]}else{[6,14,13,a]});
                        }
                    }
                }
            }
        }
        Effect::Crush=>{
            // Codec-like block chroma, coarse luma levels and ringing.
            for y in 0..rows{
                for x in 0..cols{
                    let at=(y*cols+x)*4;
                    if pixels[at+3]==0{continue;}
                    let base=((y/3*3)*cols+x/3*3)*4;
                    let luma=|p|(straight(p,0) as i32*3+straight(p,1) as i32*6+straight(p,2) as i32)/10;
                    let yy=luma(at)/20*20;
                    let detail=if x>0{(yy-luma(at-4))/3}else{0};
                    let chroma=luma(base);
                    for i in 0..3{
                        out[at+i]=(yy+detail+(straight(base,i) as i32-chroma)*3/2).clamp(0,255) as u8;
                    }
                    out[at+3]=pixels[at+3];
                }
            }
        }
        Effect::Glitch=>{
            let split=(2.+9.*drum) as usize;
            for y in 0..rows{
                let seed=((y as u32/13).wrapping_mul(2654435761)^s.frame.wrapping_mul(16777619)).rotate_left(11);
                let slip=if seed%13<3{(seed as usize>>5)%81+6}else{0};
                for x in 0..cols{
                    let at=(y*cols+x)*4;
                    let p=(x+slip)%cols;
                    let at_c=|dx:usize|(y*cols+(p+dx)%cols)*4;
                    let a=at_c(0);
                    out[at]=straight(at_c(split),0);
                    out[at+1]=straight(a,1);
                    out[at+2]=straight(at_c(cols-split.min(cols)),2);
                    out[at+3]=pixels[a+3];
                }
            }
        }
    }
    if let Some(painter)=d.c.image_painter(){
        painter.draw_image_rgba(&out,u,v,0.,0.,w as f64,h as f64);
    }
}

// Cards are data leaves like a film title. They accept user copy and can
// sit behind a live instrument without introducing spurious hit targets.
pub(super) struct Card {
    title:String,
    top:String,
    bottom:String,
    style:String,
    ink:String,
}

impl Card{
    fn load(v:&Value)->Result<Self,String>{
        let read=|field:&str,default:&str,len:usize|{
            let text=v.get(field).map(|p|p.as_str().ok_or("expected card text")).transpose()?.unwrap_or(default);
            if text.chars().count()>len || text.chars().any(char::is_control){return Err("invalid stage card text");}
            Ok(text.to_owned())
        };
        let title=read("title","",40)?;
        let top=read("top","",70)?;
        let bottom=read("bottom","",70)?;
        let style=read("style","studio",16)?;
        if title.is_empty() || !matches!(style.as_str(),"studio"|"club"|"office"|"classic"|"soft"){
            return Err("expected title and supported card style".into());
        }
        let ink=v.get("ink").map(paint_color).transpose()?.unwrap_or_else(||"#fbfbf2".into());
        Ok(Self{title,top,bottom,style,ink})
    }
    pub fn paint(&self,d:&mut Canvas<'_>,s:&Studio){
        let ink=&self.ink;
        let level=s.mix.levels[s.frame as usize][0] as f64;
        let count=self.title.chars().count();
        let size=(1800/count.max(1)).clamp(32,262) as i32;
        let small=|line:&str|(1620/line.chars().count().max(1)).min(32) as i32;
        let meta=|d:&mut Canvas<'_>,y:f64,z:f64|{
            d.mid(&self.top,720.,y,small(&self.top),ink);
            d.mid(&self.bottom,720.,z,small(&self.bottom),ink);
        };
        match self.style.as_str(){
            "club"=>{
                let text=self.title.to_ascii_uppercase();
                if count<=12 && text.chars().all(|c|glyph(c).is_some()){
                    let pitch=1300./count as f64;
                    let height=(pitch*1.52).min(442.)+level*14.;
                    d.c.save();
                    d.c.translate(76.,405.-height*0.5);
                    d.c.scale(pitch/11.,height/12.);
                    for (n,c) in text.chars().enumerate(){
                        let x=n as f64*11.;
                        for data in glyph(c).unwrap().split_whitespace(){
                            let path:Vec<_>=data.as_bytes().chunks_exact(2)
                                .map(|pair|(x+digit(pair[0]),digit(pair[1]))).collect();
                            d.path(ink,&path,0.);
                        }
                    }
                    d.c.restore();
                }else{d.mid(&self.title,720.,398.,size,ink);}
                for x in [80.,1292.]{
                    for i in [0.,12.,24.,36.,48.]{
                        d.path(ink,&[(x+i,108.),(x+i+17.,81.)],6.);
                        d.path(ink,&[(x+i,727.),(x+i+17.,700.)],6.);
                    }
                }
                meta(d,96.,712.);
            }
            "office"=>{
                d.rect(ink,82.,126.,96.,7.,0.);
                d.label(&self.top,82.,194.,small(&self.top),ink);
                d.label(&self.title,72.,383.,size.min(164),ink);
                d.rect(ink,82.,564.,1260.,2.,0.);
                d.label(&self.bottom,82.,634.,small(&self.bottom),ink);
            }
            "classic"=>{
                for y in [65.,740.]{d.rect(ink,108.,y,1224.,2.,0.);}
                d.mid(&self.title,720.,388.,-size.min(206),ink);
                meta(d,152.,648.);
            }
            "soft"=>{
                d.c.save();
                for i in 0..22{
                    let u=i as f64/21.;
                    d.c.set_global_alpha(0.06+0.32*u);
                    d.c.begin_path();
                    d.c.arc(720.+(u-0.5)*472.,398.,246.+(46.*u+12.*level),0.,std::f64::consts::TAU);
                    d.c.set_stroke_color(ink);d.c.set_stroke_width(1.7);d.c.stroke();
                }
                d.c.restore();
                d.mid(&self.title,720.,405.,size.min(174),ink);
                meta(d,61.,740.);
            }
            _=>{
                d.mid(&self.title,720.,396.,size.min(204),ink);
                meta(d,166.,640.);
            }
        }
    }
}

fn digit(v:u8)->f64{
    if v>=b'A'{(v-b'A'+10) as f64}else{(v-b'0') as f64}
}

// Polygon runs for the angular display face, in a 10 by 12 em. Counters
// are open seams, so transparent display lettering works above moving film.
fn glyph(c:char)->Option<&'static str>{
    const RING:&str="022080A2A303 03093933 7379A9A3 09A9AA8C2C0A";
    Some(match c{
        'A'=>"022080A2A303 03333C0C 73A3AC7C 36767939",
        'C'=>"022080A2A303 03333909 73A3A474 78A8A979 09A9AA8C2C0A",
        'D'=>"00303C0C 0080A2A303 73A3A979 09A9AA8C0C",
        'E'=>"00A0A3333585883839A9AC0C",
        'F'=>"00A0A333358588383C0C",
        'H'=>"0030357570A0AC7C78383C0C",
        'I'=>"00A0A37379A9AC0C09393303",
        'L'=>"003039A9AC0C",
        'M'=>"0C00305570A0AC7C765A363C",
        'N'=>"0C00307670A0AC7C363C",
        'O'|'0'=>RING,
        'P'=>"00303C0C 0080A2A303 73A3A676 3575A68838",
        'R'=>"00303C0C 0080A2A303 73A3A676 3575A68838 4575AC7C",
        'S'=>"20A0A3333575A7AA8C0C097977270502",
        'T'=>"00A0A3737C3C3303",
        'U'=>"0030397970A0AA8C2C0A",
        'V'=>"00305970A07C3C",
        'X'=>"0030AC7C 70A03C0C",
        'Y'=>"00305570A0676C4C4704",
        'Z'=>"00A0A339A9AC0C097303",
        '1'=>"0240707C3C3406",
        '3'=>"0080A2A486A8AA8C0C0979773735757303",
        '5'=>"00A0A3333585A7AA8C0C09797707",
        '6'=>"20A0A33339A9AA8C2C0A02 3585A7A9797737",
        ' '=>"",
        _=>return None,
    })
}
