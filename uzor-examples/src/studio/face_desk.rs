use super::*;

pub(in super::super) fn badge(s:&Studio)->String{avatar::ACTORS[avatar::pose(s).actor].to_ascii_uppercase()}

pub(in super::super) fn actors(d:&mut Canvas<'_>,s:&Studio,x:f64){
    for (i,key) in ["ECHO","ROOK"].iter().enumerate(){
        let x=x+i as f64*108.;
        let over=d.hit(Action::Deck(Op::Avatar(20+i)),x,25.,99.,41.);
        let on=avatar::pose(s).actor==i;
        d.rect(if on{if i==0{MINT}else{Y}}else if over{LILAC}else{PANEL},x,25.,99.,41.,6.);
        d.mid(key,x+49.,45.,15,if on||over{BLACK}else{TEXT});
    }
}
pub(in super::super) fn page(d:&mut Canvas<'_>,name:&str,k:usize,x:f64){
    let over=d.hit(Action::Deck(Op::Focus(k)),x,25.,135.,41.);
    d.rect(if over{LILAC}else{PANEL},x,25.,135.,41.,6.);
    d.mid(name,x+67.,45.,15,if over{BLACK}else{TEXT});
}

pub(in super::super) fn dusk(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64,h:f64){
    let r=avatar::pose(s);
    let time=r.time as f64;
    let cx=x+w*0.49-r.offset[0] as f64*27.;
    let cy=y+h*0.48;
    d.rect("#103142",x,y,w,h,0.);
    for (j,tint) in ["#11283b","#113342","#133f4b","#184955","#235662","#337174","#44877f"].iter().enumerate(){
        d.dot(tint,cx,cy,h*(1.033-j as f64*0.115));
    }
    for i in 0..132{
        let px=x+((i*37%137) as f64/137.+time*0.003).fract()*w;
        let py=y+(i*59%139) as f64*h/139.;
        let gain=1.3+(time*2.7+i as f64*0.751).cos();
        d.dot(if i%4==0{"#ffdfb4"}else{"#75aaaa"},px,py,gain*h/1189.);
        if i%17==0{
            d.path("#eac282",&[(px-5.,py),(px+5.,py)],1.2);
            d.path("#eac282",&[(px,py-5.),(px,py+5.)],1.2);
        }
    }
    let at=|rad:f64,t:f64|(cx+rad*h*t.cos(),cy+rad*h*t.sin());
    for (n,rad) in [0.368,0.392,0.464,0.472,0.552].into_iter().enumerate(){
        let pts=(0..=180).map(|k|at(rad,k as f64*std::f64::consts::TAU/180.)).collect::<Vec<_>>();
        d.path(if n%2==0{"#86aba0"}else{"#e3ae63"},&pts,if n==2{2.}else{1.});
    }
    for k in 0..120{
        let a=k as f64*std::f64::consts::TAU/120.+time*0.027;
        d.path("#efc081",&[at(0.464,a),at(if k%5==0{0.431}else{0.452},a)],if k%5==0{2.2}else{1.});
        if k%15==0{
            let (px,py)=at(0.552,a);
            d.dot("#ffe4ac",px,py,6.);
            d.dot("#154354",px,py,3.);
        }
    }
    for i in 0..3{
        for j in 0..22{
            let u=(j as f64/21.+time*(0.002+0.002*i as f64)).fract();
            let a=x+w*(u-0.09);
            let b=y+h*(0.843+0.064*i as f64+0.058*(j as f64*1.63+i as f64).sin());
            let col=["#235360","#1c4253","#143446"][i];
            d.dot(col,a,b,h*0.093);
            d.rect(col,a-h*0.093,b,h*0.186,h*0.56,0.);
        }
    }
}

pub(in super::super) fn scene(d:&mut Canvas<'_>,s:&Studio){
    set(d,s,0.,0.,1440.,810.,0.,0.,0.,0.);
}
pub(in super::super) fn pair(d:&mut Canvas<'_>,s:&Studio){
    d.rect(BLACK,0.,0.,1440.,810.,0.);
    for (i,k) in ["01    ECHO","02    ROOK"].into_iter().enumerate(){
        let x=719.*i as f64;
        stage_actor(d,s,x,0.,721.,739.,0.,0.,0.,0.,i);
        d.rect(BLACK,x+26.,26.,156.,39.,5.);
        d.label(k,x+42.,45.,17,if i==0{MINT}else{Y});
    }
    d.rect(BLACK,718.,0.,4.,740.,0.);
    d.rect(MINT,0.,739.,1440.*s.frame as f64/s.time.frames as f64,3.,0.);
    d.label("UZOR    /    FACE MOTION",32.,775.,18,TEXT);
    scope(d,s,435.,775.,578.,25.,MINT);
    d.end(&format!("F {:04}     +{:06} smp",s.frame,s.sample()),1401.,775.,16,GREY);
}

