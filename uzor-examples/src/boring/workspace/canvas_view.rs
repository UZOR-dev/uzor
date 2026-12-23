//! Same live widgets in every dock. Layout controls have their own hit targets.
use super::*;
use super::super::canvas::{Axis,Canvas,Dnd,Edge,Feed,Geometry,Header,Mode,Preview,Side,Tile,Visibility,rect_json};
use uzor::docking::{GridSpec,PanelRect};

fn global(d:&Draw<'_>,r:Rect)->Rect{
    Rect::new(d.x+r.x*d.scale,d.y+r.y*d.scale,r.width*d.scale,r.height*d.scale)
}
// Some offscreen renderers implement path clipping using rectangular scissors.
// Cover the four small corner wedges after a full-bleed widget has painted.
fn corners(d:&mut Draw<'_>,r:Rect,radius:f64,color:&str){
    if radius<0.5{return}
    for (x,y,dx,dy) in [(r.x,r.y,1.,1.),(r.right(),r.y,-1.,1.),
        (r.x,r.bottom(),1.,-1.),(r.right(),r.bottom(),-1.,-1.)]{
        let mut points=[(x,y);14];
        for i in 0..=12{
            let a=std::f64::consts::FRAC_PI_2*i as f64/12.;
            points[i+1]=(x+dx*radius*(1.-a.cos()),y+dy*radius*(1.-a.sin()));
        }
        d.path(color,&points,0.);
    }
}
fn contains(d:&Draw<'_>,r:Rect,p:Option<(f64,f64)>)->bool{
    p.is_some_and(|p|pointer::inside(global(d,r),p))
}
fn shown(s:&Workshop,t:&Tile)->bool{
    match t{
        Tile::Group{tabs,..}=>tabs.iter().any(|i|!s.hidden.contains(i)),
        Tile::Split{first,second,..}=>shown(s,first)||shown(s,second),
    }
}
fn crop_hits(d:&mut Draw<'_>,start:usize,r:Rect){
    let b=global(d,r);
    let mut i=start;
    while i<d.hits.len(){
        let a=&mut d.hits[i].1;
        let x=a.x.max(b.x);
        let y=a.y.max(b.y);
        *a=Rect::new(x,y,a.right().min(b.right())-x,a.bottom().min(b.bottom())-y);
        if a.width<=0.||a.height<=0.{d.hits.remove(i);}else{i+=1;}
    }
}

