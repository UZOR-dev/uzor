//! The app window and the editor use the same commands, including in the simulated caption.
use super::*;
use super::super::workshop::{LABELS,STYLE_TEXT};

fn pill(d:&mut Draw<'_>,cmd:W,r:Rect,name:&str,light:bool){
    let hot=d.hit(A::Work(cmd),r.x,r.y,r.width,r.height);
    if hot{d.rect(if light{"#645bd21a"}else{"#ffffff24"},r.x,r.y,r.width,r.height,6.);}
    d.mid(name,r.center_x(),r.center_y(),13,if light{INK}else{"#f0f3ff"});
}

impl Boring{
    pub(crate) fn custom_title(&self)->bool{
        self.work.active&&self.mount.as_ref().is_some_and(|m|m.caption)
            &&!self.work.standalone&&!self.work.edit&&self.work.doc.style[0]!=0
    }

    pub(crate) fn title_tools(&self,d:&mut Draw<'_>,scale:f64){
        let s=&self.work;
        let Some(i)=d.hits.iter().position(|(key,_)|*key==A::Frame(0))else{return;};
        let r=d.hits.remove(i).1;
        let (w,h)=(r.width/scale,r.height/scale);
        let modal=s.overlay!=Overlay::None||s.typing.as_ref().is_some_and(|(op,_)|matches!(op,W::Name|W::Rename));
        d.c.save();d.c.translate(r.x,r.y);d.c.scale(scale,scale);
        let mut t:Draw=Surface{c:d.c,x:r.x,y:r.y,scale,hot:self.hot,hits:vec![],geometry:None};
        if s.doc.style[0]==3{
            self.unified_top(&mut t,Rect::new(0.,0.,w,h),true);
            t.c.restore();
            d.hits.extend(t.hits.into_iter().filter(|(k,_)|!modal||matches!(k,A::Frame(_))));
            return;
        }
        let mut x=7.;
        if s.doc.menu{pill(&mut t,W::Menu,Rect::new(x,2.,34.,h-4.),"☰",false);x+=37.;}
        let width=(w*0.22).clamp(74.,151.);
        let name=short(&s.doc.name,width-23.,13.);
        pill(&mut t,W::Project,Rect::new(x,2.,width,h-4.),&format!("{name}  ▾"),false);
        t.rect(MINT,x+8.,h-2.,width-16.,2.,0.);
        x+=width+3.;
        let drag=((w-x-464.)/2.).clamp(26.,135.);
        if w-x>153.{
            t.hit(A::Frame(11),x,3.,drag,h-5.);
            for j in -1..=1{t.dot("#c6d3e2",x+drag/2.+j as f64*5.,h/2.,1.);}
            x+=drag;
        }
        for (cmd,name,width) in [(W::Lab,"Макеты",71.),(W::Style,"Окно",60.),(W::Gallery,"Образцы",85.),(W::Devices,"Устройства",98.),(W::Shell,"Отдельно",84.)]{
            if x+width>w-131.{continue;}
            pill(&mut t,cmd,Rect::new(x,2.,width,h-4.),name,false);x+=width;
        }
        if w-x>86.{pill(&mut t,W::Run,Rect::new(w-79.,2.,78.,h-4.),"Правка",false);}
        t.hit(A::Frame(0),x,3.,if w-x>86.{w-x-80.}else{(w-x).max(1.)},h-5.);
        t.c.restore();
        d.hits.extend(t.hits.into_iter().filter(|(k,_)|!modal||matches!(k,A::Frame(_))));
    }

