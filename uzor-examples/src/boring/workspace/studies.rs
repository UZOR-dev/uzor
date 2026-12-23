//! Study panels use a shared selection. Their data is local and synthetic.
use super::*;
use super::super::atlas::{self,CASES,GROUPS};

const DARK:&str="#152136";
const TEAL:&str="#0f8379";
const BLUEGRAY:&str="#516889";
const LIGHT:&str="#f0f4f9";

impl Boring{
    pub(super) fn atlas_view(&self,d:&mut Draw<'_>,r:Rect){
        let s=&self.work;
        let width=r.width.min(980.);
        let x=r.center_x()-width/2.;
        let y=r.y;
        let w=width-24.;
        let h=r.height.min(580.);
        let wide=w>=610.;
        d.rect("#edf1f7",x,y,width,h,13.);
        d.label(if wide{"Архив разборов"}else{"Архив · 67"},x+14.,y+23.,18,DARK);
        if wide{d.label("67 эскизов   /   У каждого отмечено, что ещё не реализовано",x+230.,y+23.,13,DIM);}
        text(d,W::Close,x+width-59.,y+7.,47.,"×",false);
        let side=if wide{151.}else{0.};
        let top=y+48.;
        let rows=if wide{12}else{3};
        let nav=if wide{((h-58.)/12.).min(40.)}else{((h-65.)*0.095).min(36.)};
        let col=if wide{side-6.}else{w/4.};
        for (i,t) in GROUPS.iter().enumerate(){
            let u=x+12.+col*(i/rows) as f64;
            let v=top+nav*(i%rows) as f64;
            btn(d,W::Family(i),Rect::new(u,v,col-3.,nav-2.),&short(t,col-7.,12.),if s.family==i{DARK}else{"#e2e8f1"},if s.family==i{MINT}else{BLUEGRAY});
        }
        let items:Vec<_>=CASES.iter().enumerate().filter(|(_,c)|c.group==s.family).collect();
        let base=if wide{top}else{top+nav*3.+4.};
        let cols=if wide||h<336.{2}else{1};
        let card=(w-side)/cols as f64;
        let step=((y+h-base-8.)/items.len().div_ceil(cols) as f64).min(124.);
        for (j,(index,c)) in items.into_iter().enumerate(){
            let u=x+12.+side+(j%cols) as f64*card;
            let v=base+(j/cols) as f64*step;
            let hot=d.hit(A::Work(W::Case(index)),u,v,card-5.,step-4.);
            d.rect(if hot{"#d5e8ff"}else{PAPER},u,v,card-5.,step-4.,7.);
            let mini=step>=51.&&card>215.;
            let left=if mini{(card*0.31).min(103.)}else{3.};
            if mini{
                let b=Rect::new(u+7.,v+7.,left-8.,step-18.);
                let mut a=b.inset(3.);
                d.rect(if c.style[0]==0{"#c9d7e9"}else{DARK},b.x,b.y,b.width,b.height,4.);
                a.y+=4.;a.height-=if c.style[0]==3{8.}else{4.};
                for k in [3,1,2,0]{
                    let Some(kind)=atlas::kind(c.panes[k])else{continue;};
                    let mut q=a;
                    let gap=if c.style[3]==1{0.8}else{2.5};
                    match k{
                        3=>{q.height*=0.29;q.y=a.bottom()-q.height;a.height-=q.height+gap;}
                        1=>{q.width*=0.28;a.x+=q.width+gap;a.width-=q.width+gap;}
                        2=>{q.width*=0.33;q.x=a.right()-q.width;a.width-=q.width+gap;}
                        _=>{}
                    }
                    d.rect(HUES[kind],q.x,q.y,q.width,q.height,1.5);
                    if q.height>11.&&q.width>12.{
                        for n in 1..=3{d.rect("#ffffff7a",q.x+3.,q.y+q.height*n as f64/4.,(q.width-6.)*(1.-n as f64*0.09),1.2,0.);}
                    }
                }
            }
            let tx=u+left+9.;
            let tw=card-left-20.;
            if step>=38.{d.label(&short(c.exercise(),tw,12.),tx,v+step*0.28,12,TEAL);}
            d.label(&short(c.title,tw,14.),tx,v+step*if step<38.{0.46}else{0.59},14,DARK);
            if step>86.{
                let names=format!("Вне примера · {}",c.gap);
                d.label(&short(&names,tw,12.),tx,v+step*0.82,12,DIM);
            }
        }
    }

