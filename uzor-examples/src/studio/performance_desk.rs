//! One mount for the camera, operator console and clean character return.
//! A take replays the operator's timestamped actions over the same targets.
use super::*;

const GROUND:&str="#0d1019";
const PLATE:&str="#191e2d";
const INK:&str="#101620";
const GOLD:&str="#ffc669";
const DIM:&str="#94a1ba";

fn control(d:&mut Canvas<'_>,s:&Studio,k:usize,x:f64,y:f64,w:f64,label:&str,lit:bool,tint:&str){
    let hot=d.hit(Action::Deck(Op::Avatar(k)),x,y,w,46.);
    let at=s.sample() as u64;
    let down=model::list(&s.score["avatar"]["events"]).iter().rev().filter(|e|e[0].as_u64().unwrap()<=at)
        .take_while(|e|at-e[0].as_u64().unwrap()<5800).any(|e|e[1].as_u64()==Some(k as u64));
    let dy=if down{4.}else{0.};
    let fg=if down||lit||hot{INK}else{TEXT};
    d.rect("#050812",x,y+3.,w,45.,9.);
    d.rect(if down||hot{TEXT}else if lit{tint}else{PANEL},x,y+dy,w,45.-dy,8.);
    d.mid(label,x+w*0.5,y+22.+dy,16,fg);
}

fn skeleton(d:&mut Canvas<'_>,p:&avatar::Pose,area:Rect,part:usize,focus:bool){
    let Some(b)=p.body else{return;};
    let color=[MINT,GOLD,LILAC];
    let (mut lo,mut hi)=([1.0_f64;2],[0.0_f64;2]);
    let joint=|i:usize|{
        let v=b.point(145+i*3);
        (v[0] as f64,v[1] as f64)
    };
    let lock=|j:usize|if j==0{b.raw[0]>0.5}else{b.raw[14+(j-1)*69]>0.5};
    let chain=|q:usize|if q==0{0..6}else{(6+(q-1)*21)..(6+q*21)};
    if focus{
        if !lock(part){
            d.mid("OUT",area.center_x(),area.center_y(),14,DIM);
            return;
        }
        for i in chain(part){
            let (x,y)=joint(i);
            lo[0]=lo[0].min(x);lo[1]=lo[1].min(y);
            hi[0]=hi[0].max(x);hi[1]=hi[1].max(y);
        }
    }else{lo=[0.,0.];hi=[1.,1.];}
    let scale=(area.width/(hi[0]-lo[0]).max(0.04)).min(area.height/(hi[1]-lo[1]).max(0.04));
    let xy=|i:usize|{
        let (x,y)=joint(i);
        (area.center_x()+(x-(lo[0]+hi[0])*0.5)*scale,area.center_y()+(y-(lo[1]+hi[1])*0.5)*scale)
    };
    for q in 0..3{
        if (focus&&q!=part)||!lock(q){continue;}
        let ink=color[q];
        let stroke=|d:&mut Canvas<'_>,a:usize,z:usize|{
            let pts=[xy(a),xy(z)];
            if !focus{d.path("#112237",&pts,4.2);}
            d.path(ink,&pts,if q==0{2.8}else{1.8});
        };
        if q==0{
            stroke(d,0,1);
            for k in 0..2{
                if b.raw[b.arm(k)+6]>0.12{stroke(d,k,k+2);stroke(d,k+2,k+4);}
            }
        }else{
            let wrist=chain(q).start;
            for k in 0..5{
                let base=wrist+k*4+1;
                stroke(d,wrist,base);
                for i in 0..3{stroke(d,base+i,base+i+1);}
                if k>1{stroke(d,base-4,base);}
            }
        }
        for i in chain(q){
            if q==0&&i>=2&&b.raw[b.arm(i%2)+6]<0.12{continue;}
            let (x,y)=xy(i);
            d.dot(INK,x,y,if q==0{5.}else{3.});
            d.dot(ink,x,y,if q==0{3.4}else{1.95});
        }
    }
}

fn monitor(d:&mut Canvas<'_>,s:&Studio,p:&avatar::Pose,b:Rect){
    viewport(d,b.x,b.y,b.width,b.height);
    d.rect(INK,b.x,b.y,b.width,b.height,0.);
    let frame=s.reel.as_ref().and_then(|r|r.camera_input(s.frame));
    let mut image=false;
    if let Some((data,w,h))=frame{
        if let Some(canvas)=d.c.image_painter(){
            canvas.draw_image_rgba(data,w,h,b.x,b.center_y()-b.width*0.5,b.width,b.width);
            image=true;
        }
    }
    if !image||p.switches[3]{
        skeleton(d,p,Rect::new(b.x,b.center_y()-b.width*0.5,b.width,b.width),0,false);
    }
    d.c.restore();
    d.rect(INK,b.x+12.,b.y+12.,114.,27.,6.);
    d.dot(GOLD,b.x+26.,b.y+25.,4.);
    d.label(if image{"CAM   /   IN"}else{"POSE   /   IN"},b.x+39.,b.y+25.,13,TEXT);
}