    pub(super) fn work_header(&self,d:&mut Draw<'_>,w:f64,y:f64,bar:f64){
        let s=&self.work;
        let edit=s.edit;
        let phone=w<640.;
        let light=!edit&&s.doc.style[0]==2;
        let title=if s.doc.style[0]==3{"#191a20"}else if light{"#f4f6f9"}else if s.doc.style[0]==1{"#151b29"}else{NIGHT};
        d.rect(title,0.,y,w,bar,0.);
        let top=y+(bar-34.)/2.;
        let mut x=6.;
        if !edit&&s.doc.menu{
            pill(d,W::Menu,Rect::new(x,top,34.,34.),"☰",light);x+=36.;
        }
        let end=w-if phone{78.}else{102.};
        let reserve=if edit{if phone{158.}else{363.}}else if phone{80.}else{236.};
        let width=(end-reserve-x).clamp(45.,179.);
        let name=short(&s.doc.name,width-19.,13.);
        pill(d,W::Project,Rect::new(x,top,width,34.),&format!("{name} ▾"),light);
        x+=width+4.;
        if edit{
            let bw=if phone{35.}else{91.};
            btn(d,W::Library,Rect::new(x,top,bw,34.),if phone{"+"}else{"+ Панели"},BLUE,PAPER);
            x+=bw+3.;
            if x+52.+72.<end{pill(d,W::Layers,Rect::new(x,top,52.,34.),"Слои",light);x+=53.;}
        }
        for (cmd,label,bw) in [(W::Lab,"Макеты",70.),(W::Style,"Окно",56.),(W::Gallery,"Коллекция",90.),(W::Breakdown,"Разбор",73.),
            (W::Devices,"Устройства",95.),(W::Shell,if s.standalone{"В устройство"}else{"Отдельно"},110.),
            (W::Undo,"Отменить",80.),(W::Redo,"Повторить",90.),(W::ResetTrial,"Сначала",74.)]{
            if self.mount.is_none()&&matches!(cmd,W::Devices|W::Shell){continue;}
            if x+bw>end||cmd==W::Undo&&s.past.is_empty()||cmd==W::Redo&&s.future.is_empty()
                ||cmd==W::ResetTrial&&!s.doc.panels.iter().any(|p|p.kind==7){continue;}
            pill(d,cmd,Rect::new(x,top,bw,34.),label,light);x+=bw;
        }
        btn(d,W::Run,Rect::new(end,top,w-end-6.,34.),if edit{"Запуск"}else{"Правка"},if light{BLUE}else{MINT},if light{PAPER}else{INK});
    }

    pub(super) fn aux_toolbar(&self,d:&mut Draw<'_>,r:Rect){
        let s=&self.work;
        let dark=s.doc.style[0]==1;
        let (mut x,y)=(r.x+5.,r.y+3.);
        d.rect(if dark{"#1d2535"}else{PAPER},r.x,r.y,r.width,r.height,0.);
        for z in [1,2,3]{
            if s.doc.layout==0&&s.tabs[z]!=0&&s.visible().any(|p|p.zone!=z){
                let active=!s.folded_zones[z];
                let label=match z{1=>"Левая",2=>"Правая",_=>"Снизу"};
                btn(d,W::Side(z),Rect::new(x,y,76.,30.),label,if active{BLUE}else{SOFT},if active{PAPER}else{INK});
                x+=80.;
            }
        }
        let available=r.right()-x-8.;
        let cell=(available/s.visible().count().max(1) as f64).min(146.);
        for (j,p) in s.visible().enumerate(){
            let v=x+cell*j as f64;
            let name=if cell<57.{format!("{}",j+1)}else{short(&p.name,cell-10.,13.)};
            pill(d,W::Jump(p.id),Rect::new(v,y,cell-2.,30.),&name,!dark);
            if p.id==s.focus{d.rect(if dark{MINT}else{BLUE},v+3.,r.bottom()-2.,cell-6.,2.,0.);}
        }
    }

    pub(super) fn style_editor(&self,d:&mut Draw<'_>,r:Rect){
        let s=&self.work;
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let narrow=w<475.;
        let small=h<278.;
        let head=if small{34.}else{54.};
        let foot=if small{29.}else{49.};
        let step=(h-head-foot)/5.;
        d.rect("#16253922",x-3.,y+3.,w+6.,h+4.,15.);
        d.rect(PAPER,x,y,w,h,12.);
        let layout=s.doc.canvas.as_ref().filter(|_|s.overlay_page==1);
        d.label(if layout.is_some(){"Панели"}else if narrow{"Окно"}else{"Настройки окна"},x+16.,y+head/2.,17,INK);
        if s.doc.canvas.is_some(){
            let (action,label)=if layout.is_some(){(W::Style,"Окно")}else{(W::LayoutStyle,"Стыки")};
            text(d,action,r.right()-164.,y+(head-32.)/2.,73.,label,false);
        }
        text(d,W::Close,r.right()-84.,y+(head-32.)/2.,70.,"Готово",false);
        for (k,name) in ["Заголовок","Инструменты","Панели","Стыки","Прокрутка"].iter().enumerate(){
            let (_,row,values)=canvas::STYLE_ROWS[k];
            let (name,labels)=if layout.is_some(){(row,values)}else{(*name,STYLE_TEXT[k])};
            let top=y+head+k as f64*step;
            let wrap=narrow&&step>42.;
            let label=if wrap{17.}else{0.};
            let left=if narrow{12.}else{142.};
            let area=Rect::new(x+left,top+label+2.,w-left-14.,(step-label-4.).clamp(12.,35.));
            if wrap||!narrow{d.label(name,x+16.,if wrap{top+8.}else{area.center_y()},13,DIM);}
            d.rect("#eff1f5",area.x,area.y,area.width,area.height,7.);
            let cell=(area.width-4.)/labels.len() as f64;
            for (j,caption) in labels.iter().enumerate(){
                let u=area.x+2.+j as f64*cell;
                let (active,cmd)=if let Some(c)=layout{(c.style_index(k)==Some(j),W::Fitting(k,j))}
                    else{(s.doc.style[k]==j,W::StyleSet(k,j))};
                let hot=d.hit(A::Work(cmd),u,area.y,cell,area.height);
                if active||hot{d.rect(if active{PAPER}else{"#e0e5f0"},u,area.y+2.,cell,area.height-4.,5.);}
                let t=if layout.is_none()&&cell<96.&&k==0{["ОС","Общий","Стекло","Фон"][j]}else{*caption};
                d.mid(t,u+cell/2.,area.center_y(),if small{11}else{13},if active{BLUE}else{INK});
            }
        }
        let v=r.bottom()-foot;
        d.rect(LINE,x+1.,v,w-2.,1.,0.);
        let hot=d.hit(A::Work(W::Chrome),x+4.,v+2.,w-8.,foot-5.);
        d.label("Кнопки и области захвата",x+16.,v+foot/2.,14,if hot{BLUE}else{INK});
        d.end("›",r.right()-19.,v+foot/2.,22,DIM);
    }

