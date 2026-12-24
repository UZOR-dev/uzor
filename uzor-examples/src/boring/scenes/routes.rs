//! An edge owns its style and label. Insertion splits that edge in one history
//! entry and retains the old identity on the upstream half.
use super::*;
use paint::*;
use branches::{caption,connector,glyph,COLORS};

type Pt=(f64,f64);
const BOARD:&str="#f2f2f4";
const BLUE:&str="#397cfa";
const SHAPES:[&str;3]=["Блок","Круг","Условие"];

#[derive(Clone)]
struct Vertex{
    name:String, pos:Pt, shape:usize, tint:usize, strong:bool, locked:bool,
}
impl Vertex{
    fn new(name:&str,pos:Pt,shape:usize)->Self{
        Self{name:name.into(),pos,shape,tint:5,strong:false,locked:false}
    }
}
#[derive(Clone)]
struct Line{
    ends:[usize;2], name:String, tint:usize, style:usize, arrow:usize, locked:bool,
}
#[derive(Clone)]
struct Diagram{
    nodes:Vec<Vertex>, edges:Vec<Line>, focus:Option<Op>,
}
impl Default for Diagram{
    fn default()->Self{
        Self{nodes:vec![Vertex::new("План",(0.196,0.538),0),Vertex::new("Проверка",(0.782,0.538),0)],
            edges:vec![Line{ends:[0,1],name:String::new(),tint:4,style:2,arrow:1,locked:false}],focus:None}
    }
}
#[derive(Default)]
pub(super) struct Network{
    doc:Diagram, past:Vec<Diagram>, future:Vec<Diagram>, edit:Option<String>,
}
impl Network{
    pub(super) fn choose(&mut self,op:Op){
        self.doc.focus=matches!(op,Node(_)|Edge(_)).then_some(op);
    }
    pub(super) fn inserted(&self)->bool{self.doc.nodes.len()>2}
    pub(super) fn name(&self,i:usize)->&str{&self.doc.nodes[i].name}
    pub(super) fn degree(&self,i:usize)->usize{
        self.doc.edges.iter().filter(|e|e.ends.contains(&i)).count()
    }
    pub(super) fn title(&self)->&str{
        match self.doc.focus{
            Some(Node(i))=>self.name(i),
            Some(Edge(i)) if !self.doc.edges[i].name.is_empty()=>&self.doc.edges[i].name,
            Some(Edge(_))=>"Связь",_=>"Схема",
        }
    }
    pub(super) fn snapshot(&self)->Value{
        let nodes=self.doc.nodes.iter().map(|n|json!({"label":n.name,"shape":n.shape,"position":n.pos,
            "color":n.tint,"strong":n.strong,"locked":n.locked})).collect::<Vec<_>>();
        let edges=self.doc.edges.iter().map(|e|json!({"ends":e.ends,"label":e.name,"color":e.tint,
            "stroke":e.style,"arrow":e.arrow,"locked":e.locked})).collect::<Vec<_>>();
        json!({"selected":self.doc.focus.map(Op::path),"nodes":nodes,"edges":edges,"count":nodes.len(),
            "editing":self.edit,"undo":self.past.len(),"redo":self.future.len()})
    }
    fn save(&mut self){
        if self.past.len()==48{self.past.remove(0);}
        self.past.push(self.doc.clone());
        self.future.clear();
    }
    pub(super) fn commit(&mut self){
        let Some(text)=self.edit.take()else{return};
        let text=text.trim();
        if text.is_empty(){return}
        self.save();
        match self.doc.focus{
            Some(Node(i))=>self.doc.nodes[i].name=text.into(),
            Some(Edge(i))=>self.doc.edges[i].name=text.into(),
            _=>{}
        }
    }
    pub(super) fn key(&mut self,key:&KeyInput)->bool{
        if let Some(text)=&mut self.edit{
            match key.code{
                KeyCode::Escape=>self.edit=None,
                KeyCode::Enter=>self.commit(),
                KeyCode::Backspace=>{text.pop();}
                _=>text.extend(key.text.as_deref().unwrap_or("").chars().filter(|c|!c.is_control()).take(22-text.chars().count())),
            }
            return true
        }
        false
    }
    pub(super) fn reconnect(&mut self,from:bool,target:Option<usize>)->Option<&'static str>{
        let Some(Edge(i))=self.doc.focus else{return None};
        let e=&self.doc.edges[i];
        if e.locked{return Some("Связь закреплена")}
        let Some(id)=target else{return Some("Отпусти конец на блоке")};
        let k=if from{0}else{1};
        if e.ends[k]==id{return None}
        if e.ends[1-k]==id{return Some("Нужен другой блок")}
        let mut pair=e.ends;pair[k]=id;
        if self.doc.edges.iter().any(|e|e.ends==pair){return Some("Такая связь уже есть")}
        self.save();
        self.doc.edges[i].ends=pair;
        None
    }
    fn split(&mut self,i:usize,shape:usize)->Option<&'static str>{
        let mut next=self.doc.edges[i].clone();
        if next.locked{return Some("Связь закреплена")}
        let n=self.doc.nodes.len();
        if n>=12{return Some("На схеме уже 12 блоков")}
        let [a,b]=next.ends;
        let (p,q)=(self.doc.nodes[a].pos,self.doc.nodes[b].pos);
        let mid=((p.0+q.0)/2.,(p.1+q.1)/2.);
        let at=[(0.,0.),(0.,-0.34),(0.,0.34),(-0.25,0.),(0.25,0.)].into_iter()
            .map(|(x,y)|((mid.0+x).clamp(0.12,0.88),(mid.1+y).clamp(0.17,0.83)))
            .find(|&(x,y)|self.doc.nodes.iter().all(|n|(n.pos.0-x).abs()>0.22||(n.pos.1-y).abs()>0.32));
        let Some(at)=at else{return Some("Раздвинь блоки для вставки")};
        self.save();
        self.doc.nodes.push(Vertex::new(SHAPES[shape],at,shape));
        self.doc.edges[i].ends[1]=n;
        next.ends[0]=n;next.name.clear();
        self.doc.edges.push(next);
        self.doc.focus=Some(Node(n));
        self.edit=Some(String::new());
        None
    }
    fn position(&self,i:usize,dx:f64,dy:f64,r:Rect)->Pt{
        let n=&self.doc.nodes[i];
        if n.locked{return n.pos}
        let (u,v)=if r.width<r.height{(dy/r.height,dx/r.width)}else{(dx/r.width,dy/r.height)};
        ((n.pos.0+u).clamp(0.12,0.88),(n.pos.1+v).clamp(0.17,0.83))
    }
    pub(super) fn relocate(&mut self,i:usize,dx:f64,dy:f64,r:Rect){
        let at=self.position(i,dx,dy,r);
        if self.doc.nodes[i].pos!=at{
            self.save();
            self.doc.nodes[i].pos=at;
        }
    }
    pub(super) fn change(&mut self,op:Op)->Option<&'static str>{
        match op{
            Undo|Redo=>{
                self.edit=None;
                let (from,to)=if op==Undo{(&mut self.past,&mut self.future)}else{(&mut self.future,&mut self.past)};
                let Some(v)=from.pop()else{return Some("Нет действий")};
                to.push(std::mem::replace(&mut self.doc,v));
            }
            Rename if self.doc.focus.is_some()=>{
                if self.edit.is_some(){self.commit();}else{self.edit=Some(String::new());}
            }
            Shape(shape)=>if let Some(Edge(i))=self.doc.focus{return self.split(i,shape)},
            Tone(_)|More|Less|Strong|Lock|Swap|Head|Stroke=>{
                let Some(focus)=self.doc.focus else{return Some("Выбери блок или стрелку")};
                let tint=|v:usize|match op{Tone(t)=>t,More=>(v+1)%6,Less=>(v+5)%6,_=>v};
                self.save();
                match focus{
                    Node(i)=>{
                        let n=&mut self.doc.nodes[i];
                        n.tint=tint(n.tint);
                        if op==Strong{n.strong^=true;}
                        if op==Lock{n.locked^=true;}
                    }
                    Edge(i)=>{
                        let e=&mut self.doc.edges[i];
                        e.tint=tint(e.tint);
                        match op{
                            Lock=>e.locked^=true,Swap=>e.ends.swap(0,1),
                            Head=>e.arrow=(e.arrow+1)%3,Stroke=>e.style=(e.style+1)%3,_=>{}
                        }
                    }
                    _=>{}
                }
            }
            _=>{}
        }
        None
    }
}

