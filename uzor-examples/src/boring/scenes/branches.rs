use super::*;
use paint::*;

const COLORS:[&str;4]=["#5624eb","#0b9186","#dc6045","#3560d8"];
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
    pub(super) fn change(&mut self,op:Op)->Option<&'static str>{
        let i=self.map.selected;
        match op{
            Undo|Redo=>{
                self.edit=None;
                let (from,to)=if op==Undo{(&mut self.past,&mut self.future)}else{(&mut self.future,&mut self.past)};
                let Some(v)=from.pop()else{return Some("Нет действий")};
                to.push(std::mem::replace(&mut self.map,v));
            }
            Add=>{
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
            Color|More|Less=>{self.save();let b=&mut self.map.items[i];b.tint=(b.tint+if op==Less{3}else{1})%4;}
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
fn glyph(d:&mut Draw<'_>,r:Rect,op:Op,on:bool){
    let (x,y)=(r.center_x(),r.center_y());
    let c=if on{VIOLET}else{"#141635"};
    let hot=hit(d,op,r);
    if hot||on{flat(d,r.inset(2.),if hot{"#e6e2fc"}else{"#f0eefc"},5.);}
    let path=|d:&mut Draw<'_>,pts:&[(f64,f64)]|{
        d.path(c,&pts.iter().map(|(u,v)|(x+u,y+v)).collect::<Vec<_>>(),1.7);
    };
    match op{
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
    let row=((v.height-22.)/10.).clamp(24.,42.);
    let w=if mini{36.}else{48.};
    let x=v.x+5.;
    let top=(v.center_y()-row*5.7).max(v.y+5.);
    for (n,actions) in [[Tree,Add,Zoom(true),Zoom(false),Home,Expand,Pin].as_slice(),[Undo,Redo].as_slice()].into_iter().enumerate(){
        let band=Rect::new(x,top+n as f64*(row*7.+14.),w,row*actions.len() as f64+6.);
        shadow(d,band,5.);flat(d,band,WHITE,5.);
        for (i,&op) in actions.iter().enumerate(){
            let area=Rect::new(x+2.,band.y+3.+row*i as f64,w-4.,row);
            if op==Expand||op==Pin{link(d,op,area,if op==Expand{"↗"}else{"◫"},INK);}
            else{glyph(d,area,op,false);}
        }
    }
    let step=((v.width-w-25.)/6.).clamp(25.,52.);
    let tx=(b.center_x()-step*3.).clamp(x+w+5.,(v.right()-step*6.-5.).max(x+w+5.));
    let low=v.y+5.;
    let high=(v.bottom()-60.).max(low);
    let overlaps=|y:f64|nodes.iter().any(|n|n.width>0.&&n.x<tx+step*6.&&n.right()>tx&&n.y<y+59.&&n.bottom()>y-9.);
    let ty=[b.y-114.,b.bottom()+46.,low,high].into_iter().map(|y|y.clamp(low,high))
        .find(|&y|!overlaps(y)).unwrap_or(low);
    let tool=Rect::new(tx,ty,step*6.,step.min(50.));
    shadow(d,tool,6.);flat(d,tool,WHITE,6.);
    for (i,op) in [Color,Strong,Rename,Fold(12),Lock,Menu].into_iter().enumerate(){
        let b=Rect::new(tx+i as f64*step,ty,step,tool.height);
        if i>0{d.rect("#e2e4ea",b.x,ty,1.,b.height,0.);}
        match op{
            Color=>{if hit(d,op,b){flat(d,b,"#eee9fb",5.);}d.dot(COLORS[sel.tint],b.center_x(),b.center_y(),10.);}
            Menu=>menu(d,l,b,GREY),
            _=>glyph(d,b,op,match op{Lock=>sel.locked,Strong=>sel.strong,Fold(_)=>sel.folded,Rename=>s.ideas.edit.is_some(),_=>false}),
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
    let scale=((v.width-78.)/(253.+max as f64*243.)).clamp(0.47,1.)*s.zoom;
    let stride=if max==1&&!mini{(v.width*0.286).min(335.)}else{238.*scale};
    let dy=(v.height/(height+0.6)).clamp(52.,110.)*s.zoom;
    let origin=(v.center_x()+if mini{18.}else{-18.}-stride*max as f64/2.+s.pan.0,v.center_y()+s.pan.1);
    let mut nodes=[Rect::default();12];
    let selected=a.map.selected;
    clipped(d,v,|d|{
        let start=d.hits.len();
        for (i,&(level,at)) in loc.iter().take(a.map.items.len()).enumerate(){
            if !a.visible(i){continue}
            let x=origin.0+level as f64*stride;
            let y=origin.1+(at-height/2.)*dy;
            let w=if i==0{231.}else{166.}*scale;
            let h=if i==0{87.}else{50.}*scale.max(0.72);
            let b=Rect::new(x-w/2.,y-h/2.,w,h);
            nodes[i]=b;l.nodes[i]=abs(d,b);
        }
        for (i,node) in a.map.items.iter().enumerate().skip(1){
            if nodes[i].width==0.{continue}
            let parent=nodes[node.parent];
            wire(d,(parent.right(),parent.center_y()),(nodes[i].x,nodes[i].center_y()),COLORS[node.tint],2.4);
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
            let size=(19.*scale).clamp(12.,24.) as i32;
            let t=if i==selected{a.edit.as_deref().unwrap_or(&node.name)}else{&node.name};
            if s.skin==0{
                d.c.set_font(&format!("{size}px Inter"));
                let u=(b.center_x()-d.c.measure_text(t)/2.).max(b.x+5.);
                fitted(d,t,u,b.center_y(),b.right()-u-4.,size,if node.strong{color}else{INK});
                if i==selected&&a.edit.is_some(){d.rect(INK,b.x+6.,b.center_y()-10.,1.,20.,0.);}
            }else{
                let h=(b.height-8.).min(37.);
                face(d,s,Rect::new(b.x+4.,b.center_y()-h/2.,b.width-8.,h),t,color);
            }
            if node.folded{d.dot(color,b.right()-6.,b.y+6.,4.);}
            if i==selected{
                for y in [b.y-13.,b.bottom()+13.]{d.dot("#80aaff",b.center_x(),y,2.5);}
                let u=b.right()+21.;
                if u<v.right()-12.&&a.children(i).is_empty(){
                    let add=Rect::new(u-14.,b.center_y()-14.,28.,28.);
                    let c=if hit(d,Sprout,add){VIOLET}else{"#9299ae"};
                    d.dot(c,u,b.center_y(),12.);d.mid("+",u,b.center_y(),18,WHITE);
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
        d.rect(color,x+j as f64*w/4.,y+211.,w/4.-5.,if j==n.tint{9.}else{3.},1.);
    }
}