    pub(super) fn gallery(&self,d:&mut Draw<'_>,r:Rect,popup:bool){
        let wide=r.width>=542.;
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let tight=h<300.;
        d.rect("#f5f6fb",x,y,w,h,if popup{16.}else{0.});
        d.label(if wide{"Uzor Boring"}else{"Boring"},x+17.,y+24.,if tight{17}else{21},INK);
        if popup{text(d,W::Close,r.right()-54.,y+7.,41.,"×",false);}
        let extra=if !wide&&!tight{39.}else{0.};
        if !tight{
            let bw=if wide{((w-354.)*0.52).min(176.)}else{(w-37.)*0.53};
            let av=if wide{(w-bw-330.).clamp(90.,142.)}else{w-bw-37.};
            let v=if wide{y+6.}else{y+61.};
            let right=r.right()-if wide&&popup{60.}else{16.};
            let left=if wide{right-av-bw-5.}else{x+16.};
            btn(d,W::Chrome,Rect::new(left,v,bw,33.),"Кнопки окна",NIGHT,MINT);
            btn(d,W::Atlas,Rect::new(left+bw+5.,v,av,33.),"Разборы",BLUE,PAPER);
        }
        let start=if tight{44.}else{67.+extra};
        if !tight{
            d.label(if self.work.doc.panels.is_empty(){"Начни с образца или добавь свою панель"}else if wide{"Образец откроется вместо проекта. Доступна отмена."}else{"Заменит проект. Можно отменить."},x+18.,y+49.,if wide{14}else{12},DIM);
        }
        let tall=!wide&&h>=405.;
        let rows=if tall{4.}else{1.};
        let ph=((h-start-82.)*0.6/rows).max(36.).min(if tall{107.}else{192.});
        for (j,i) in [7,0,1,2].into_iter().enumerate(){
            let cw=if tall{w-26.}else{(w-26.)/4.};
            let u=x+15.+if tall{0.}else{cw*j as f64};
            let v=y+start+if tall{ph*j as f64}else{0.};
            let hot=d.hit(A::Work(W::Pattern(i)),u,v,cw-6.,ph-5.);
            d.rect(if hot{BLUE}else{LINE},u,v,cw-6.,ph-5.,11.);
            d.rect(PAPER,u+2.,v+2.,cw-10.,ph-9.,9.);
            if tall{
                miniature(d,i,Rect::new(u+7.,v+7.,cw*0.39,ph-19.));
                let tx=u+cw*0.39+18.;
                d.label(LABELS[i],tx,v+ph*0.35,16,INK);
                d.label(["Каналы и чат","Графики и лента","Карта и листы","","","","","Общий фон"][i],tx,v+ph*0.65,13,DIM);
            }else{
                if ph>76.{miniature(d,i,Rect::new(u+6.,v+6.,cw-18.,ph-47.));}
                d.mid(&short(LABELS[i],cw-9.,if cw>111.{15.}else{12.}),u+cw/2.-3.,if ph>76.{v+ph-24.}else{v+ph/2.-2.},if cw>111.{15}else{12},if hot{BLUE}else{INK});
            }
        }
        let mid=y+start+rows*ph;
        let cols=if wide{4}else{2};
        let cell=(w-26.)/cols as f64;
        let line=if tight{0.}else{31.};
        if !tight{d.label(if self.work.doc.panels.is_empty(){"Четыре схемы управления"}else{"Применить к текущим панелям"},x+17.,mid+14.,14,DIM);}
        let hh=((r.bottom()-mid-line-47.)/(4/cols) as f64).clamp(23.,68.);
        for i in 0..4{
            let u=x+15.+(i%cols) as f64*cell;
            let v=mid+line+(i/cols) as f64*hh;
            let hot=d.hit(A::Work(W::Pattern(i+3)),u,v,cell-6.,hh-4.);
            d.rect(if hot{"#e0defb"}else{PAPER},u,v,cell-6.,hh-4.,7.);
            d.mid(LABELS[i+3],u+cell/2.-3.,v+(hh-4.)/2.,if cell<154.{12}else{14},if hot{BLUE}else{INK});
        }
        let q=(w-32.)/3.;
        let base=(mid+line+(4/cols) as f64*hh+6.).min(r.bottom()-37.);
        for (j,(cmd,title)) in [(W::New,"С нуля"),(W::Example,"Очередь"),(W::Trial,"Задача S06")].iter().enumerate(){
            text(d,*cmd,x+15.+q*j as f64,base,q-4.,title,j==0);
        }
    }
}

