//! One set of operations for DevControl, the workshop and headless authoring.
use super::*;
use bundle::Image;
const KEYS:&[(&str,&str)]=&[
    ("desk","Мастерская"),("reset","Сначала"),("prev","Назад"),("step","Шаг"),("replay","Повтор"),
    ("record","Запись"),("branch","Ветка"),("restore","Вернуть"),("first","К сбою"),("minimize","Сократить"),
    ("isolate","Изолировать"),("model","Модель"),("compose","Собрать"),("swap","Позиция"),("bind","Связь"),
    ("save","Сохранить"),("open","Открыть"),("explore","Обойти"),("export","Экспорт"),("import","Импорт"),
    ("hus","В HUS"),("inspect","Отчёт"),("pair","Пара"),("hits","Попадания"),("pixels","Пиксели"),
    ("fault","Дубль"),("graph","Граф"),("more","Ещё"),("verify","Сверить"),
    ("actions","Действия"),("page","Далее")
];
pub(in crate::boring) fn command(i:usize)->String{
    match i{
        1900..=2027=>format!("edge/{}",i-1900),
        2100..=2399=>format!("choice/{}",i-2100),
        1600..=1899=>format!("a/node/{}",i-1600),
        1000..=1599=>format!("b/{}",command(i-900)),
        100..=399=>format!("node/{}",i-100),
        400..=699=>format!("act/{}",i-400),
        700.. =>format!("seek/{}",i-700),
        _=>KEYS[i].0.into()
    }
}
pub(in crate::boring) fn label(i:usize)->&'static str{
    KEYS.get(i).map_or("Выбрать",|p|p.1)
}
impl Boring {
    pub(in crate::boring) fn inspect_action(&mut self,i:usize){
        if i==0{
            if let Some(desk)=&self.desk{
                if !desk.busy(){self.desk=None;}
                return
            }
            self.work.overlay=super::super::Overlay::None;
            match Desk::open(Options::default(),panel::example(false)){
                Ok(d)=>self.desk=Some(Box::new(d)),
                Err(e)=>self.work.notice=e,
            }
            return
        }
        let Some(d)=&mut self.desk else{return};
        if d.busy(){return}
        let i=match i{1000..=1599=>i-900,1600..=1899=>i-1500,2100..=2399=>i-1700,_=>i};
        let op=match i{
            1900..=2027=>format!("edge={}",i-1900),
            100..=399=>format!("select={}",d.nodes().get(i-100).and_then(|n|n["selector"].as_str()).unwrap_or("")),
            400..=699=>format!("act={}",i-400),
            700.. =>format!("seek={}",i-700),
            _=>command(i)
        };
        let res=if op=="explore"{d.background()}else{d.perform(&op)};
        if let Err(e)=res{d.message=e;}
    }
}