impl Boring {
    fn canvas_bar(&self,d:&mut Draw<'_>,b:Rect,index:usize,c:&Canvas,g:&mut Geometry)->f64{
        let s=&self.work;
        let bar=&c.bars[index];
        if bar.visibility==Visibility::Hidden||b.height<100.{return 0.}
        let bottom=index==1;
        let strip=|h:f64|Rect::new(b.x,if bottom{b.bottom()-h}else{b.y},b.width,h);
        let token=u32::MAX-index as u32;
        let hovered=s.canvas.layout.borrow().hover.contains(&token);
        let expanded=match bar.visibility{
            Visibility::Hover=>bar.interactive&&contains(d,strip(if hovered{40.}else{9.}),s.pointer),
            Visibility::Toggle=>!bar.collapsed,_=>true,
        };
        let owner=s.bar_owner(index);
        let height=if expanded{40.}else if bar.visibility==Visibility::Hover{9.}else{22.};
        let r=strip(height);
        let mut items=vec![];
        if expanded{g.hover.insert(token);}
        d.rect("#fcfdff",r.x,r.y,r.width,height,0.);
        d.rect("#d4dbe8",r.x,if bottom{r.y}else{r.bottom()-1.},r.width,1.,0.);
        let toggle=bar.visibility==Visibility::Toggle;
        if toggle{
            let z=Rect::new(r.right()-34.,r.y+2.,30.,height-4.);
            let hot=bar.interactive&&d.hit(A::Work(W::Band(index)),z.x,z.y,z.width,z.height);
            if hot&&bar.reactive{d.rect(SOFT,z.x,z.y,z.width,z.height,4.);}
            let y=if bottom==expanded{-3.}else{3.};
            d.path(DIM,&[(z.center_x()-5.,z.center_y()+y),(z.center_x(),z.center_y()-y),
                (z.center_x()+5.,z.center_y()+y)],1.5);
        }
        if !expanded{
            d.rect("#9aa9be",r.center_x()-23.,r.center_y()-1.5,46.,3.,1.5);
        }else{
            let mut x=r.x+9.;
            let end=r.right()-if toggle{36.}else{4.};
            if bar.feed!=Feed::Static&&r.width>420.{
                if let Some(p)=owner.and_then(|id|s.doc.get(id)){
                    mark(d,p.kind,x,r.y+8.);
                    d.label(&short(&p.name,135.,13.),x+32.,r.center_y(),13,INK);
                    x+=174.;
                    d.rect(LINE,x,r.y+9.,1.,22.,0.);
                    x+=10.;
                }
            }
            for k in 0..10{
                let Some((op,name))=s.bar_item(index,k)else{break};
                let active=op==W::Pen&&s.canvas.pen;
                let label=match op{
                    W::Pen=>if active{"Завершить"}else{"Перо"},W::Erase=>"Очистить",
                    W::Fit(_)=>if s.zoom.is_some(){"Вернуть"}else{"Развернуть"},
                    W::Sort(id)=>if s.live[&id].desc{"Время ↓"}else{"Время ↑"},
                    W::Number(_,true)=>"+",W::Number(_,false)=>"−",W::Write(_)=>"Писать",
                    W::Breakdown=>"Разбор",W::Layers=>"Слои",_=>&name,
                };
                let width=(label.chars().count() as f64*7.7+24.).clamp(35.,160.);
                if x+width>end{break}
                let a=W::ToolAction(index,k);
                let hot=bar.interactive&&d.hit(A::Work(a),x,r.y+5.,width,30.)&&bar.reactive;
                if active||hot{d.rect(if active{BLUE}else{"#e6e9fa"},x,r.y+5.,width,30.,6.);}
                d.mid(&short(label,width-11.,13.),x+width/2.,r.center_y(),13,if !bar.interactive{DIM}else if active{PAPER}else{INK});
                items.push(json!({"id":format!("bs/{}",a.path()),"action":format!("bs/{}",op.path()),"label":label}));
                x+=width+3.;
            }
        }
        g.bars.push(json!({"index":index,"expanded":expanded,"interactive":bar.interactive,"owner":owner,"items":items,"rect":rect_json(global(d,r))}));
        height
    }
    pub(super) fn canvas_view(&self,d:&mut Draw<'_>,mut b:Rect,c:&Canvas){
        let s=&self.work;
        let mut g=Geometry::default();
        d.rect(&c.background,b.x,b.y,b.width,b.height,0.);
        for i in 0..2{
            let n=self.canvas_bar(d,b,i,c,&mut g);
            if i==0{b.y+=n;}
            b.height-=n;
        }
        let pad=if c.frame.radius==0&&c.frame.border==0{0.}else{8.};
        b=b.inset(pad);
        s.viewport.set(global(d,b));
        if b.width<40.||b.height<32.{s.canvas.layout.replace(g);return}
        let start=d.hits.len();
        if let Some(id)=s.zoom{
            self.canvas_group(d,b,c,&[id],id,&mut g);
        }else if let Some(t)=&c.root{
            self.canvas_tile(d,b,c,t,1,&mut g);
        }else{
            for i in 0..=(b.width/18.) as usize{
                for j in 0..=(b.height/18.) as usize{d.dot("#c7cfdf",b.x+i as f64*18.,b.y+j as f64*18.,0.9);}
            }
            d.mid("Свободный холст",b.center_x(),b.center_y()-16.,19,INK);
            d.mid("Перетащи панель или задай дерево доков",b.center_x(),b.center_y()+13.,13,DIM);
        }
        if let Some(t)=s.canvas.target{
            let r=Rect::new((t.rect.x-d.x)/d.scale,(t.rect.y-d.y)/d.scale,t.rect.width/d.scale,t.rect.height/d.scale);
            let name=if c.drag==Dnd::EdgeTab{"В полосу"}else if t.id.is_none(){"Внешний край"}else if t.edge==Edge::Tab{"Во вкладку"}else{"Разделить"};
            d.rect("#4437f039",r.x,r.y,r.width,r.height,6.);
            let u=r.center_x().max(b.x+58.).min(b.right()-58.);
            d.rect(BLUE,u-58.,r.center_y()-14.,116.,28.,6.);
            d.mid(name,u,r.center_y(),13,PAPER);
        }
        d.c.save();
        d.c.clip_rect(b.x,b.y,b.width,b.height);
        let mut stroke=|points:&[[u16;2]],color:&str,width:u8|{
            let pts:Vec<_>=points.iter().map(|[x,y]|(b.x+b.width*(*x as f64/10000.),b.y+b.height*(*y as f64/10000.))).collect();
            d.path(color,&pts,width as f64);
        };
        for st in &c.ink{stroke(&st.points,&st.color,st.width);}
        if s.canvas.pen{
            stroke(&s.canvas.stroke,&c.pen_color,c.pen_width);
            d.hits.truncate(start);
            d.hit(A::Work(W::Ink),b.x,b.y,b.width,b.height);
        }
        d.c.restore();
        s.canvas.layout.replace(g);
    }