    pub(super) fn study_widget(&self,d:&mut Draw<'_>,p:&Panel,r:Rect){
        let s=&self.work;
        let id=p.id;
        let l=&s.live[&id];
        let index=s.route(id).min(5);
        let case=s.doc.case.map(|i|&CASES[i]);
        let group=case.map_or(match p.kind{13=>5,16=>11,17=>7,18=>8,_=>3},|c|c.group);
        let rows=atlas::rows(group);
        let value=|j|atlas::value(group,j);
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let (cx,cy)=(r.center_x(),r.center_y());
        if w<89.||h<40.{d.mid(&short(&p.name,w,12.),cx,cy,12,BLUEGRAY);return;}
        let board=Rect::new(d.x+x*d.scale,d.y+y*d.scale,w*d.scale,h*d.scale);
        l.board.set(Some(board));
        let (ox,oy,k)=(d.x,d.y,d.scale);
        let drag=|j|if s.floating==Some(W::Object(id,j)){
            s.pointer.filter(|&pt|pointer::inside(board,pt)).map(|pt|((pt.0-ox)/k,(pt.1-oy)/k))
        }else{None};
        let context=case.map_or(GROUPS[group],|c|c.title);
        let key=case.map_or("",|c|c.key);
        if p.kind==20||p.kind==19&&s.doc.panels.iter().any(|q|q.kind==20&&q.source==Some(id)){
            self.slope(d,p,r);return;
        }
        if key=="field-pair"&&matches!(p.kind,14|18)&&h>=207.&&w>=180.{
            self.linked_sheet(d,p,r,index);return;
        }
        if key=="daily-payments"&&matches!(p.kind,14|17)&&h>=117.&&w>=194.{
            self.payments(d,p,r,index);return;
        }
        match p.kind{
            13=>{
                let large=h>226.&&w>=288.;
                let start=if large{82.}else{33.};
                d.rect(if large{"#25539e"}else{"#eef2f6"},x,y,w,h,0.);
                if large{
                    for i in 0..28{
                        d.rect("#75a1ed0a",x,y+i as f64*h/28.,w,h-i as f64*h/28.,0.);
                    }
                }
                let step=w/3.;
                let stage=|j:usize|l.stage[j].unwrap_or(j/2);
                let mut count=[0usize;3];
                for j in 0..6{count[stage(j)]+=1;}
                let rh=((h-start-3.)/(*count.iter().max().unwrap() as f64)).clamp(1.,137.);
                let target=if let Some(W::Object(i,j))=s.floating{
                    if i==id{drag(j).map(|(px,_)|(((px-x)/step) as usize).min(2))}else{None}
                }else{None};
                for (j,name) in ["Запрос","В работе","Закрыто"].into_iter().enumerate(){
                    let a=x+j as f64*step;
                    if target==Some(j){d.rect("#ffffff45",a+1.,y+2.,step-2.,h-6.,6.);}
                    if large{
                        d.rect(["#9fd8fa","#ffe094","#98ebcd"][j],a+4.,y+6.,step-8.,27.,4.);
                        let sum:i32=(0..6).filter(|&n|stage(n)==j).map(|n|atlas::AMOUNTS[n]).sum();
                        d.mid(&format!("{sum} ₽"),a+step*0.5,y+55.,if step>145.{19}else{14},PAPER);
                    }else{d.rect([BLUEGRAY,"#dc9446",TEAL][j],a+4.,y+2.,step-8.,3.,1.);}
                    d.label(&short(name,step-34.,13.),a+8.,y+19.,13,INK);
                    d.end(&count[j].to_string(),a+step-8.,y+19.,12,INK);
                }
                if rh<14.{return;}
                // Paint the moving card last while keeping its original grip registered.
                let moving=(0..6).find(|j|drag(*j).is_some());
                for j in (0..6).filter(|j|Some(*j)!=moving).chain(moving){
                    let col=stage(j);
                    let u=x+col as f64*step+4.;
                    let v=y+start+(0..j).filter(|n|stage(*n)==col).count() as f64*rh;
                    if moving==Some(j){d.rect("#ffffff30",u,v,step-8.,rh-4.,6.);}
                    let hot=d.hit(A::Work(W::Object(id,j)),u,v,step-8.,rh-4.);
                    let (u,v)=drag(j).map_or((u,v),|(a,b)|(a-step/2.,b-rh/2.));
                    let active=j==index;
                    d.rect(if hot||active{"#d8eaff"}else{PAPER},u,v,step-8.,rh-4.,6.);
                    if active{d.rect(BLUE,u,v+3.,3.,rh-10.,1.);}
                    d.label(&short(rows[j],step-28.,14.),u+10.,v+((rh-5.)/2.).min(19.),14,DARK);
                    if rh>49.{d.label(&short(&value(j),step-29.,13.),u+10.,v+38.,13,TEAL);}
                    if rh>110.&&step>111.{
                        d.label(&format!("Заявка  № {}",150+j),u+10.,v+67.,12,DIM);
                        d.rect("#d4ddeb",u+10.,v+84.,step-28.,1.,0.);
                    }
                    if rh>77.&&step>93.{
                        d.dot(["#f6b073","#89bad3","#ab99e7"][j%3],u+16.,v+rh-21.,7.);
                        d.label(["Ира","Пётр","Лео"][j%3],u+28.,v+rh-21.,12,DIM);
                    }
                }
            }
            14|18=>{
                let paper=p.kind==18;
                let edge=if paper&&w>225.{18.}else{5.};
                if paper{d.rect("#293142",x,y,w,h,0.);d.rect(PAPER,x+edge,y+6.,w-2.*edge,h-12.,2.);}
                let a=x+edge+7.;
                let end=r.right()-edge-7.;
                let title=if paper{"Счёт  № 0248"}else{context};
                let offset=if h>161.{43.}else{7.};
                if offset>8.{
                    d.label(&short(title,end-a-24.,15.),a+3.,y+25.,15,INK);
                    if w>254.{d.end(if paper{"1 / 1"}else{"06 строк"},end-4.,y+25.,12,DIM);}
                }
                let n=(((h-offset-7.)/21.).floor() as usize).clamp(1,6);
                let step=((h-offset-7.)/n as f64).min(48.);
                for j in (index/n*n..6).take(n){
                    let v=y+offset+j.rem_euclid(n) as f64*step;
                    let active=j==index;
                    let hot=d.hit(A::Work(W::Entry(id,j)),a,v,end-a,step);
                    d.rect(if active{"#dbeefb"}else if hot{LIGHT}else{PAPER},a,v,end-a,step,2.);
                    d.rect("#dce4ef",a,v+step-1.,end-a,0.8,0.);
                    if active{d.rect(TEAL,a,v,3.,step,0.);}
                    let right=if w>181.{(w*0.40).min(110.)}else{0.};
                    d.label(&short(rows[j],end-a-right-13.,13.),a+8.,v+step/2.,13,DARK);
                    if right>0.{
                        if paper{d.rect(if active{"#96c9ff"}else{"#e7f6d5"},end-right,v+3.,right,step-6.,2.);}
                        d.end(&short(&value(j),right-10.,13.),end-5.,v+step/2.,13,if active{TEAL}else{INK});
                    }
                }
            }
            15=>{
                d.rect(LIGHT,x,y,w,h,0.);
                let u=x+14.;
                let name=rows[index];
                d.label(&short(name,w-28.,16.),u,y+20.,16,INK);
                if h>62.{d.label(&short(&value(index),w-28.,19.),u,y+49.,19,TEAL);}
                if key=="queue"&&h>284.&&w>=136.{
                    let board=&s.live[&s.entry_owner(id)];
                    let stage=board.stage[index].unwrap_or(index/2);
                    d.rect("#d3dfeb",u,y+70.,w-28.,1.,0.);
                    d.label("Стадия",u,y+91.,12,DIM);
                    d.rect(["#c9e8ff","#ffe7ad","#c0ebd9"][stage],u,y+106.,w-28.,30.,5.);
                    d.label(["Запрос","В работе","Закрыто"][stage],u+8.,y+121.,13,INK);
                    d.label("Ответственный",u,y+163.,12,DIM);
                    d.dot(["#f6b073","#89bad3","#ab99e7"][index%3],u+9.,y+192.,8.);
                    d.label(["Ира","Пётр","Лео"][index%3],u+24.,y+192.,14,INK);
                    d.label(&format!("Заявка  № {}",150+index),u,y+232.,13,DIM);
                    btn(d,W::Entry(id,(index+1)%6),Rect::new(u,r.bottom()-43.,w-28.,34.),"Следующая  ›",PAPER,TEAL);
                    return;
                }
                if h>126.{
                    d.rect("#d3dfeb",u,y+70.,w-28.,1.,0.);
                    d.label(&short(context,w-28.,13.),u,y+89.,13,DIM);
                }
                if h>157.{d.label(&format!("Позиция  {} / 6",index+1),u,y+116.,13,DIM);}
                if h>91.{btn(d,W::Entry(id,(index+1)%6),Rect::new(u,r.bottom()-34.,w-28.,27.),"Далее  ›",PAPER,TEAL);}
            }
            16=>{
                let dark=group==11;
                d.rect(if dark{DARK}else{LIGHT},x,y,w,h,0.);
                for j in 1..(h/19.) as usize{for i in 1..(w/19.) as usize{d.dot(if dark{"#34455a"}else{"#d0dce8"},x+i as f64*19.,y+j as f64*19.,1.);}}
                let ww=(w*0.26).min(119.);
                let hh=(h*0.24).min(59.);
                let pos=|j:usize|{
                    let [a,b]=l.nodes[j].unwrap_or([[0.16,0.34],[0.48,0.19],[0.84,0.33],[0.48,0.55],[0.84,0.79],[0.16,0.82]][j]);
                    let (u,v)=drag(j).unwrap_or((x+w*a,y+h*b));
                    (u.clamp(x+ww/2.,r.right()-ww/2.),v.clamp(y+hh/2.,r.bottom()-hh/2.))
                };
                for (a,b) in [(0,1),(0,3),(1,2),(3,2),(3,4),(5,3)]{
                    let (u,v)=pos(a);let (e,f)=pos(b);
                    let k=if a==index||b==index{"#f49747"}else{"#889fb9"};
                    if dark||key=="elbows"{d.path(k,&[(u,v),((u+e)/2.,v),((u+e)/2.,f),(e,f)],1.8);}
                    else{d.path(k,&[(u,v),(e,f)],1.8);}
                }
                for j in 0..6{
                    let (a,b)=pos(j);
                    let (u,v)=(a-ww/2.,b-hh/2.);
                    let hot=d.hit(A::Work(W::Object(id,j)),u,v,ww,hh);
                    let active=j==index||hot;
                    d.rect(if active{TEAL}else if dark{"#34475d"}else{PAPER},u,v,ww,hh,5.);
                    d.mid(&short(rows[j],ww-10.,13.),a,b,13,if active||dark{PAPER}else{INK});
                    for dx in [0.,ww]{d.dot("#91b9d1",u+dx,b,3.);}
                }
            }
            17=>{
                d.rect(DARK,x,y,w,h,0.);
                let slot=w/6.;
                let u=x+slot*(index as f64+0.5);
                d.rect("#51c2a526",u-slot/2.,y,slot,h,0.);
                let points:Vec<_>=(0..60).map(|n|{
                    let a=n as f64;
                    (x+w*a/59.,y+h*(0.62+0.085*(a*0.6).cos()+0.13*(a*0.21).sin()-0.15*(a*0.93).cos().max(0.)))
                }).collect();
                for j in 1..6{d.rect("#344356",x+slot*j as f64,y,0.8,h,0.);}
                d.path(MINT,&points,1.9);
                d.rect("#f6af75",u,y,1.4,h,0.);
                d.dot("#f6af75",u,points[index*10+5].1,4.);
                d.label(&short(&format!("{}  /  {}  ·  {}",context,rows[index],value(index)),w-18.,13.),x+9.,y+14.,13,PAPER);
                if h>134.&&slot>49.{for j in 0..6{d.mid(&short(rows[j],slot-4.,11.),x+slot*(j as f64+0.5),r.bottom()-13.,11,if index==j{MINT}else{PAPER});}}
                d.hit(A::Work(W::Scrub(id)),x,y,w,h);
            }
            19=>{
                let v=s.slider.filter(|(i,_)|*i==id).map_or(p.level,|(_,n)|n);
                let n=24+index as u32*6;
                d.label(&short(&format!("{n} × {v} = {}",n*v),w-18.,16.),x+9.,y+18.,16,TEAL);
                if h>99.{
                    for j in 0..12{
                        let height=(h-74.)*(j+1) as f64/12.*v as f64/100.;
                        d.rect(if j%6==index{TEAL}else{"#a7d6cf"},x+10.+(w-20.)*j as f64/12.,r.bottom()-40.-height,(w-20.)/12.-2.,height,2.);
                    }
                }
                if h>=59.{
                    d.rect(LINE,x+12.,r.bottom()-20.,w-24.,4.,2.);
                    d.dot(TEAL,x+12.+(w-24.)*v as f64/100.,r.bottom()-18.,7.);
                    d.hit(A::Work(W::Slide(id)),x+12.,r.bottom()-34.,w-24.,31.);
                }
            }
            _=>{}
        }
    }
}