const BG:&str="#10161f";
const SIDE:&str="#171f2b";
const LINE:&str="#2c3747";
const INK:&str="#e6edf7";
const MUTED:&str="#9aaac3";
const MINT:&str="#73e1bd";
const CORAL:&str="#ff987e";
fn short(t:&str,n:usize)->String{
    if t.chars().count()<=n{t.into()}else{format!("{}…",t.chars().take(n.saturating_sub(1)).collect::<String>())}
}
fn txt(v:&Value)->String{
    if v.is_null(){"—".into()}else if let Some(s)=v.as_str(){s.into()}else{v.to_string()}
}
fn button(d:&mut Draw,i:usize,x:f64,y:f64,w:f64,active:bool){
    let hot=d.hit(A::Work(W::Audit(i)),x,y,w,28.);
    d.rect(if active{MINT}else if hot{"#3e506c"}else{"#232f40"},x,y,w,28.,6.);
    d.mid(label(i),x+w/2.,y+14.,12,if active{BG}else{INK});
}
impl Desk {
    pub(in crate::boring) fn busy(&self)->bool{self.job.is_some()}
    pub(in crate::boring) fn draw(&self,d:&mut Draw,w:f64,h:f64){
        // A single logical work surface keeps all controls in reach in a small host.
        let scale=(w/1180.).min(h/760.).min(1.);
        if scale<=0.{return}
        d.c.scale(scale,scale);d.scale=scale;
        let (w,h)=(w/scale,h/scale);
        let right=w-250.;
        let left=226.;
        let span=right-left;
        let r=&self.report;
        let pos=self.pos();
        let review=&r["review"]["report"];
        let verdict=if review["status"].is_string(){&review["status"]}else{&r["status"]};
        let bad=verdict=="fail";
        d.rect(BG,0.,0.,w,h,0.);
        d.rect(SIDE,0.,0.,w,54.,0.);
        d.rect(LINE,0.,53.,w,1.,0.);
        button(d,0,14.,13.,98.,false);
        d.label("Boring  /  Проверка",128.,27.,16,INK);
        d.label(&short(&txt(&self.case["id"]),24),305.,27.,14,MUTED);
        let mut x=w-14.;
        for (i,b) in [(21,68.),(20,66.),(19,72.),(18,76.),(16,76.),(15,92.),(17,82.)]{
            x-=b;button(d,i,x,13.,b,i==17);x-=6.;
        }
        d.rect(SIDE,0.,54.,left,h-54.,0.);
        d.rect(SIDE,right,54.,250.,h-54.,0.);
        d.label("КОМПОНЕНТ",16.,80.,11,MINT);
        if self.nodes().len()>6{button(d,27,149.,65.,61.,false);}
        for (i,n) in self.nodes().iter().enumerate().skip(self.offset).take(6){
            let y=104.+(i-self.offset) as f64*48.;
            let hot=d.hit(A::Work(W::Audit(100+i)),10.,y,left-20.,44.);
            let active=n["selector"]==self.selected;
            if hot || active {d.rect(if active{"#214541"}else{LINE},10.,y,left-20.,44.,6.);}
            d.label(&short(&txt(&n["selector"]),22),21.,y+13.,14,if active{MINT}else{INK});
            d.label(&short(&format!("{}  ·  {}",txt(&n["slot"]),txt(&n["role"])),26),21.,y+31.,11,MUTED);
            if n["enabled"]==false{d.dot(CORAL,199.,y+14.,3.);}
        }
        if self.nodes().is_empty(){d.label("Нет дерева B1",16.,128.,13,MUTED);}
        d.rect(LINE,16.,402.,left-32.,1.,0.);
        d.label("СЛОТ И СВЯЗЬ",16.,427.,11,MINT);
        let node=self.nodes().iter().find(|n|n["selector"]==self.selected).unwrap_or(&Value::Null);
        for (j,key) in ["binding","rect","layout_parent","input_parent","overlay_owner"].iter().enumerate(){
            let y=454.+j as f64*22.;
            d.label(key,16.,y,11,MUTED);d.end(&short(&txt(&node[*key]),17),left-15.,y,11,INK);
        }
        button(d,10,14.,570.,112.,!self.case["fixture"]["isolated"].is_null());
        button(d,11,132.,570.,80.,false);button(d,13,14.,604.,98.,false);button(d,14,118.,604.,94.,false);
        button(d,12,14.,638.,198.,true);
        d.label("ЭФФЕКТЫ",16.,h-63.,11,MUTED);
        d.label(&short(&format!("A {}   B {}",txt(&r["a"]["effects"]["counts"]["save"]),txt(&r["b"]["effects"]["counts"]["save"])),26),16.,h-34.,15,INK);
        button(d,29,right+14.,66.,92.,self.choices_open);
        button(d,5,right+154.,66.,80.,self.recording);
        let timeline=self.imported.as_ref().map(|(_,rep,p)|(array(&rep["frames"]),*p));
        let (list,current)=timeline.unwrap_or((self.steps(),pos.saturating_sub(1)));
        if self.choices_open && self.mode!=4{
            for (i,a) in self.actions().iter().enumerate().skip(self.page).take(8){
                if i>=300 {break}
                let y=106.+(i-self.page) as f64*35.;
                let why=explore::allowed(r,a).err();
                if why.is_none() && d.hit(A::Work(W::Audit(2100+i)),right+10.,y,228.,33.){
                    d.rect("#2b3c53",right+10.,y,228.,33.,5.);
                }
                let params=if why.is_some(){why.unwrap()}else{txt(&a["params"])};
                d.label(&short(&format!("{}   {}",txt(&a["selector"]),txt(&a["method"])),27),
                    right+16.,y+10.,12,if a["allowed"]==true{INK}else{CORAL});
                d.label(&short(&params,32),right+16.,y+25.,11,MUTED);
            }
            button(d,30,right+14.,389.,222.,false);
        }else{for (i,s) in list.iter().enumerate().skip(current.saturating_sub(4)).take(8){
            let idx=if timeline.is_some(){i}else{i+1};
            let y=106.+(i-current.saturating_sub(4)) as f64*39.;
            let hot=d.hit(A::Work(W::Audit(700+idx)),right+10.,y,230.,36.);
            if hot || (i==current && (timeline.is_some()||pos>0)){d.rect("#2b3c53",right+10.,y,230.,36.,6.);}
            let name=if timeline.is_some(){txt(&s["step_id"])}else{txt(&s["id"])};
            d.label(&format!("{idx:02}"),right+18.,y+18.,11,MUTED);
            d.label(&short(&name,19),right+47.,y+18.,13,INK);
            d.end(&short(&txt(&s["method"]),7),w-20.,y+18.,11,MUTED);
        }}
        button(d,6,right+14.,426.,104.,false);button(d,7,right+124.,426.,112.,false);
        button(d,8,right+14.,460.,104.,bad);button(d,9,right+124.,460.,112.,false);
        d.label("ПЕРВОЕ РАСХОЖДЕНИЕ",right+16.,519.,11,MUTED);
        let f=if review["cases"][0]["first"].is_object(){&review["cases"][0]["first"]}else{&r["first"]};
        d.label(&short(&txt(&f["field"]),26),right+16.,547.,15,if bad{CORAL}else{INK});
        d.label(&short(&format!("{}   № {}",txt(&f["step_id"]),txt(&f["seq"])),31),right+16.,572.,12,INK);
        for (i,side) in ["a","b"].iter().enumerate(){
            d.label(&short(&format!("{}   {}",side.to_uppercase(),txt(&f[*side])),28),right+16.,599.+i as f64*22.,13,MUTED);
        }
        button(d,25,right+14.,h-51.,104.,self.case["b"]["defect"]=="double_save");
        button(d,28,right+124.,h-51.,112.,false);

        let mut x=left+18.;
        for (i,b,m) in [(22,56.,0),(23,98.,1),(24,75.,2),(26,60.,4)]{
            button(d,i,x,68.,b,self.mode==m);x+=b+5.;
        }
        let status=if self.busy(){"Обход…"}else if bad{"Расхождение"}else if verdict=="pass"{"Совпадает"}else{"Просмотр"};
        d.end(&format!("{status}   {pos} / {}",self.steps().len()),right-18.,82.,14,if bad{CORAL}else{MINT});
        self.stage(d,left+18.,122.,span-36.,h-410.);
        let y=h-262.;
        for (i,a) in [1,2,3,4].into_iter().enumerate(){button(d,a,left+18.+i as f64*82.,y,76.,a==3);}
        d.end(&format!("Δ hit  {}    Δ px  {}",txt(&r["hits"]["changed"]),txt(&r["pixels"]["changed"])),right-18.,y+14.,13,MUTED);
        d.rect(LINE,left+18.,y+46.,span-36.,1.,0.);
        d.label("МАРШРУТ ВВОДА",left+18.,y+69.,11,MUTED);
        for (i,e) in array(&r["events"]).iter().rev().take(4).enumerate(){
            let yy=y+96.+i as f64*24.;
            let ink=if e["seq"]==f["seq"]{CORAL}else{INK};
            d.label(&format!("#{}    {} ms",e["seq"],e["t_ms"]),left+18.,yy,12,MUTED);
            d.label(&short(&format!("{}  {}",txt(&e["input"]["method"]),txt(&e["input"]["a"]["phase"])),18),left+138.,yy,12,ink);
            d.label(&short(&format!("A  {}    B  {}",txt(&e["a"]["route"]["target"]),txt(&e["b"]["route"]["target"])),28),left+305.,yy,12,ink);
            d.end(&short(&format!("focus  {}",txt(&e["b"]["interaction"]["focus"])),19),right-18.,yy,12,MUTED);
        }
        let msg=if self.message.is_empty(){
            if self.recording{"Выбери элемент в A или B, чтобы добавить действие"}
            else{"Нажми на элемент для разбора. F9 включает запись."}
        }else{&self.message};
        d.label(&short(msg,(span/7.) as usize-6),left+18.,h-31.,13,if self.message.is_empty(){MUTED}else{MINT});
    }
    fn stage(&self,d:&mut Draw,x:f64,y:f64,w:f64,h:f64){
        if self.mode==4{
            let g=&self.graph;
            let info=&g["coverage"];
            d.label(&format!("{} состояний     {} переходов     {} повторов",array(&g["nodes"]).len(),
                array(&g["edges"]).len(),txt(&info["revisits"])),x,y+20.,17,MINT);
            d.label(&format!("Семейства {} / {}      Элементы {} / {}      Пропуски {}",
                txt(&info["families"]["visited"]),txt(&info["families"]["total"]),
                txt(&info["instances"]["visited"]),txt(&info["instances"]["total"]),array(&g["skipped"]).len()),x,y+52.,13,INK);
            d.label(&short(&format!("Блокировки {}    {}",txt(&g["blocked"]),txt(&g["missing"])),75),x,y+80.,13,CORAL);
            button(d,30,x+w-84.,y+6.,84.,false);
            for (i,edge) in array(&g["edges"]).iter().enumerate().skip(self.page).take(8){
                let yy=y+114.+(i-self.page) as f64*27.;
                if d.hit(A::Work(W::Audit(1900+i)),x,yy-12.,w,24.){d.rect(LINE,x,yy-12.,w,24.,5.);}
                d.label(&format!("{}   →   {}",edge["from"],edge["to"]),x,yy,13,MUTED);
                d.label(&short(&txt(&edge["action"]["selector"]),28),x+100.,yy,13,INK);
                d.end(&format!("{}   {}",txt(&edge["status"]),txt(&edge["stop"])),x+w,yy,12,MUTED);
            }
            return
        }
        let planes:&[&str]=match self.mode{1=>&["hits"],2=>&["pixels"],3=>&["overview"],_=>&["a","b"]};
        let card=(w+16.)/planes.len() as f64;
        for (index,&name) in planes.iter().enumerate(){
            let xx=x+card*index as f64;
            let title=if self.mode==0{format!("{}    {}",name.to_uppercase(),txt(&self.case[name]["implementation"]))}else{name.to_owned()};
            d.label(&short(&title,34),xx,y+4.,13,MUTED);
            let Some(Image(bytes,pw,ph))=self.images.get(name) else{
                let rows=array(&self.report["checkpoint"][format!("cells_{name}")]);
                if rows.is_empty(){d.label("Нет кадра",xx,y+54.,14,MUTED);}
                for (i,l) in rows.iter().take((h/19.) as usize-2).enumerate(){
                    d.label(&short(&txt(l),((card-16.)/8.) as usize),xx,y+38.+19.*i as f64,13,INK);
                }
                continue
            };
            let k=((card-16.)/ *pw as f64).min((h-24.)/ *ph as f64);
            let k=if (1.0..1.35).contains(&k){1.}else{k};
            let (ww,hh)=(*pw as f64*k,*ph as f64*k);
            let (ox,oy)=(xx+(card-16.-ww)/2.,y+22.+(h-24.-hh)/2.);
            if let Some(p)=d.c.image_painter(){p.draw_image_rgba(bytes,*pw,*ph,ox,oy,ww,hh);}
            if self.mode!=0 || self.imported.is_some(){continue}
            let scale=k*self.report["dpr"].as_f64().unwrap_or(1.);
            let actions=self.actions();
            for node in array(&self.report[name]["nodes"]){
                if node["enabled"]!=true{continue}
                let Some(i)=self.nodes().iter().position(|n|n["selector"]==node["selector"]) else{continue};
                let id=if self.recording{
                    let Some(j)=actions.iter().position(|a|a["selector"]==node["selector"] && a["method"]=="click") else{continue};
                    if j>=300{continue}
                    400+j
                }else{if i>=300{continue}100+i};
                let r=&node["visible"];
                let (x,y,w,h)=(ox+scale*r[0].as_f64().unwrap_or(0.),oy+scale*r[1].as_f64().unwrap_or(0.),
                    scale*r[2].as_f64().unwrap_or(0.),scale*r[3].as_f64().unwrap_or(0.));
                if w<=0.||h<=0.||x<ox||y<oy||x+w>ox+ww+0.01||y+h>oy+hh+0.01{continue}
                let code=if index==1{id+900}else if self.recording{id}else{id+1500};
                let hot=d.hit(A::Work(W::Audit(code)),x,y,w,h);
                if hot || node["selector"]==self.selected{
                    d.path(if hot{"#16a888"}else{"#5686e3"},&[(x,y),(x+w,y),(x+w,y+h),(x,y+h),(x,y)],2.);
                }
            }
        }
    }
}