    fn canvas_tile(&self,d:&mut Draw<'_>,b:Rect,c:&Canvas,t:&Tile,path:u32,g:&mut Geometry){
        if b.width<2.||b.height<2.{return}
        let s=&self.work;
        match t{
            Tile::Group{tabs,active}=>self.canvas_group(d,b,c,tabs,*active,g),
            Tile::Split{axis,percent,first,second,seam,side,mode}=>{
                if !shown(s,first){self.canvas_tile(d,b,c,second,path*2+1,g);return}
                if !shown(s,second){self.canvas_tile(d,b,c,first,path*2,g);return}
                let x=*axis==Axis::X;
                let size=if x{b.width}else{b.height};
                let gap=(seam.gap as f64).min(size*0.25);
                let near=*side==Some(Side::First);
                let rail=side.is_some()&&*mode!=Mode::Locked;
                let pending=s.canvas.preview(path);
                let active=if seam.preview==Preview::Live{pending.unwrap_or(*percent)}else{*percent};
                let mut pct=active as f64/100.;
                let mut open=true;
                if rail&&matches!(mode,Mode::Collapsed|Mode::Hover|Mode::Peek){
                    let was=s.canvas.layout.borrow().hover.contains(&path);
                    let width=if was{(size-gap)*(if near{pct}else{1.-pct})+gap+10.}else{24.}.min(size);
                    let area=if x{Rect::new(if near{b.x}else{b.right()-width},b.y,width,b.height)}
                        else{Rect::new(b.x,if near{b.y}else{b.bottom()-width},b.width,width)};
                    open=matches!(mode,Mode::Hover|Mode::Peek)&&contains(d,area,s.pointer);
                    if open{g.hover.insert(path);}
                    else{
                        let f=(24./(size-gap)).min(0.45);
                        pct=if near{f}else{1.-f};
                    }
                }
                let weights=vec![pct,1.-pct];
                let grid=if x{GridSpec::with_ratios(vec![1.],weights)}else{GridSpec::with_ratios(weights,vec![1.])}.unwrap();
                let parts=grid.cell_rects(PanelRect::new(b.x as f32,b.y as f32,b.width as f32,b.height as f32),gap as f32);
                let at=|i:usize|{let r=parts[i];Rect::new(r.x as f64,r.y as f64,r.width as f64,r.height as f64)};
                let (a,z)=(at(0),at(1));
                if open&&*mode==Mode::Peek{
                    // Keep the underlying tracks fixed and shield their covered hit regions.
                    let offset=(24.+gap).min(size*0.7);
                    let full=if x{Rect::new(b.x+if near{offset}else{0.},b.y,b.width-offset,b.height)}
                        else{Rect::new(b.x,b.y+if near{offset}else{0.},b.width,b.height-offset)};
                    let start=d.hits.len();
                    let (back,front)=if near{(second,first)}else{(first,second)};
                    self.canvas_tile(d,full,c,back,path*2+u32::from(near),g);
                    crop_hits(d,start,if near{z}else{a});
                    let overlay=if near{a}else{z};
                    d.rect(&c.background,overlay.x,overlay.y,overlay.width,overlay.height,0.);
                    self.canvas_tile(d,overlay,c,front,path*2+u32::from(!near),g);
                }else{
                    if open||!near{self.canvas_tile(d,a,c,first,path*2,g);}
                    if open||near{self.canvas_tile(d,z,c,second,path*2+1,g);}
                }
                let middle=if x{a.right()+gap/2.}else{a.bottom()+gap/2.};
                let line=|n:f64|if x{Rect::new(middle-n/2.,b.y,n,b.height)}
                    else{Rect::new(b.x,middle-n/2.,b.width,n)};
                let parent=global(d,b);
                g.splits.insert(path,(parent,*axis,gap*d.scale));
                let mut hot=false;
                if open&&seam.draggable{
                    let r=line((seam.hit as f64).min(size*0.75));
                    let start=d.hits.len();
                    hot=d.hit(A::Work(W::Split(path,x)),r.x,r.y,r.width,r.height);
                    crop_hits(d,start,b);
                }
                let live=hot||pending.is_some();
                if live||seam.width>0{
                    let r=line(if live{(seam.width as f64).max(3.)}else{seam.width as f64});
                    d.rect(if live{BLUE}else{&seam.color},r.x,r.y,r.width,r.height,0.);
                }
                if seam.preview==Preview::Guide{
                    if let Some(n)=pending{
                        let pos=(size-gap)*n as f64/100.+gap*0.5;
                        if x{d.rect("#437deedc",b.x+pos-2.,b.y,4.,b.height,0.);}
                        else{d.rect("#437deedc",b.x,b.y+pos-2.,b.width,4.,0.);}
                    }
                }
                if seam.join&&seam.draggable&&open&&size>45.{
                    let aligned=|t:&Tile,id:u32|match t{
                        Tile::Split{axis:other,percent,seam,side:None,..}
                            if other!=axis&&seam.draggable&&g.splits.contains_key(&id)=>{
                                let f=if seam.preview==Preview::Live{s.canvas.preview(id).unwrap_or(*percent)}else{*percent};
                                let extent=if x{b.height}else{b.width};
                                let gap=(seam.gap as f64).min(extent*0.25);
                                Some((extent-gap)*f as f64/100.+gap/2.)
                            }
                        _=>None,
                    };
                    if let (Some(a1),Some(a2))=(aligned(first,path*2),aligned(second,path*2+1)){
                        if (a1-a2).abs()<1.{
                            let (u,v)=if x{(middle,b.y+a1)}else{(b.x+a1,middle)};
                            let hot=d.hit(A::Work(W::Cross(path)),u-10.,v-10.,20.,20.);
                            d.dot(if hot||pending.is_some(){BLUE}else{DIM},u,v,6.);
                            d.dot(PAPER,u,v,2.4);
                        }
                    }
                }
                if rail{
                    let parent=if near{a}else{z};
                    let clip=d.hits.len();
                    let r=if !open{parent}else if x{Rect::new(middle-9.,b.y+b.height*0.33-16.,18.,32.)}
                        else{Rect::new(b.x+b.width*0.33-16.,middle-9.,32.,18.)};
                    let hot=d.hit(A::Work(W::Rail(path)),r.x,r.y,r.width,r.height);
                    crop_hits(d,clip,b);
                    d.rect(if hot{BLUE}else{"#d9dfed"},r.x,r.y,r.width,r.height,5.);
                    let arrow=match (x,near==open){(true,true)=>"‹",(true,false)=>"›",(false,true)=>"⌃",_=>"⌄"};
                    d.mid(arrow,r.center_x(),r.center_y(),18,if hot{PAPER}else{INK});
                    if !open&&r.width.max(r.height)>190.{
                        let id=if near{first.first_active()}else{second.first_active()};
                        if let Some(panel)=s.doc.get(id){
                            d.c.save();
                            if x{
                                d.c.translate(r.center_x(),r.y+15.);
                                d.c.rotate(std::f64::consts::FRAC_PI_2);
                                d.label(&short(&panel.name,r.height/2.-32.,12.),0.,0.,12,if hot{PAPER}else{INK});
                            }else{
                                d.label(&short(&panel.name,r.width/2.-32.,12.),r.x+15.,r.center_y(),12,if hot{PAPER}else{INK});
                            }
                            d.c.restore();
                        }
                    }
                    g.rails.push(json!({"path":path,"expanded":open,"rect":rect_json(global(d,r))}));
                }
            }
        }
    }