pub(in super::super) fn tracking(d:&mut Canvas<'_>,s:&Studio){
    let p=avatar::pose(s);
    d.rect(BLACK,0.,0.,1440.,810.,0.);
    stripes(d,36.,39.,4,MINT);
    d.label("FACE MOTION",107.,46.,26,TEXT);
    actors(d,s,376.);
    page(d,"POSE",65,609.);
    page(d,"PAIR",68,758.);
    if p.body.is_some(){page(d,"BODY",70,907.);}
    d.end(&format!("F {:04}    /    {:06} smp",s.frame,s.sample()),1394.,45.,17,MINT);
    set(d,s,36.,90.,704.,606.,0.,0.,0.,0.);
    d.rect(BASE,765.,90.,636.,304.,10.);
    let c=&s.score["avatar"]["capture"];
    if let Some((i,lock))=p.capture{
        d.rect(BLACK,778.,103.,271.,278.,6.);
        let mesh=model::list(&c["mesh"][i]);
        // Frame the detected contours inside the meters. Camera tiles
        // commonly devote less than a quarter of their area to a face.
        let mut lo=[1.0_f64;2];
        let mut hi=[0.0_f64;2];
        for pair in mesh.chunks_exact(2){
            for j in 0..2{
                if let Some(q)=pair[j].as_f64(){
                    let v=q.clamp(0.,1023.)/1023.;
                    lo[j]=lo[j].min(v);
                    hi[j]=hi[j].max(v);
                }
            }
        }
        let scale=(231./(hi[0]-lo[0]).max(0.08)).min(188./(hi[1]-lo[1]).max(0.08));
        let mid=[(hi[0]+lo[0])*0.5,(hi[1]+lo[1])*0.5];
        for (k,line) in model::list(&c["lines"]).iter().enumerate(){
            let points=model::list(line).iter().filter_map(|index|{
                let j=usize::try_from(index.as_u64()?).ok()?.checked_mul(2)?;
                let u=mesh.get(j)?.as_f64()?.clamp(0.,1023.)/1023.;
                let v=mesh.get(j+1)?.as_f64()?.clamp(0.,1023.)/1023.;
                Some((913.5+(u-mid[0])*scale,240.+(v-mid[1])*scale))
            }).collect::<Vec<_>>();
            if points.len()>1&&lock{d.path(if k>=9{Y}else if k>=7{CORAL}else{MINT},&points,2.1);}
        }
        let src=c["sourceSample"].as_f64().unwrap_or(0.)/48000.+i as f64/30.;
        d.label(if lock{"FACE   /   LOCK"}else{"FACE   /   LOST"},793.,125.,13,if lock{MINT}else{CORAL});
        d.label(&format!("SRC   {src:.3} s"),793.,358.,14,GREY);
    }else{
        d.mid("NO CAMERA TAKE",912.,241.,18,GREY);
    }
    for (i,(name,n)) in [("YAW",p.yaw),("PITCH",p.pitch),("ROLL",p.roll),
        ("GAZE X",p.look[0]),("GAZE Y",p.look[1]),("JAW",p.lips[0]),("SMILE",p.smile)].into_iter().enumerate(){
        let y=132.+i as f64*37.;
        d.label(name,1071.,y,14,GREY);
        d.rect(PANEL,1152.,y-4.,146.,8.,3.);
        let a=if i<5{73.}else{0.};
        let b=if i<5{n as f64*73.}else{n as f64*146.};
        d.rect(if i<3{LILAC}else if i<5{Y}else{MINT},1152.+a+b.min(0.),y-4.,b.abs(),8.,3.);
        d.end(&format!("{n:+.2}"),1387.,y,14,TEXT);
    }
    for (i,k) in avatar::DIALS.iter().enumerate(){
        let x=766.+91.5*i as f64;
        let over=d.hit(Action::Deck(Op::Avatar(22+i)),x,446.,83.,182.);
        let val=p.dials[i] as f64;
        let y=446.+(1.-val)*182.;
        let col=if over{TEXT}else if i<3{MINT}else if i<5{CORAL}else{Y};
        d.mid(k,x+41.,422.,14,TEXT);
        for j in 0..11{d.rect(PANEL,x+16.,445.+18.2*j as f64,51.,2.,0.);}
        d.rect(PANEL,x+38.,446.,6.,182.,3.);
        d.rect(col,x+38.,y,6.,628.-y,3.);
        d.rect(col,x+18.,y-6.,46.,12.,3.);
        let label=if i==6{format!("{:+.0} ms",(val-0.5)*400.)}else{format!("{:.0}%",val*100.)};
        d.mid(&label,x+41.,651.,14,col);
    }
    for (k,title) in ["SET NEUTRAL","RESET"].iter().enumerate(){
        let x=770.+k as f64*188.;
        let over=d.hit(Action::Deck(Op::Avatar(29+k)),x,688.,175.,48.);
        let on=k==0&&p.calibrated;
        d.rect(if over||on{MINT}else{PANEL},x,688.,175.,48.,8.);
        d.mid(title,x+87.,712.,15,if on||over{BLACK}else{TEXT});
    }
    let hot=d.hit(Action::Play,1152.,688.,245.,48.);
    d.rect(if hot{TEXT}else{MINT},1152.,688.,245.,48.,8.);
    d.mid(if s.transport_running(){"PAUSE"}else{"PLAY"},1275.,712.,16,BLACK);
    let hot=d.hit(Action::Seek,765.,748.,633.,50.);
    d.rect(if hot{LILAC}else{PANEL},765.,764.,633.,15.,4.);
    d.rect(MINT,765.,764.,633.*s.frame as f64/s.time.frames as f64,15.,4.);
    d.label("LENS",36.,747.,15,GREY);
    choices(d,s,111.,722.,159.,12);
}
