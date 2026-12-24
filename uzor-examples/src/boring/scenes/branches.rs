use super::*;
use paint::*;

pub(super) const COLORS:[&str;6]=["#5624eb","#0b9186","#dc6045","#3560d8","#111338","#f6cb44"];
const BOARD:&str="#f2f2f4";
impl Branches{
    pub(super) fn children(&self,parent:usize)->Vec<usize>{
        self.map.items.iter().enumerate().skip(1).filter_map(|(i,b)|(b.parent==parent).then_some(i)).collect()
    }
    fn visible(&self,mut i:usize)->bool{
        while i!=0{
            i=self.map.items[i].parent;
            if self.map.items[i].folded{return false}
        }
        true
    }
    pub(super) fn snapshot(&self)->Value{
        let nodes=self.map.items.iter().enumerate().map(|(i,b)|json!({
            "parent":b.parent,"label":b.name,"color":b.tint,"strong":b.strong,"locked":b.locked,
            "folded":b.folded,"visible":self.visible(i)})).collect::<Vec<_>>();
        json!({"selected":self.map.selected,"nodes":nodes,"count":nodes.len(),"editing":self.edit,
            "vertical":self.map.vertical,"stroke":self.map.stroke,
            "undo":self.past.len(),"redo":self.future.len()})
    }
    fn save(&mut self){
        if self.past.len()==48{self.past.remove(0);}
        self.past.push(self.map.clone());self.future.clear();
    }
    pub(super) fn attach(&mut self,i:usize,parent:usize)->&'static str{
        if i==0||self.map.items[i].locked{return "Положение закреплено"}
        let mut at=parent;
        while at!=0{
            if at==i{return "Ветка не может содержать себя"}
            at=self.map.items[at].parent;
        }
        if self.map.items[i].parent==parent{return "Родитель не изменился"}
        self.save();
        self.map.items[i].parent=parent;
        self.map.items[parent].folded=false;
        "Ветка перенесена"
    }
    pub(super) fn commit(&mut self){
        if let Some(text)=self.edit.take().filter(|v|!v.trim().is_empty()){
            self.save();
            self.map.items[self.map.selected].name=text.trim().to_owned();
        }
    }
    pub(super) fn shortcut(&self,key:KeyCode)->Option<Op>{
        let i=self.map.selected;
        let parent=self.map.items[i].parent;
        let vertical=self.map.vertical;
        let key=if vertical{match key{
            KeyCode::ArrowDown=>KeyCode::ArrowRight,KeyCode::ArrowUp=>KeyCode::ArrowLeft,
            KeyCode::ArrowRight=>KeyCode::ArrowDown,KeyCode::ArrowLeft=>KeyCode::ArrowUp,
            _=>key
        }}else{key};
        Some(match key{
            KeyCode::Tab=>Add,KeyCode::Enter=>Peer,
            KeyCode::ArrowLeft=>Node(parent),
            KeyCode::ArrowRight if self.map.items[i].folded=>Fold(i),
            KeyCode::ArrowRight=>Node(*self.children(i).first()?),
            KeyCode::ArrowDown|KeyCode::ArrowUp=>{
                let peers=self.children(parent);
                let at=peers.iter().position(|&id|id==i)?;
                Node(*peers.get(if key==KeyCode::ArrowDown{at+1}else{at.checked_sub(1)?})?)
            }
            _=>return None,
        })
    }
    pub(super) fn change(&mut self,op:Op)->Option<&'static str>{
        let i=self.map.selected;
        match op{
            Undo|Redo=>{
                self.edit=None;
                let (from,to)=if op==Undo{(&mut self.past,&mut self.future)}else{(&mut self.future,&mut self.past)};
                let Some(v)=from.pop()else{return Some("Нет действий")};
                to.push(std::mem::replace(&mut self.map,v));
            }
            Axis=>{self.save();self.map.vertical^=true;}
            Stroke=>{self.save();self.map.stroke=(self.map.stroke+1)%3;}
            Add|Peer=>{
                let i=if op==Peer{self.map.items[i].parent}else{i};
                if self.map.items.len()==12{return Some("На карте уже 12 идей")}
                self.save();
                self.map.items[i].folded=false;
                self.map.selected=self.map.items.len();
                let t=["План","Сцены","Звук","Запись","Эскиз","Сборка","Свет","Музыка","Монтаж","Показ"];
                self.map.items.push(Branch::new(i,t[self.map.selected-2]));
            }
            Fold(j)=>{
                let j=if j==12{i}else{j};
                if self.children(j).is_empty(){return Some("У ветки нет дочерних идей")}
                self.save();
                self.map.items[j].folded^=true;
                if !self.visible(i){self.map.selected=j;}
            }
            Tone(n)=>{self.save();self.map.items[i].tint=n;}
            More|Less=>{self.save();let b=&mut self.map.items[i];b.tint=(b.tint+if op==Less{COLORS.len()-1}else{1})%COLORS.len();}
            Strong=>{self.save();self.map.items[i].strong^=true;}
            Lock=>{self.save();self.map.items[i].locked^=true;}
            Rename=>{if self.edit.is_none(){self.edit=Some(String::new());}else{self.commit();}}
            _=>{}
        }
        if op!=Rename{self.edit=None;}
        None
    }
    // A branch occupies the combined height of its visible leaves.
    fn arrange(&self,v:&mut [(usize,f64);12],i:usize,level:usize,top:f64)->f64{
        let mut span=0.;
        if !self.map.items[i].folded{
            for j in self.children(i){span+=self.arrange(v,j,level+1,top+span);}
        }
        span=span.max(1.);
        v[i]=(level,top+span/2.);
        span
    }
}
pub(super) fn caption(d:&mut Draw<'_>,r:Rect,t:&str,size:i32,strong:bool,caret:bool,fg:&str){
    let weight=if strong{"bold "}else{""};
    d.c.set_font(&format!("{weight}{size}px Inter"));
    let text=uzor::ui::css_box::ellipsize(d.c,t,(r.width-12.).max(1.));
    let width=d.c.measure_text(&text);
    d.c.set_text_align(uzor::render::TextAlign::Left);
    d.c.set_text_baseline(uzor::render::TextBaseline::Middle);
    d.c.set_fill_color(fg);d.c.fill_text(&text,r.center_x()-width/2.,r.center_y());
    if caret{d.rect(fg,r.center_x()+width/2.+1.,r.center_y()-size as f64*0.6,1.4,size as f64*1.2,0.);}
}
pub(super) fn connector(d:&mut Draw<'_>,a:(f64,f64),b:(f64,f64),vertical:bool,style:usize,c:&str,weight:f64){
    let (x,y)=((a.0+b.0)/2.,(a.1+b.1)/2.);
    let (p,q)=if vertical{((a.0,y),(b.0,y))}else{((x,a.1),(x,b.1))};
    match style{
        0=>{d.c.begin_path();d.c.move_to(a.0,a.1);
            d.c.bezier_curve_to(p.0,p.1,q.0,q.1,b.0,b.1);
            d.c.set_stroke_color(c);d.c.set_stroke_width(weight);d.c.stroke();}
        1=>d.path(c,&[a,p,q,b],weight),
        _=>d.path(c,&[a,b],weight),
    }
}
pub(super) fn glyph(d:&mut Draw<'_>,r:Rect,op:Op,on:bool){
    let (x,y)=(r.center_x(),r.center_y());
    let c=if on{VIOLET}else{"#141635"};
    let hot=hit(d,op,r);
    if hot||on{flat(d,r.inset(2.),if hot{"#e6e2fc"}else{"#f0eefc"},5.);}
    let path=|d:&mut Draw<'_>,pts:&[(f64,f64)]|{
        d.path(c,&pts.iter().map(|(u,v)|(x+u,y+v)).collect::<Vec<_>>(),1.7);
    };
    match op{
        Shape(0)=>path(d,&[(-8.,-7.),(8.,-7.),(8.,7.),(-8.,7.),(-8.,-7.)]),
        Shape(1)=>{d.dot(c,x,y,9.);d.dot(WHITE,x,y,7.);}
        Shape(_)=>path(d,&[(0.,-10.),(10.,0.),(0.,10.),(-10.,0.),(0.,-10.)]),
        Insert=>{
            path(d,&[(-10.,0.),(-7.,0.)]);path(d,&[(7.,0.),(10.,0.)]);
            path(d,&[(-5.,-5.),(5.,-5.),(5.,5.),(-5.,5.),(-5.,-5.)]);
        }
        Swap=>{
            path(d,&[(-8.,-3.),(8.,-3.),(4.,-7.)]);
            path(d,&[(8.,3.),(-8.,3.),(-4.,7.)]);
        }
        Peer=>{
            path(d,&[(-8.,-7.),(-8.,5.),(-3.,5.)]);path(d,&[(-8.,-5.),(7.,-5.)]);
            path(d,&[(0.,5.),(9.,5.)]);path(d,&[(4.5,0.5),(4.5,9.5)]);
        }
        Axis=>{
            path(d,&[(-9.,0.),(-2.,0.),(-5.,-3.)]);path(d,&[(-5.,3.),(-2.,0.)]);
            path(d,&[(1.,-9.),(1.,9.)]);for z in [-6.,0.,6.]{path(d,&[(4.,z),(if z==0.{11.}else{9.},z)]);}
        }
        Stroke=>{
            d.c.begin_path();d.c.move_to(x-10.,y+4.);
            d.c.bezier_curve_to(x-4.,y-14.,x+3.,y+14.,x+10.,y-4.);
            d.c.set_stroke_color(c);d.c.set_stroke_width(1.9);d.c.stroke();
        }
        Pin=>{
            path(d,&[(-9.,-7.),(9.,-7.),(9.,7.),(-9.,7.),(-9.,-7.)]);d.rect(c,x+3.,y-5.,4.,10.,0.);
        }
        Expand=>{path(d,&[(-8.,-2.),(-8.,8.),(4.,8.),(4.,5.)]);path(d,&[(-2.,2.),(8.,-8.),(8.,0.)]);path(d,&[(0.,-8.),(8.,-8.)]);}
        Tree|Fold(_)=>{
            path(d,&[(-6.,-8.),(-6.,5.),(6.,5.)]);path(d,&[(-6.,-4.),(6.,-4.)]);
            for dy in [-4.,5.]{d.rect(c,x+3.,y+dy-2.,5.,4.,1.);}
        }
        Rename=>{
            path(d,&[(-8.,7.),(-7.,2.),(4.,-9.),(8.,-5.),(-3.,6.),(-8.,7.)]);path(d,&[(1.,-6.),(5.,-2.)]);
        }
        Strong=>{d.mid("B",x,y,18,c);d.rect(c,x-6.,y+10.,12.,1.,0.);}
        Home=>{
            for a in [-1.,1.]{for b in [-1.,1.]{path(d,&[(a*3.,b*8.),(a*8.,b*8.),(a*8.,b*3.)]);}}
        }
        Lock=>{
            path(d,&[(-4.,0.),(-4.,-6.),(-2.,-8.),(2.,-8.),(4.,-6.),(4.,-2.)]);
            path(d,&[(-7.,0.),(7.,0.),(7.,9.),(-7.,9.),(-7.,0.)]);d.dot(c,x,y+4.,1.3);
        }
        Undo|Redo=>{
            let m=if op==Undo{1.}else{-1.};
            path(d,&[(-8.*m,-7.),(-8.*m,0.),(-1.*m,0.)]);
            path(d,&[(-8.*m,0.),(-3.*m,-4.),(2.*m,-4.),(6.*m,-1.),(8.*m,4.)]);
        }
        Zoom(_)|Add=>{
            if op!=Add{
                d.dot(c,x-2.,y-2.,7.);d.dot(WHITE,x-2.,y-2.,5.5);
                path(d,&[(3.,3.),(9.,9.)]);path(d,&[(-5.,-2.),(1.,-2.)]);
                if op==Zoom(true){path(d,&[(-2.,-5.),(-2.,1.)]);}
            }else{d.mid("+",x,y,23,c);}
        }
        _=>{}
    }
}
fn palette(d:&mut Draw<'_>,s:&State,v:Rect,l:&mut Layout,nodes:&[Rect;12]){
    let b=nodes[s.ideas.map.selected];
    let mini=v.width<572.;
    let sel=&s.ideas.map.items[s.ideas.map.selected];
    let row=((v.height-36.)/10.).clamp(18.,42.);
    let w=if mini{36.}else{48.};
    let x=v.x+5.;
    let top=(v.center_y()-row*5.95).max(v.y+5.);
    for (n,actions) in [[Tree,Add,Peer,Zoom(true),Zoom(false),Home,Expand,Pin].as_slice(),[Undo,Redo].as_slice()].into_iter().enumerate(){
        let band=Rect::new(x,top+n as f64*(row*8.+14.),w,row*actions.len() as f64+6.);
        shadow(d,band,5.);flat(d,band,WHITE,5.);
        for (i,&op) in actions.iter().enumerate(){
            let area=Rect::new(x+2.,band.y+3.+row*i as f64,w-4.,row);
            glyph(d,area,op,op==Tree&&s.tree||op==Pin&&s.pin);
        }
    }
    let step=((v.width-w-25.)/8.).clamp(19.,51.);
    let tx=(b.center_x()-step*4.).clamp(x+w+5.,(v.right()-step*8.-5.).max(x+w+5.));
    let low=v.y+5.;
    let high=(v.bottom()-60.).max(low);
    let overlaps=|y:f64|nodes.iter().any(|n|n.width>0.&&n.x<tx+step*8.&&n.right()>tx&&n.y<y+59.&&n.bottom()>y-9.);
    let ty=[b.y-115.,b.bottom()+46.,low,high].into_iter().map(|y|y.clamp(low,high))
        .find(|&y|!overlaps(y)).unwrap_or(low);
    let tool=Rect::new(tx,ty,step*8.,step.clamp(34.,51.));
    shadow(d,tool,6.);flat(d,tool,WHITE,6.);
    for (i,op) in [Color,Axis,Strong,Stroke,Rename,Fold(12),Lock,Menu].into_iter().enumerate(){
        let b=Rect::new(tx+i as f64*step,ty,step,tool.height);
        if [1,2,4,6,7].contains(&i){d.rect("#e2e4ea",b.x,ty,1.,b.height,0.);}
        match op{
            Color=>{l.popup=abs(d,b);if hit(d,op,b){flat(d,b,"#eee9fb",5.);}d.dot(COLORS[sel.tint],b.center_x(),b.center_y(),10.);}
            Menu=>menu(d,l,b,GREY),
            _=>glyph(d,b,op,match op{Axis=>s.ideas.map.vertical,Stroke=>s.ideas.map.stroke!=0,Lock=>sel.locked,Strong=>sel.strong,Fold(_)=>sel.folded,Rename=>s.ideas.edit.is_some(),_=>false}),
        }
    }
}
pub(super) fn board(d:&mut Draw<'_>,s:&State,r:Rect,l:&mut Layout){
    let a=&s.ideas;
    let mini=r.width<720.;
    let (x,y,w,h)=(r.x,r.y,r.width,r.height);
    flat(d,r,"#3247ce",0.);
    for q in [0.,0.44,0.82]{
        let u=x+w*q;
        d.path("#060626",&[(u+w*0.21,y),(u+w*0.244,y),(u-w*0.01,y+h),(u-w*0.095,y+h)],0.);
    }
    let left=if mini{4.}else{w*0.084};
    let margin=if mini{10.}else{h*0.055};
    let v=Rect::new(x+left,y+margin,w-left+10.,h-2.*margin);
    flat(d,v,if s.glass{"#ffffffd6"}else{BOARD},7.);
    let v=Rect::new(v.x,v.y,v.width-10.,v.height);
    l.canvas=abs(d,v);
    let mut loc=[(0usize,0.);12];
    let height=a.arrange(&mut loc,0,0,0.);
    let max=loc.iter().map(|p|p.0).max().unwrap_or(1).max(1);
    let vertical=a.map.vertical;
    let scale=if vertical{
        ((v.width-70.)/(245.*height)).min((v.height-90.)/(96.+max as f64*126.))
    }else{(v.width-78.)/(253.+max as f64*243.)}.clamp(0.42,1.)*s.zoom;
    let stride=if max==1&&!mini{(v.width*0.286).min(335.)}else{238.*scale};
    let dy=(v.height/(height+0.6)).clamp(52.,110.)*s.zoom;
    let base=(v.center_x()+if mini{18.}else{-20.}+s.pan.0,v.center_y()-3.+s.pan.1);
    let pitch=if vertical{(v.height/(max+1) as f64).min(168.)*s.zoom}else{stride};
    let spread=if vertical{((v.width-64.)/height).min(238.)*s.zoom}else{dy};
    let mut nodes=[Rect::default();12];
    let selected=a.map.selected;
    clipped(d,v,|d|{
        let start=d.hits.len();
        for (i,&(level,at)) in loc.iter().take(a.map.items.len()).enumerate(){
            if !a.visible(i){continue}
            let across=(level as f64-max as f64/2.)*pitch;
            let along=(at-height/2.)*spread;
            let (x,y)=if vertical{(base.0+along,base.1+across)}else{(base.0+across,base.1+along)};
            let w=if i==0{231.}else{166.}*scale;
            let h=if i==0{87.}else{50.}*scale.max(0.72);
            let b=Rect::new(x-w/2.,y-h/2.,w,h);
            nodes[i]=b;l.nodes[i]=abs(d,b);
        }
        for (i,node) in a.map.items.iter().enumerate().skip(1){
            if nodes[i].width==0.{continue}
            let parent=nodes[node.parent];
            let n=nodes[i];
            let (from,to)=if vertical{((parent.center_x(),parent.bottom()),(n.center_x(),n.y))}
                else{((parent.right(),parent.center_y()),(n.x,n.center_y()))};
            connector(d,from,to,vertical,a.map.stroke,COLORS[node.tint],2.4);
        }
        for (i,node) in a.map.items.iter().enumerate(){
            let b=nodes[i];if b.width==0.{continue}
            let color=COLORS[node.tint];
            let hot=hit(d,Node(i),b);
            if s.skin!=0{
                if i==selected||hot{flat(d,b,"#7294fc",7.);flat(d,b.inset(1.5),BOARD,6.);}
            }else if i==0||i==selected||hot{
                let rad=if i==0{b.height/2.}else{1.};
                flat(d,b,if i==0{color}else{"#4789ff"},rad);
                flat(d,b.inset(if i==0{2.6}else{1.3}),if hot{"#e6e6ff"}else{BOARD},rad);
            }else{d.rect(color,b.x,b.bottom()-2.,b.width,2.,0.);}
            let size=(20.*scale).clamp(12.,24.) as i32;
            let t=if i==selected{a.edit.as_deref().unwrap_or(&node.name)}else{&node.name};
            if s.skin==0{
                caption(d,b,t,size,node.strong,i==selected&&a.edit.is_some(),INK);
            }else{
                let h=(b.height-8.).min(37.);
                face(d,s,Rect::new(b.x+4.,b.center_y()-h/2.,b.width-8.,h),t,color);
            }
            if node.folded{d.dot(color,b.right()-6.,b.y+6.,4.);}
            if i==selected{
                for y in [b.y-13.,b.bottom()+13.]{d.dot("#80aaff",b.center_x(),y,2.5);}
                let (u,y)=if vertical{(b.center_x(),b.bottom()+24.)}else{(b.right()+24.,b.center_y())};
                if u<v.right()-12.&&y<v.bottom()-12.&&a.children(i).is_empty(){
                    let add=Rect::new(u-14.,y-14.,28.,28.);
                    let c=if hit(d,Sprout,add){VIOLET}else{"#9299ae"};
                    d.dot(c,u,y,12.);d.mid("+",u,y,18,WHITE);
                }
            }
        }
        palette(d,s,v,l,&nodes);
        backdrop(d,v,start);
    });
}
pub(super) fn outline(d:&mut Draw<'_>,s:&State,b:Rect){
    let a=&s.ideas;
    d.label("Структура",b.x+16.,b.y+23.,15,INK);
    let mut order=vec![(0,0)];
    let mut i=0;
    while i<order.len(){
        let (j,depth)=order[i];
        let n=&a.map.items[j];
        if !n.folded{for k in a.children(j).into_iter().rev(){order.insert(i+1,(k,depth+1));}}
        let y=b.y+45.+i as f64*35.;
        let u=b.x+12.+(depth.min(4)*12) as f64;
        if !a.children(j).is_empty(){link(d,Fold(j),Rect::new(u,y,23.,32.),if n.folded{"›"}else{"−"},GREY);}
        let row=Rect::new(u+24.,y,b.right()-u-28.,32.);
        if hit(d,Choose(j),row)||j==a.map.selected{flat(d,row,"#6b49ef1a",6.);}
        fitted(d,&n.name,row.x+5.,row.center_y(),row.width-10.,13,INK);
        i+=1;
    }
}
pub(super) fn inspector(d:&mut Draw<'_>,s:&State,r:Rect){
    let a=&s.ideas;
    let i=a.map.selected;
    let n=&a.map.items[i];
    let (x,y,w)=(r.x,r.y,r.width);
    d.dot(COLORS[n.tint],x+9.,y+15.,8.);
    fitted(d,&n.name,x+27.,y+15.,w-29.,17,INK);
    d.label(if i==0{"Начало карты"}else{"Родитель"},x,y+56.,12,GREY);
    if i!=0{fitted(d,&a.map.items[n.parent].name,x,y+80.,w,15,INK);}
    d.label(&format!("Дочерние ветви     {}",a.children(i).len()),x,y+116.,14,INK);
    d.rect("#bec9e3",x,y+142.,w,1.,0.);
    d.label("Цвет",x,y+177.,14,GREY);
    for (op,t,u) in [(Less,"‹",r.right()-83.),(More,"›",r.right()-40.)]{
        let b=Rect::new(u,y+158.,38.,38.);
        flat(d,b,"#eef1fb",8.);link(d,op,b,t,INK);
    }
    for (j,&color) in COLORS.iter().enumerate(){
        d.rect(color,x+j as f64*w/6.,y+211.,w/6.-5.,if j==n.tint{9.}else{3.},1.);
    }
}