    fn canvas_group(&self,d:&mut Draw<'_>,r:Rect,c:&Canvas,tabs:&[Id],active:Id,g:&mut Geometry){
        let s=&self.work;
        let tabs:Vec<_>=tabs.iter().filter(|id|!s.hidden.contains(id)).filter_map(|id|s.doc.get(*id)).collect();
        let Some(p)=tabs.iter().find(|p|p.id==active).or(tabs.first())else{return};
        let f=c.frames.get(&p.id).unwrap_or(&c.frame);
        let border=(f.border as f64).min(r.width.min(r.height)*0.2);
        let radius=(f.radius as f64).min(r.width.min(r.height)*0.5);
        g.groups.push((p.id,global(d,r)));
        d.rect(&f.color,r.x,r.y,r.width,r.height,radius);
        let outer=r;
        let outer_radius=radius;
        let r=r.inset(border);
        let radius=(radius-border).max(0.);
        d.rect(PAPER,r.x,r.y,r.width,r.height,radius);
        if r.width<34.||r.height<30.{return}
        d.c.save();
        d.c.begin_path();
        d.c.rounded_rect(r.x,r.y,r.width,r.height,radius);
        d.c.clip();
        let hover=contains(d,r,s.pointer)||matches!(self.pressed,Some(A::Work(W::Move(id))) if tabs.iter().any(|p|p.id==id));
        let header=tabs.len()>1||f.header==Header::Always;
        let show=header||f.header==Header::Hover&&hover;
        let mut body=r;
        if header{body.y+=31.;body.height-=31.;}
        let start=d.hits.len();
        if body.height>=40.&&body.width>=80.{
            if f.local&&body.height>=115.{
                self.panel_commands(d,p,Rect::new(body.x,body.y,body.width,37.),false);
                body.y+=37.;body.height-=37.;
            }
            d.c.save();d.c.clip_rect(body.x,body.y,body.width,body.height);
            let inside=d.hits.len();
            self.work_widget(d,p,body);
            crop_hits(d,inside,body);
            d.c.restore();
        }
        if show&&!header{
            // A hover affordance must leave the widget's top row usable.
            let width=(r.width*0.26).clamp(28.,62.);
            let mut u=r.center_x()-width*0.5;
            for candidate in [u,r.x+6.,r.right()-width-6.]{
                let grab=global(d,Rect::new(candidate,r.y,width,16.));
                if !d.hits[start..].iter().any(|(_,h)|h.x<grab.right()&&h.right()>grab.x&&h.y<grab.bottom()&&h.bottom()>grab.y){
                    u=candidate;break
                }
            }
            let op=if s.zoom.is_none()&&c.drag!=Dnd::Off{W::Move(p.id)}else{W::Focus(p.id)};
            let hot=d.hit(A::Work(op),u,r.y,width,16.);
            d.rect(if hot{BLUE}else{"#c9d1e4"},u,r.y+3.,width,10.,5.);
            for i in -1..=1{d.dot(if hot{PAPER}else{DIM},u+width/2.+i as f64*6.,r.y+8.,1.35);}
        }else if show{
            d.rect("#f8f9fd",r.x,r.y,r.width,31.,0.);
            let tools=f.hover_tools&&!f.local&&hover&&r.width>178.&&tabs.len()==1;
            let cell=(r.width-if tools{62.}else{0.})/tabs.len() as f64;
            for (i,q) in tabs.iter().enumerate(){
                let x=r.x+i as f64*cell;
                let op=if s.zoom.is_none()&&c.drag!=Dnd::Off{W::Move(q.id)}else{W::Focus(q.id)};
                let hot=d.hit(A::Work(op),x,r.y,cell,31.);
                if hot||q.id==s.focus{d.rect(if hot{"#e6e9fb"}else{"#edf0fb"},x,r.y,cell,31.,0.);}
                if q.id==p.id{
                    d.rect(if q.id==s.focus{BLUE}else{"#9ba6bc"},x,r.y+29.,cell,2.,0.);
                }
                if cell>60.{d.dot(HUES[q.kind],x+13.,r.y+15.,4.);}
                let pad=if cell>60.{24.}else{5.};
                d.label(&short(&q.name,cell-pad-5.,13.),x+pad,r.y+15.,13,INK);
            }
            if tools{
                btn(d,W::Fit(p.id),Rect::new(r.right()-59.,r.y+2.,27.,26.),if s.zoom.is_some(){"−"}else{"↗"},SOFT,INK);
                if s.visible().count()>1{btn(d,W::Hide(p.id),Rect::new(r.right()-29.,r.y+2.,27.,26.),"×",SOFT,INK);}
            }
        }else if !header{
            // Focusing a bare panel must not intercept its widget's controls.
            let surface=global(d,r);
            d.hits.insert(start,(A::Work(W::Activate(p.id)),surface));
        }
        crop_hits(d,start,r);
        d.c.restore();
        if border>0.{corners(d,r,radius,&f.color);}
        corners(d,outer,outer_radius,&c.background);
    }
}