pub(super) fn miniature(d:&mut Draw<'_>,k:usize,r:Rect){
    let (x,y,w,h)=(r.x,r.y,r.width,r.height);
    d.c.save();d.c.clip_rect(x,y,w,h);
    d.rect(if k==7{"#191a20"}else{["#edf0f9","#161c2b","#083d46"][k]},x,y,w,h,6.);
    match k{
        7=>{
            for (u,width) in [(0.04,0.59),(0.66,0.30)]{
                d.rect("#41414b",x+u*w,y+h*0.15,width*w,h*0.7,3.);
                d.rect("#101015",x+u*w+1.,y+h*0.15+1.,width*w-2.,h*0.7-2.,3.);
            }
            for j in 0..3{
                d.rect("#9399a8",x+w*(0.05+0.12*j as f64),y+0.066*h,w*0.08,1.5,0.);
                d.rect(["#44daca","#999fe9","#e8834a"][j],x+w*0.11,y+h*(0.49+j as f64*0.095),w*(0.41-0.058*j as f64),2.,1.);
            }
            d.dot("#a1a0fb",x+w*0.76,y+h*0.35,h*0.06);
            d.rect("#42424a",x+w*0.71,y+h*0.67,w*0.2,h*0.09,3.);
            d.rect("#fec977",x+w*0.76,y+h*0.92,w*0.17,2.,0.);
        }
        0=>{
            d.rect(PAPER,x+w*0.33,y+3.,w*0.64,h-6.,4.);
            for i in 0..4{
                let v=y+h*(0.14+i as f64*0.2);
                d.dot([BLUE,JADE,CORAL,"#4299f7"][i],x+w*0.08,v,h*0.055);
                d.rect("#bcc4d4",x+w*0.15,v-1.,w*0.13,3.,1.);
                let right=i%2==1;
                d.rect(if right{"#5957de"}else{"#e2e7f2"},x+w*if right{0.56}else{0.39},v,w*0.34,h*0.125,h*0.05);
            }
        }
        1=>{
            for i in 0..2{
                let u=x+w*(0.05+0.47*i as f64);
                for j in 0..3{d.rect("#2e3548",u,y+h*(0.25+j as f64*0.25),w*0.42,1.,0.);}
                let pts:Vec<_>=(0..35).map(|j|{
                    let f=j as f64/35.;
                    (u+w*f*0.42,y+h*(0.76-f*0.47+(f*21.).sin()*0.1+(f*53.).cos()*0.07+i as f64*(f*13.).sin()*0.16))
                }).collect();
                d.path(if i==0{MINT}else{"#ff9b72"},&pts,1.8);
            }
        }
        _=>{
            for i in 0..7{
                let pts:Vec<_>=(0..28).map(|j|{
                    let t=j as f64/27.;(x+w*t,y+h*(0.16*i as f64+0.11*(t*7.+i as f64*0.53).cos()))
                }).collect();
                d.path("#277379",&pts,1.3);
            }
            d.dot("#a9ffe225",r.center_x(),r.center_y(),h*0.33);
            d.dot(MINT,r.center_x(),r.center_y(),h*0.21);
            d.dot("#0b4a47",r.center_x(),r.center_y(),h*0.12);
        }
    }
    d.c.restore();
}
