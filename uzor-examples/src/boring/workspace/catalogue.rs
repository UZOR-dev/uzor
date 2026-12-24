//! A live view of the same project that the editor and DevControl use.
use super::*;
use super::super::collection::SAMPLES;

const RAIL:&str="#1c1e29";
const MUTED:&str="#aaaec0";
const ACCENT:&str="#b9acff";

fn ribbon(d:&mut Draw<'_>,x:f64,y:f64){
    for i in 0..3{
        let u=x+i as f64*7.;
        d.path([ACCENT,"#8af1c6","#fce09b"][i],&[(u,y),(u,y+13.),(u+3.,y+17.),(u+7.,y+13.),(u+7.,y)],2.8);
    }
}

fn thumb(d:&mut Draw<'_>,k:usize,r:Rect){
    if k>=22{
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        d.rect(if k==24{"#35363c"}else{"#f4f4fa"},x,y,w,h,3.);
        if k==25{
            d.rect(INK,x+w*0.32,y+h/2.,w*0.36,1.,0.);
            for t in [0.07,0.66]{d.rect("#f6cb44",x+w*t,y+h*0.17,w*0.27,h*0.66,2.);}
        }else if k==22{
            d.rect(JADE,x,y,w,h*0.25,2.);
            d.rect("#a5e5d2",x+5.,y+h*0.38,w-10.,h*0.4,1.);
        }else{
            for i in [0.,1.]{
                let u=x+w*(0.1+i*0.5);
                d.rect(if k==23{BLUE}else if i==0.{"#cb4c45"}else{"#9296a2"},u,y+h*0.27,w*0.3,h*0.46,if k==23{h*0.23}else{1.});
            }
            d.rect(if k==23{BLUE}else{PAPER},x+w*0.4,y+h*0.5,w*0.2,1.,0.);
        }
        return
    }
    if k>=19{
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        d.rect(if k==20{"#1d211e"}else{"#f4f7fb"},x,y,w,h,3.);
        if k==20{
            d.path("#597157",&[(x+2.,y+h*0.4),(x+18.,y+2.),(x+26.,y+h*0.6),(x+w-2.,y+3.),(x+w-2.,y+h-2.),(x+2.,y+h-2.)],0.);
            d.rect("#48d2e7",x+w*0.46,y+1.,1.,h-2.,0.);
        }else{
            for j in 0..3{
                let u=y+h*(0.2+0.29*j as f64);
                d.rect("#8b9aac",x+4.,u,w-9.,1.,0.);
                if k==19{d.path("#009da9",&[(x+17.,u),(x+22.,u-2.),(x+27.,u+1.),(x+32.,u-1.)],1.3);}
                else{d.rect("#2185e7",x+9.+j as f64*7.,u-1.,9.,2.,0.);}
            }
        }
        return
    }
    if k>=8{
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        d.rect(if k==9||k==10{"#d3d8e6"}else{"#101216"},x,y,w,h,4.);
        if k==17{
            for (i,(color,len)) in [("#4981d9",1.),("#df9050",0.9),("#63bf78",0.38),("#db82ac",0.66)].into_iter().enumerate(){
                d.rect(color,x+4.,y+3.+i as f64*(h-5.)/4.,(w-8.)*len,(h-5.)/5.,1.);
            }
        }else if k==15{
            d.rect(PAPER,x+4.,y+h*0.15,10.,4.,2.);
            d.rect("#777985",x+5.,y+h*0.44,w-10.,1.,0.);d.dot(PAPER,x+w*0.45,y+h*0.44,2.);
            d.rect("#444651",x+4.,y+h*0.62,w-8.,h*0.27,2.);
        }else if k==13||k==14{
            d.rect(PAPER,x+4.,y+3.,w*0.52,h-6.,2.);
            for i in 0..if k==13{4}else{6}{
                d.rect(if i%2==1{"#e59b69"}else{"#82c4c0"},x+6.+(i%2) as f64*w*0.23,y+5.+(i/2) as f64*(h-9.)*0.32,w*0.19,(h-10.)*0.27,0.5);
            }
            for i in 0..3{d.rect("#98a4aa",x+w*0.68,y+6.+i as f64*4.,w*0.22,1.,0.);}
        }else if k==9||k==10{
            for j in 0..3{
                d.rect(if j==1{PAPER}else{"#d3d8e6"},x+[0.,0.21,0.70][j]*w,y,[0.21,0.49,0.30][j]*w,h,1.);
            }
            if k==9{for u in [0.21,0.7]{d.rect("#6c7594",x+u*w,y,1.,h,0.);}}
        }else{
            for j in 0..4{d.rect(if j<2{"#4983ed"}else{"#ffae61"},x+4.,y+h*(0.14+j as f64*0.19),w*[0.15,0.34,0.48,0.53][j],h*0.11,1.);}
            if k==12{d.rect("#424558",x,y+h*0.52,w,h*0.48,2.);}
            else{d.rect("#424558",x+w*0.68,y,w*0.32,h,2.);}
        }
        return
    }
    if k>=4{
        super::patterns::miniature(d,[7,0,1,2][k-4],r);
        return;
    }
    let (x,y,w,h)=(r.x,r.y,r.width,r.height);
    d.rect(["#ffffff","#3161ae","#ffffff","#fafbff"][k],x,y,w,h,4.);
    match k{
        0=>{
            d.rect("#c4cbd7",x+w*0.52,y,0.42*w,h,0.);
            d.rect("#fffee9",x+w*0.57,y+3.,w*0.31,h-6.,0.);
            for j in 1..=4{
                d.rect(if j==2{"#32a397"}else{"#d4d7e5"},x+3.,y+h*j as f64/5.,w*0.40,2.,0.);
            }
            d.rect("#ffb780",x+w*0.6,y+h*0.43,w*0.24,2.4,0.);
        }
        1=>for j in 0..3{
            let u=x+3.+(w-4.)/3.*j as f64;
            d.rect([MINT,"#ffc473","#d4b8ff"][j],u,y+3.,w*0.24,2.,0.);
            for a in 0..[2,1,2][j]{d.rect(PAPER,u,y+7.+(h-8.)*0.48*a as f64,w*0.24,(h-9.)*0.4,1.);}
        }
        2=>{
            d.path(JADE,&[(x+4.,y+h*0.39),(x+w*0.33,y+h*0.25),(x+w*0.51,y+h*0.29),(x+w-5.,y+4.)],1.7);
            for j in 0..3{d.rect("#b2bac7",x+4.,y+h*(0.54+j as f64*0.14),w-8.,1.,0.);}
        }
        _=>{
            d.rect("#b2bac7",x+w*0.5,y,1.,h,0.);d.rect("#b2bac7",x,y+h*0.5,w,1.,0.);
            d.path(BLUE,&[(x+6.,y+h-4.),(x+w-6.,y+4.)],1.7);
            d.dot(CORAL,x+w*0.72,y+h*0.32,2.6);
        }
    }
}