pub(in super::super) fn performance(d:&mut Canvas<'_>,s:&Studio){
    let first=d.hits.len();
    let p=avatar::pose(s);
    let cam=p.cam;
    let full=p.switches[4];
    d.rect(GROUND,0.,0.,1440.,810.,0.);
    stripes(d,29.,35.,4,MINT);
    d.label("MOTION STUDIO",99.,42.,25,TEXT);
    for (i,key) in ["ECHO","ROOK"].iter().enumerate(){
        control(d,s,20+i,402.+119.*i as f64,19.,109.,key,p.actor==i,if i==0{MINT}else{GOLD});
    }
    page(d,"FACE",69,657.);
    d.label(&format!("48 kHz    /    {} fps",s.time.fps),865.,42.,16,DIM);
    d.end(&format!("F  {:04}    /    {:04}",s.frame,s.time.frames),1214.,42.,17,TEXT);
    if p.body.is_some(){control(d,s,36,1241.,19.,171.,"PROGRAM",full,CORAL);}
    let area=Rect::new(28.,84.,if full{1384.}else{956.},547.);
    set(d,s,area.x,area.y,area.width,area.height,0.,0.,0.,0.);
    d.rect(INK,44.,100.,153.,32.,7.);
    d.dot(if p.capture.is_some_and(|v|v.1){MINT}else{CORAL},60.,116.,4.5);
    d.label(&format!("{}   /   3D",badge(s)),75.,116.,15,TEXT);
    if full{
        d.rect(INK,1147.,419.,248.,196.,9.);
        monitor(d,s,&p,Rect::new(1151.,423.,240.,188.));
    }else{
        monitor(d,s,&p,Rect::new(1002.,84.,410.,320.));
        d.rect(PLATE,1002.,419.,410.,212.,12.);
        d.label("HAND LANDMARKS",1022.,445.,15,TEXT);
        let count=p.body.map_or(0,|b|[14,83].iter().zip([21,21]).map(|(&i,n)|if b.raw[i]>0.5{n}else{0}).sum::<usize>());
        d.end(&format!("{count:02}   /   42"),1390.,445.,15,MINT);
        for (i,q) in [1,0,2].into_iter().enumerate(){
            let x=1014.+130.*i as f64;
            d.rect(INK,x,466.,124.,151.,8.);
            skeleton(d,&p,Rect::new(x+10.,476.,104.,102.),q,true);
            d.mid(["TORSO","HAND   L","HAND   R"][q],x+62.,598.,13,[MINT,GOLD,LILAC][q]);
        }
    }
    for (j,k) in [3,0,2,1].into_iter().enumerate(){
        control(d,s,k+12,28.+137.*j as f64,651.,128.,&avatar::CAMS[k].to_uppercase(),cam==k,MINT);
    }
    if p.body.is_some(){
        for (j,label) in ["TORSO","ARMS","FINGERS","MESH"].into_iter().enumerate(){
            control(d,s,32+j,600.+164.*j as f64,651.,154.,label,p.switches[j],if j==3{LILAC}else{GOLD});
        }
    }
    let hot=d.hit(Action::Play,1270.,651.,142.,46.);
    d.rect(if hot{TEXT}else{MINT},1270.,651.,142.,46.,8.);
    d.mid(if s.transport_running(){"PAUSE"}else{"PLAY"},1341.,674.,16,INK);
    d.rect(PLATE,28.,720.,1384.,67.,9.);
    let hot=d.hit(Action::Seek,38.,720.,1190.,66.);
    let fraction=s.sample() as f64/s.length().max(1) as f64;
    let progress=38.+1190.*fraction;
    for i in 0..121{
        let x=38.+i as f64*1190./120.;
        let n=if i%10==0{13.}else{5.};
        d.rect(if x<progress{MINT}else{PANEL},x,730.,1.8,n,0.);
    }
    scope(d,s,38.,760.,1190.,22.,if hot{TEXT}else{MINT});
    d.rect(GOLD,progress,728.,2.,50.,0.);
    let ms=s.sample()/48;
    d.end(&format!("{:02}:{:02}.{:03}",ms/60000,(ms/1000)%60,ms%1000),1391.,754.,21,TEXT);
    pointer(d,s,first);
}