// In portrait the long axis follows the phone. Keep world coordinates and
// source / destination ids stable when a sidebar changes the available width.
fn bounds(v:Rect,(u,t):Pt,shape:usize)->Rect{
    let tall=v.width<v.height;
    let (x,y)=if tall{(t,u)}else{(u,t)};
    let k=if tall{(v.height/1088.).min(v.width/500.)}else{(v.width/1088.).min(v.height/609.)};
    let (w,h)=match shape{1=>(185.,185.),2=>(238.,190.),_=>(229.,186.)};
    Rect::new(v.x+v.width*x-k*w*0.5,v.y+v.height*y-k*h*0.5,k*w,k*h)
}
fn port(r:Rect,vertical:bool,sign:f64)->Pt{
    if vertical{(r.center_x(),r.center_y()+sign*r.height/2.)}else{(r.center_x()+sign*r.width/2.,r.center_y())}
}
fn tip(d:&mut Draw<'_>,c:&str,p:Pt,q:Pt,style:usize,vert:bool,k:f64){
    let (x,y)=if style==2{(q.0-p.0,q.1-p.1)}else if vert{(0.,q.1-p.1)}else{(q.0-p.0,0.)};
    let size=(x*x+y*y).sqrt().max(0.01);
    let (x,y)=(x/size*k,y/size*k);
    d.path(c,&[q,(q.0-19.*x+9.*y,q.1-19.*y-9.*x),(q.0-19.*x-9.*y,q.1-19.*y+9.*x)],0.);
}
fn handle(d:&mut Draw<'_>,p:Pt,original:Pt,op:Op){
    // Keep the grab zone at its port. The moving tip must not occlude the target node.
    let active=hit(d,op,Rect::new(original.0-12.,original.1-12.,24.,24.));
    d.dot(if active{BLUE}else{"#70768f"},p.0,p.1,7.5);
    d.dot(WHITE,p.0,p.1,5.5);
}
fn tools(d:&mut Draw<'_>,s:&State,v:Rect,l:&mut Layout,anchor:Pt,avoid:&[Rect]){
    let m=&s.routes.doc;
    let (list,ink,locked,strong)=match m.focus{
        Some(Edge(i))=>{
            let e=&m.edges[i];
            (&[Swap,Head,Stroke,Color,Insert,Rename,Lock,Menu][..],e.tint,e.locked,false)
        }
        Some(Node(i))=>{
            let n=&m.nodes[i];
            (&[Rename,Strong,Color,Lock,Menu][..],n.tint,n.locked,n.strong)
        }
        _=>{
            let b=Rect::new(v.right()-49.,v.y+9.,40.,34.);
            menu(d,l,b,GREY);return
        }
    };
    let step=((v.width-24.)/list.len() as f64).clamp(18.,82.);
    let (w,h)=(step*list.len() as f64,step.clamp(34.,68.));
    let x=(anchor.0-w/2.).clamp(v.x+6.,(v.right()-w-6.).max(v.x+6.));
    let top=v.y+10.;
    let bottom=(v.bottom()-h-10.).max(top);
    let gap=if matches!(m.focus,Some(Edge(_))){106.}else{115.};
    let y=[anchor.1-h-gap,anchor.1+gap,top,(bottom-54.).max(top),bottom].into_iter().map(|y|y.clamp(top,bottom))
        .find(|&y|avoid.iter().all(|n|n.x>x+w||n.right()<x||n.y>y+h+4.||n.bottom()<y-4.))
        .unwrap_or_else(||if anchor.1>v.center_y(){top}else{bottom});
    let band=Rect::new(x,y,w,h);
    shadow(d,band,7.);flat(d,band,WHITE,7.);
    for (i,&op) in list.iter().enumerate(){
        let cell=Rect::new(x+step*i as f64,y,step,h);
        if i!=0&&op!=Head&&op!=Color{d.rect("#e1e3e9",cell.x,y,1.,h,0.);}
        if s.picker==Some(op){l.popup=abs(d,cell);}
        match op{
            Menu=>menu(d,l,cell,GREY),
            Head=>{
                let Some(Edge(i))=m.focus else{continue};
                let arrow=m.edges[i].arrow;
                if hit(d,Head,cell){flat(d,cell.inset(2.),"#eee9fb",5.);}
                let (x,y)=(cell.center_x(),cell.center_y());
                d.rect(INK,x-12.,y-0.8,24.,1.6,0.);
                for side in 0..arrow{
                    let sign=if side==0{1.}else{-1.};
                    d.path(INK,&[(x+14.*sign,y),(x+5.*sign,y-5.),(x+5.*sign,y+5.)],0.);
                }
            }
            Color=>{
                if hit(d,op,cell){flat(d,cell.inset(2.),"#eee9fb",5.);}
                d.dot(COLORS[ink],cell.center_x(),cell.center_y(),(step*0.25).min(14.));
            }
            _=>glyph(d,cell,op,match op{Lock=>locked,Strong=>strong,Rename=>s.routes.edit.is_some(),
                Stroke=>matches!(m.focus,Some(Edge(i)) if m.edges[i].style!=2),_=>false}),
        }
    }
}
pub(super) fn board(d:&mut Draw<'_>,s:&State,r:Rect,l:&mut Layout){
    let net=&s.routes;
    let m=&net.doc;
    flat(d,r,"#3047cf",0.);
    let wide=r.width>=750.;
    let (mx,my)=if wide{(r.width*0.075,r.height*0.078)}else{(6.,9.)};
    let v=Rect::new(r.x+mx,r.y+my,r.width-2.*mx,r.height-2.*my);
    flat(d,v,if s.glass{"#ffffffc0"}else{BOARD},8.);
    l.canvas=abs(d,v);
    let start=d.hits.len();
    let world=Rect::new(v.center_x()+s.pan.0-v.width*s.zoom/2.,v.center_y()+s.pan.1-v.height*s.zoom/2.,v.width*s.zoom,v.height*s.zoom);
    clipped(d,v,|d|{
    let mut anchor=(v.center_x(),v.center_y());
    let mut boxes=Vec::new();
    for (i,n) in m.nodes.iter().enumerate(){
        let pos=if let Some(g)=s.drag.filter(|g|g.op==Node(i)){
            net.position(i,(g.at.0-g.origin.0)/s.zoom,(g.at.1-g.origin.1)/s.zoom,l.canvas)
        }else{n.pos};
        let b=bounds(world,pos,n.shape);
        l.nodes[i]=abs(d,b);boxes.push(b);
    }
    let mut ends=None;
    let mut labels=Vec::new();
    for (i,e) in m.edges.iter().enumerate(){
        let chosen=m.focus==Some(Edge(i));
        let (a,b)=(boxes[e.ends[0]],boxes[e.ends[1]]);
        let (dx,dy)=(b.center_x()-a.center_x(),b.center_y()-a.center_y());
        let vert=dx.abs()<dy.abs();
        let dir=if (if vert{dy}else{dx})<0.{-1.}else{1.};
        let (mut p,mut q)=(port(a,vert,dir),port(b,vert,-dir));
        let original=(p,q);
        if chosen&&!e.locked{
            if let Some(Gesture{op:End(from),at,..})=s.drag{
                let free=((at.0-d.x)/d.scale,(at.1-d.y)/d.scale);
                if from{p=free;}else{q=free;}
            }
        }
        let mid=((p.0+q.0)/2.,(p.1+q.1)/2.);
        let width=if vert{24.}else{((p.0-q.0).abs()-26.).max(17.)};
        let height=if vert{((p.1-q.1).abs()-26.).max(17.)}else{24.};
        let straight=(if vert{p.0-q.0}else{p.1-q.1}).abs()<9.;
        let (w,h)=if straight{(width,height)}else{(32.,32.)};
        let area=Rect::new(mid.0-w/2.,mid.1-h/2.,w,h);
        let hot=hit(d,Edge(i),area);
        if chosen{labels.push(area);}
        let c=if hot&&!chosen{BLUE}else{COLORS[e.tint]};
        connector(d,p,q,vert,e.style,c,if wide{2.6}else{2.});
        let k=(a.width/229.).clamp(0.50,1.);
        if e.arrow!=0{tip(d,c,p,q,e.style,vert,k);}
        if e.arrow==2{tip(d,c,q,p,e.style,vert,k);}
        if chosen{
            anchor=if matches!(s.drag,Some(Gesture{op:End(_),..})){
                ((original.0.0+original.1.0)*0.5,(original.0.1+original.1.1)*0.5)
            }else{mid};
            if !e.locked{ends=Some((p,q,original));}
        }
        if chosen||hot||!straight{d.dot("#7fa8f9",mid.0,mid.1,5.);}
        let edit=chosen&&net.edit.is_some();
        if edit||!e.name.is_empty(){
            let name=if edit{net.edit.as_deref().unwrap()}else{&e.name};
            let max=if vert{100.}else{width.clamp(38.,162.)};
            let b=Rect::new(mid.0-max/2.,mid.1-28.,max,24.);
            flat(d,b,BOARD,4.);caption(d,b,name,14,false,edit,INK);
            labels.push(b);
        }
    }
    for (i,n) in m.nodes.iter().enumerate(){
        let b=boxes[i];
        let active=m.focus==Some(Node(i));
        let hot=hit(d,Node(i),b);
        let c=COLORS[n.tint];
        if n.shape==2{
            d.path(c,&[(b.center_x(),b.y),(b.right(),b.center_y()),(b.center_x(),b.bottom()),(b.x,b.center_y())],0.);
        }else{flat(d,b,c,if n.shape==1{b.height/2.}else{b.height*0.2});}
        if hot||active{
            d.path(BLUE,&[(b.x,b.y),(b.right(),b.y),(b.right(),b.bottom()),(b.x,b.bottom()),(b.x,b.y)],1.5);
            for x in [b.x,b.right()]{for y in [b.y,b.bottom()]{d.dot(BLUE,x,y,5.);d.dot(WHITE,x,y,3.8);}}
        }
        if active{anchor=(b.center_x(),b.center_y());}
        let edit=active&&net.edit.is_some();
        let name=if edit{net.edit.as_deref().unwrap()}else{&n.name};
        let text=b.inset(if n.shape==0{3.}else{b.width*0.09});
        if s.skin==0||edit{
            let size=(b.height*0.144).clamp(12.,27.) as i32;
            caption(d,text,name,size,n.strong,edit,if n.tint<5{WHITE}else{"#111335"});
        }else{face(d,s,Rect::new(text.x,text.center_y()-18.,text.width,36.),name,c);}
    }
    if let Some((a,b,(old_a,old_b)))=ends{handle(d,a,old_a,End(true));handle(d,b,old_b,End(false));}
    if s.zoom!=1.||s.pan!=(0.,0.){
        let home=Rect::new(v.right()-51.,v.bottom()-49.,42.,39.);
        flat(d,home,WHITE,6.);glyph(d,home,Home,false);
    }
    if !net.past.is_empty()||!net.future.is_empty(){
        let bar=Rect::new(v.x+9.,v.bottom()-49.,86.,39.);
        labels.push(bar);
        shadow(d,bar,5.);flat(d,bar,WHITE,5.);
        for (i,op) in [Undo,Redo].into_iter().enumerate(){
            glyph(d,Rect::new(bar.x+43.*i as f64,bar.y,43.,bar.height),op,false);
        }
    }
    boxes.extend(labels);
    tools(d,s,v,l,anchor,&boxes);
    });
    backdrop(d,v,start.min(d.hits.len()));
}
pub(super) fn outline(d:&mut Draw<'_>,s:&State,r:Rect){
    d.label("Связи",r.x+14.,r.y+21.,15,INK);
    for (i,e) in s.routes.doc.edges.iter().enumerate(){
        let b=Rect::new(r.x+9.,r.y+45.+i as f64*36.,r.width-18.,34.);
        if hit(d,Choose(i),b){flat(d,b,"#efeefa",4.);}
        let line=format!("{} → {}",s.routes.name(e.ends[0]),s.routes.name(e.ends[1]));
        fitted(d,&line,b.x+4.,b.center_y(),b.width-8.,13,INK);
    }
}
pub(super) fn inspector(d:&mut Draw<'_>,s:&State,r:Rect){
    let net=&s.routes;
    fitted(d,net.title(),r.x+3.,r.y+21.,r.width-6.,16,INK);
    let t=match net.doc.focus{
        Some(Edge(i))=>{
            let e=&net.doc.edges[i];
            format!("{} → {}",net.name(e.ends[0]),net.name(e.ends[1]))
        }
        Some(Node(i))=>format!("{}  ·  связей  {}",SHAPES[net.doc.nodes[i].shape],net.degree(i)),
        _=>format!("Блоков  {}     Связей  {}",net.doc.nodes.len(),net.doc.edges.len())
    };
    fitted(d,&t,r.x+3.,r.y+65.,r.width-6.,14,GREY);
    if net.doc.focus.is_some(){
        d.label("Цвет",r.x+3.,r.y+113.,14,INK);
        for (op,t,u) in [(Less,"‹",r.right()-83.),(More,"›",r.right()-40.)]{
            let b=Rect::new(u,r.y+94.,38.,38.);
            flat(d,b,"#eef1fb",8.);link(d,op,b,t,INK);
        }
    }
}