impl Boring{
    pub(in crate::boring) fn collection_view(&self,d:&mut Draw<'_>,w:f64,h:f64,index:usize){
        let s=&self.work;
        let sample=&SAMPLES[index];
        let wide=w>=840.&&h>=620.;
        let small=w<545.;
        let side=if wide{222.}else{0.};
        d.rect("#edf0f5",0.,0.,w,h,0.);
        if w<284.||h<282.{d.mid("Расширь окно",w*0.5,h*0.5,14,DIM);return;}
        let head=if wide{72.}else{95.};
        let foot=if h<410.{0.}else if small{61.}else{45.};
        let pad=if wide{22.}else{0.};
        if wide{
            d.rect(RAIL,0.,0.,side,h,0.);
            ribbon(d,20.,24.);
            d.label("Uzor Boring",55.,33.,21,PAPER);
            btn(d,W::New,Rect::new(15.,65.,side-30.,39.),"+  Собрать с нуля","#353846",PAPER);
            let headings=h>=265.+18.*SAMPLES.len() as f64;
            let line=((h-if headings{265.}else{157.})/SAMPLES.len() as f64).clamp(18.,48.);
            let mut y=111.;
            for i in [22,23,25,24,19,20,21,8,18,17,16,15,13,14,9,10,11,12,4,5,6,7,0,1,2,3]{
                let item=&SAMPLES[i];
                let heading=match i{22=>"ЖИВЫЕ МАКЕТЫ",19=>"ВСТРОЕННЫЕ ВИДЖЕТЫ",8=>"ВЗАИМОДЕЙСТВИЕ",11=>"МОБИЛЬНЫЕ",4=>"ПРИЛОЖЕНИЯ",0=>"ИЗ ИССЛЕДОВАНИЯ",_=>""};
                if headings&&!heading.is_empty(){
                    d.label(heading,21.,y+10.,11,MUTED);y+=18.;
                }
                let hot=d.hit(A::Work(W::Pick(i)),9.,y,side-18.,line-1.);
                if index==i||hot{
                    d.rect(if index==i{"#38394e"}else{"#292c3b"},9.,y,side-18.,line-2.,7.);
                    if index==i{d.rect(ACCENT,9.,y+4.,3.,line-10.,1.);}
                }
                let hh=(line-6.).min(34.);
                thumb(d,i,Rect::new(20.,y+(line-hh)/2.-1.,47.,hh));
                d.label(item.name,79.,y+line/2.-1.,14,if i==index||hot{PAPER}else{"#d6d9e8"});
                y+=line;
            }
            d.rect("#393b4a",16.,h-44.,side-32.,1.,0.);
            if d.hit(A::Work(W::Atlas),10.,h-42.,side-20.,41.){d.rect("#393b4a",10.,h-42.,side-20.,41.,6.);}
            d.label("Атлас интерфейсов",21.,h-22.,14,PAPER);
            d.end(&atlas::CASES.len().to_string(),side-21.,h-22.,14,ACCENT);
            d.label(sample.name,side+pad,25.,21,INK);
            if let Some((goal,met))=self.check_sample(){
                let status=if met{format!("Проверено  ·  {}",goal)}else{goal.into()};
                d.dot(if met{JADE}else{BLUE},side+pad+4.,51.,4.);
                d.label(&short(&status,w-side-369.,12.),side+pad+15.,51.,12,if met{JADE}else{DIM});
            }
            if let Some(scene)=s.scene().filter(|_|w>=994.){
                btn(d,W::Scene(scenes::Op::Preview),Rect::new(w-460.,17.,131.,37.),
                    if scene.phone{"По ширине"}else{"На телефоне"},PAPER,INK);
            }
            btn(d,W::Breakdown,Rect::new(w-320.,17.,99.,37.),"Разбор",PAPER,INK);
            btn(d,W::Run,Rect::new(w-212.,17.,137.,37.),"В мастерскую",BLUE,PAPER);
            btn(d,W::Close,Rect::new(w-66.,17.,44.,37.),"×",PAPER,INK);
        }else{
            d.rect(RAIL,0.,0.,w,47.,0.);
            if w>340.{ribbon(d,12.,14.);}
            let start=if w>340.{45.}else{3.};
            let cell=(w-start-38.)/4.;
            for (i,(cmd,name)) in [(W::New,"С нуля"),(W::Atlas,"Эскизы"),(W::Breakdown,"Разбор"),(W::Run,"Правка")].into_iter().enumerate(){
                btn(d,cmd,Rect::new(start+cell*i as f64,6.,cell-2.,35.),name,if i==3{BLUE}else{RAIL},PAPER);
            }
            btn(d,W::Close,Rect::new(w-37.,6.,34.,35.),"×",RAIL,PAPER);
            btn(d,W::Pick((index+SAMPLES.len()-1)%SAMPLES.len()),Rect::new(5.,52.,39.,37.),"‹",PAPER,INK);
            btn(d,W::Pick((index+1)%SAMPLES.len()),Rect::new(w-44.,52.,39.,37.),"›",PAPER,INK);
            d.mid(&format!("{} / {}    {}",index+1,SAMPLES.len(),sample.name),w/2.,70.,14,INK);
        }
        let (x,y)=(side+pad,head);
        let (pw,ph)=(w-x-pad,h-y-foot);
        d.c.save();
        let portrait=wide&&w>=994.&&s.scene().is_some_and(|scene|scene.phone);
        let (left,top,vw,vh)=if portrait{
            let vw=390.;
            let vh=ph.min(844.);
            let u=(x+(pw-vw)*0.5).round();
            let v=(y+(ph-vh)*0.5).round();
            d.rect("#1c263311",u-2.,v-1.,vw+4.,vh+4.,3.);
            (u,v,vw,vh)
        }else{(x,y,pw,ph)};
        d.c.clip_rect(left,top,vw,vh);
        d.c.translate(left,top);
        let mut view:Draw=Surface{c:d.c,x:d.x+d.scale*left,y:d.y+d.scale*top,scale:d.scale,hot:d.hot,hits:vec![],geometry:None};
        self.work_view(&mut view,vw,vh,0.,false);
        view.c.restore();
        d.hits.extend(view.hits);
        if foot>0.{
            let y=h-foot;
            let tx=x+if wide{0.}else{11.};
            if small{
                let hint=match sample.key{
                    "mini"=>"Тяни тренд вниз. Дважды нажми для деталей.",
                    "events"=>"Тяни подпись вниз или нажми дважды.",
                    "inline-value"=>"Тяни вес вниз или нажми дважды.",
                    _=>sample.hint,
                };
                d.label(&short(hint,w-18.,13.),tx,y+17.,13,INK);
                if let Some((goal,met))=self.check_sample(){
                    d.label(if met{"Проверка пройдена"}else{goal},tx,y+39.,12,if met{JADE}else{BLUE});
                }
            }else{
                d.label(&short(sample.hint,pw-16.,13.),tx,y+22.,13,DIM);
            }
        }
        if s.overlay!=Overlay::None||s.typing.as_ref().is_some_and(|(k,_)|matches!(k,W::Name|W::Rename)){
            self.work_popup(d,w,h,0.);
        }
    }

    pub(super) fn review_view(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64){
        let info=self.review();
        let s=&self.work;
        let wide=w>=616.;
        let ww=(w-20.).min(724.);
        let count=s.doc.panels.len().max(1);
        let hh=(h-y-12.).min(202.+count as f64*55.);
        let x=(w-ww)*0.5;
        let top=y+(h-y-hh)*0.45;
        let end=x+ww;
        let bottom=top+hh;
        dismiss_area(d,w,h,y,Rect::new(x,top,ww,hh));
        d.rect(PAPER,x,top,ww,hh,12.);
        d.label("Разбор проекта",x+17.,top+24.,18,INK);
        text(d,W::Close,end-51.,top+8.,39.,"×",false);
        let issue=info["issues"].as_u64().unwrap_or(0);
        let status=if !info["round_trip"].as_bool().unwrap_or(false){"Ошибка чтения рецепта"}
            else if issue>0{"Есть замечания"}else{"Рецепт читается без потерь"};
        if wide{d.end(status,end-62.,top+24.,13,if issue>0{CORAL}else{JADE});}
        let layout=if s.doc.canvas.is_some(){"Вложенные доки"}else{LAYOUT_NAMES[s.doc.layout]};
        let detail=format!("{}   /   Панели  {}   /   Связи  {}   /   {}",s.doc.name,s.doc.panels.len(),info["links"],layout);
        let compact=hh<192.;
        let v=top+if compact{44.}else{81.};
        let extra=if !compact&&hh>223.{62.}else{0.};
        if !compact{d.label(&short(&detail,ww-30.,13.),x+17.,top+54.,13,DIM);}
        let step=((bottom-v-57.-extra)/count as f64).min(55.);
        let nodes=info["nodes"].as_array().unwrap();
        if nodes.is_empty(){d.mid("В проекте ещё нет панелей",w*0.5,v+step*0.45,14,DIM);}
        for (i,p) in s.doc.panels.iter().enumerate(){
            let row=&nodes[i];
            let u=v+i as f64*step;
            let hot=d.hit(A::Work(W::Focus(p.id)),x+8.,u,ww-16.,step);
            d.rect(if hot||p.id==s.focus{"#efeeff"}else{SOFT},x+8.,u,ww-16.,step-1.,4.);
            let cy=u+step/2.;
            if step>=26.{mark(d,p.kind,x+16.,cy-11.);}
            let label=format!("#{}  {}",p.id,p.name);
            let from=if !row["issue"].is_null(){"Нужна связь".into()}
                else if let Some(id)=p.source{format!("← #{}",id)}
                else if s.hidden.contains(&p.id){"Скрыта".into()}else{"—".into()};
            let size=if step<20.{10}else{13};
            d.label(&short(&label,if wide{ww*0.34}else{ww-151.},size as f64),x+46.,cy,size,INK);
            if let Some(c)=s.doc.canvas.as_ref().filter(|_|wide){
                if let Some((path,tab))=c.location(p.id){
                    d.label(&format!("Док {path} · {}",tab+1),x+ww*0.44,cy,size,DIM);
                }
                let f=c.frames.get(&p.id).unwrap_or(&c.frame);
                let label=match (s.bar_owner(0)==Some(p.id),s.bar_owner(1)==Some(p.id),f.local){
                    (true,true,_)=>"Верх и низ",(true,_,_)=>"Верхняя полоса",(_,true,_)=>"Нижняя полоса",
                    (_,_,true)=>"Свои команды",_=>"Без полосы",
                };
                d.label(&short(label,ww*0.22,13.),x+ww*0.58,cy,size,DIM);
            }else if wide{
                d.label(EDGES[p.zone],x+ww*0.44,cy,size,DIM);
                d.label(&short(PLANE_NAMES[s.policy(p.id)],ww*0.22,13.),x+ww*0.58,cy,size,DIM);
            }
            d.end(&from,end-20.,cy,size,if row["issue"].is_null(){JADE}else{CORAL});
        }
        if extra>0.{
            if let Some((goal,met))=self.check_sample(){
                let line=if met{format!("Выполнено   /   {goal}")}else{format!("Проверка   /   {goal}")};
                d.label(&short(&line,ww-31.,13.),x+16.,bottom-103.,13,if met{JADE}else{BLUE});
            }
            let label=if let Some(gap)=info["gap"].as_str(){format!("Вне примера   /   {gap}")}
                else if wide{"Выбери строку для правки панели. Пересборка сохраняет фокус и черновики.".into()}
                else{status.into()};
            d.label(&short(&label,ww-31.,13.),x+16.,bottom-79.,13,DIM);
        }
        let cell=(ww-36.)/3.;
        let full=cell>122.;
        btn(d,W::Measure,Rect::new(x+12.,bottom-46.,cell,34.),if full{"Измерения · F8"}else{"Промер"},JADE,PAPER);
        btn(d,W::Rebuild,Rect::new(x+18.+cell,bottom-46.,cell,34.),if full{"Пересобрать"}else{"Собрать"},NIGHT,PAPER);
        btn(d,W::Export,Rect::new(x+24.+2.*cell,bottom-46.,cell,34.),if full{"Экспорт JSON"}else{"JSON"},BLUE,PAPER);
    }
}
