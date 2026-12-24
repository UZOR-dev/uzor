//! Same live widgets in every dock. Layout controls have their own hit targets.
use super::*;
use super::super::canvas::{Axis,Canvas,ChipWidth,Dnd,Edge,Feed,Geometry,Header,Mode,Preview,Side,Tile,Visibility,rect_json};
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
// The recording pass used for DevControl can have zero-width text. In that case
// use the same shaper and sans face as URX so offscreen paint cannot move a hit.
fn advance(d:&Draw<'_>,text:&str,size:u8)->f64{
    let w=d.c.measure_text(text);
    if w>0.||text.is_empty(){return w}
    #[cfg(not(target_arch="wasm32"))]
    {
        uzor::shaper::measure_glyphs(text,&format!("{size}px Roboto")).last()
            .map_or(0.,|g|g.x_offset+g.advance)
    }
    #[cfg(target_arch="wasm32")]
    {let _=size;w}
}
fn fit_label(d:&mut Draw<'_>,text:&str,size:u8,max:f64)->String{
    if max<advance(d,"…",size){return String::new()}
    if d.c.measure_text("…")>0.{return uzor::ui::css_box::ellipsize(d.c,text,max)}
    if advance(d,text,size)<=max{return text.to_owned()}
    let mut end=text.len();
    while let Some((i,_))=text[..end].char_indices().next_back(){
        let shortened=format!("{}…",text[..i].trim_end());
        if advance(d,&shortened,size)<=max{return shortened}
        end=i;
    }
    String::new()
}
// Grant short titles their measured width before sharing the rest between long titles.
fn chip_widths(d:&mut Draw<'_>,tabs:&[&Panel],c:&Canvas,available:f64)->Vec<f64>{
    let t=&c.chips;
    if t.width==ChipWidth::Equal{return vec![available/tabs.len() as f64;tabs.len()]}
    let mut widths=vec![0.;tabs.len()];
    let mut wanted:Vec<_>=tabs.iter().enumerate().map(|(i,p)|{
        let w=advance(d,&p.name,t.font).ceil()+if t.marker{36.}else{22.};
        (i,w.max(52.))
    }).collect();
    wanted.sort_by(|a,b|a.1.total_cmp(&b.1));
    let mut remaining=available;
    for (n,(i,w)) in wanted.into_iter().enumerate(){
        widths[i]=w.min(remaining/(tabs.len()-n) as f64);
        remaining-=widths[i];
    }
    widths
}
fn shown(app:&Boring,t:&Tile)->bool{
    match t{
        Tile::Group{tabs,..}=>tabs.iter().any(|i|!app.work.hidden.contains(i)&&app.thread_visible(*i)),
        Tile::Split{first,second,..}=>shown(app,first)||shown(app,second),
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
    fn reserve_bar(&self,d:&Draw<'_>,b:Rect,index:usize,c:&Canvas,g:&mut Geometry)->Option<(Rect,bool)>{
        let s=&self.work;
        let bar=&c.bars[index];
        if bar.visibility==Visibility::Hidden||b.height<100.{return None}
        let bottom=index==1;
        let strip=|h:f64|Rect::new(b.x,if bottom{b.bottom()-h}else{b.y},b.width,h);
        let token=u32::MAX-index as u32;
        let hovered=s.canvas.layout.borrow().hover.contains(&token);
        let expanded=match bar.visibility{
            Visibility::Hover=>bar.interactive&&contains(d,strip(if hovered{bar.height as f64}else{9.}),s.pointer),
            Visibility::Toggle=>!bar.collapsed,_=>true,
        };
        let height=if expanded{bar.height as f64}else if bar.visibility==Visibility::Hover{9.}else{22.};
        if expanded{g.hover.insert(token);}
        Some((strip(height),expanded))
    }

    fn canvas_bar(&self,d:&mut Draw<'_>,r:Rect,expanded:bool,index:usize,c:&Canvas)->Value{
        let s=&self.work;
        let bar=&c.bars[index];
        let bottom=index==1;
        let owner=s.bar_owner(index);
        let height=r.height;
        let mut items=vec![];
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
                    mark(d,p.kind,x,r.center_y()-11.5);
                    d.c.set_font("13px Inter");
                    let name=fit_label(d,&p.name,13,135.);
                    d.label(&name,x+32.,r.center_y(),13,INK);
                    x+=174.;
                    d.rect(LINE,x,r.center_y()-11.,1.,22.,0.);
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
                d.c.set_font("13px Inter");
                let width=(advance(d,label,13).ceil()+24.).clamp(35.,160.);
                if x+width>end{break}
                let a=W::ToolAction(index,k);
                let h=(height-4.).min(30.);
                let y=r.center_y()-h/2.;
                let hot=bar.interactive&&d.hit(A::Work(a),x,y,width,h)&&bar.reactive;
                if active||hot{d.rect(if active{BLUE}else{"#e6e9fa"},x,y,width,h,6.);}
                let shown=fit_label(d,label,13,width-11.);
                d.mid(&shown,x+width/2.,r.center_y(),13,if !bar.interactive{DIM}else if active{PAPER}else{INK});
                items.push(json!({"id":format!("bs/{}",a.path()),"action":format!("bs/{}",op.path()),"label":label}));
                x+=width+3.;
            }
        }
        json!({"index":index,"expanded":expanded,"interactive":bar.interactive,"owner":owner,"items":items,"rect":rect_json(global(d,r))})
    }
    pub(super) fn canvas_view(&self,d:&mut Draw<'_>,mut b:Rect,c:&Canvas){
        let s=&self.work;
        let mut g=Geometry::default();
        d.rect(&c.background,b.x,b.y,b.width,b.height,0.);
        let mut bars=Vec::new();
        for i in 0..2{
            if let Some((r,expanded))=self.reserve_bar(d,b,i,c,&mut g){
                if i==0{b.y+=r.height;}
                b.height-=r.height;
                bars.push((i,r,expanded));
            }
        }
        let pad=if c.frame.radius==0&&c.frame.border==0{0.}else{8.};
        b=b.inset(pad);
        if c.thread.as_ref().is_some_and(|t|t.mobile)&&b.width>414.{
            d.rect("#353641",b.x,b.y,b.width,b.height,0.);
            b.x=b.center_x()-207.;b.width=414.;
        }
        let first=d.hits.len();
        s.viewport.set(global(d,b));
        if b.width>=40.&&b.height>=32.{
            if let Some(t)=c.thread.as_ref().filter(|t|t.mobile||t.attachment.is_some()||t.feed.is_some()||b.width<700.){
                self.thread_mobile(d,b,&mut g,t);
            }else{self.canvas_body(d,b,c,&mut g);}
        }
        // Resolve focus commands against this paint, including nested hover and peek rails.
        if c.thread.is_some(){self.thread_overlay(d,b,&mut g,first);}
        s.canvas.layout.replace(g);
        let painted=bars.into_iter().map(|(i,r,expanded)|self.canvas_bar(d,r,expanded,i,c)).collect();
        s.canvas.layout.borrow_mut().bars=painted;
    }

    fn canvas_body(&self,d:&mut Draw<'_>,b:Rect,c:&Canvas,g:&mut Geometry){
        let s=&self.work;
        let start=d.hits.len();
        if let Some(id)=s.zoom{
            self.canvas_group(d,b,c,&[id],id,g);
        }else if let Some(t)=&c.root{
            self.canvas_tile(d,b,c,t,1,g);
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
    }

    fn canvas_tile(&self,d:&mut Draw<'_>,b:Rect,c:&Canvas,t:&Tile,path:u32,g:&mut Geometry){
        if b.width<2.||b.height<2.{return}
        let s=&self.work;
        match t{
            Tile::Group{tabs,active}=>self.canvas_group(d,b,c,tabs,*active,g),
            Tile::Split{axis,percent,first,second,seam,side,mode}=>{
                if !shown(self,first){self.canvas_tile(d,b,c,second,path*2+1,g);return}
                if !shown(self,second){self.canvas_tile(d,b,c,first,path*2,g);return}
                let x=*axis==Axis::X;
                let size=if x{b.width}else{b.height};
                let gap=(seam.gap as f64).min(size*0.25);
                let near=*side==Some(Side::First);
                let rail=side.is_some()&&*mode!=Mode::Locked;
                let edge_drag=rail&&seam.draggable&&seam.fold_on_drag;
                let pending=s.canvas.preview(path);
                let active=if seam.preview==Preview::Live{pending.unwrap_or(*percent)}else{*percent};
                let mut pct=active as f64/100.;
                let mut open=true;
                if rail&&matches!(mode,Mode::Collapsed|Mode::Hover|Mode::Peek)&&!(edge_drag&&pending.is_some()){
                    let was=s.canvas.layout.borrow().hover.contains(&path);
                    let width=if was{(size-gap)*(if near{pct}else{1.-pct})+gap+10.}else{24.}.min(size);
                    let area=if x{Rect::new(if near{b.x}else{b.right()-width},b.y,width,b.height)}
                        else{Rect::new(b.x,if near{b.y}else{b.bottom()-width},b.width,width)};
                    open=matches!(mode,Mode::Hover|Mode::Peek)&&contains(d,area,s.pointer);
                    if open{g.hover.insert(path);}
                    else{
                        let f=((if edge_drag{2.}else{24.})/(size-gap)).min(0.45);
                        pct=if near{f}else{1.-f};
                    }
                }
                let weights=vec![pct,1.-pct];
                let grid=if x{GridSpec::with_ratios(vec![1.],weights)}else{GridSpec::with_ratios(weights,vec![1.])}.unwrap();
                let parts=grid.cell_rects(PanelRect::new(b.x as f32,b.y as f32,b.width as f32,b.height as f32),gap as f32);
                let at=|i:usize|{let r=parts[i];Rect::new(r.x as f64,r.y as f64,r.width as f64,r.height as f64)};
                let (mut a,mut z)=(at(0),at(1));
                // Quantize both sides of the same cut. Rounding just the painted
                // separator leaves a fractional background stripe on its neighbour.
                if x{
                    let cut=a.right().round().clamp(b.x,b.right()-gap);
                    a.width=cut-b.x;z.x=cut+gap;z.width=b.right()-z.x;
                }else{
                    let cut=a.bottom().round().clamp(b.y,b.bottom()-gap);
                    a.height=cut-b.y;z.y=cut+gap;z.height=b.bottom()-z.y;
                }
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
                if (open||edge_drag)&&seam.draggable{
                    let span=(seam.hit as f64).min(size*0.75);
                    let mut r=line(span);
                    // A folded grip starts at the edge. Reserve the framework's
                    // window resize bezel in addition to the requested hit width.
                    if edge_drag&&!open{
                        let bezel=if self.mount.is_none(){uzor_framework::LayoutPolicy::default().bezel_px}else{0.};
                        let wide=(span+bezel/d.scale).min(size);
                        if x{r.width=wide;r.x=if near{b.x}else{b.right()-wide};}
                        else{r.height=wide;r.y=if near{b.y}else{b.bottom()-wide};}
                    }
                    let start=d.hits.len();
                    hot=d.hit(A::Work(W::Split(path,x)),r.x,r.y,r.width,r.height);
                    crop_hits(d,start,b);
                }
                let live=hot||pending.is_some();
                if live||seam.width>0{
                    let mut r=line(if live{(seam.width as f64).max(3.)}else{seam.width as f64});
                    if x{r.x=r.x.round();}else{r.y=r.y.round();}
                    d.rect(if live{BLUE}else{&seam.color},r.x,r.y,r.width,r.height,0.);
                }
                if self.meter.active(){
                    let painted=if live{(seam.width as f64).max(3.)}else{seam.width as f64};
                    let mut r=line(painted);
                    if x{r.x=r.x.round();}else{r.y=r.y.round();}
                    self.meter.seam(json!({"id":format!("bs/work/canvas/split/{path}"),"path":path,"axis":axis,
                        "gap":gap*d.scale,"width":seam.width,"paint_px":painted*d.scale,"line":rect_json(global(d,r)),
                        "color":if live{BLUE}else{&seam.color},"draggable":seam.draggable,"open":open,
                        "side":side,"mode":mode,"parent":rect_json(parent),"fold_on_drag":seam.fold_on_drag}));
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
                if edge_drag{
                    let r=line((seam.hit as f64).min(size*0.75));
                    g.rails.push(json!({"path":path,"expanded":open,"fold":"drag","rect":rect_json(global(d,r))}));
                }else if rail{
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
        let tabs:Vec<_>=tabs.iter().filter(|id|!s.hidden.contains(id)&&self.thread_visible(**id)).filter_map(|id|s.doc.get(*id)).collect();
        let Some(p)=tabs.iter().find(|p|p.id==active).or(tabs.first())else{return};
        if tabs.len()==1&&self.origin_surface(d,p.id,r){
            g.groups.push((p.id,global(d,r)));
            return
        }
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
        let height=(c.chips.height as f64).min(r.height);
        if header{body.y+=height;body.height-=height;}
        let start=d.hits.len();
        if body.height>=40.&&body.width>=80.{
            let styled=s.doc.face(panels::Target::Panel(p.id)).is_some();
            if !styled&&f.local&&body.height>=115.{
                self.panel_commands(d,p,Rect::new(body.x,body.y,body.width,37.),false);
                body.y+=37.;body.height-=37.;
            }
            d.c.save();d.c.clip_rect(body.x,body.y,body.width,body.height);
            let inside=d.hits.len();
            if !self.origin_surface(d,p.id,body){self.work_widget(d,p,body);}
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
            let t=&c.chips;
            d.rect("#f8f9fd",r.x,r.y,r.width,height,0.);
            // A hover must never move a tab under a resting pointer.
            let tools=f.hover_tools&&!f.local&&r.width>178.;
            let available=r.width-if tools{62.}else{0.};
            let count=tabs.len() as f64;
            let gap=(t.gap as f64).min(available/(count*3.));
            let space=available-gap*(count-1.);
            d.c.set_font(&format!("{}px Inter",t.font));
            let widths=chip_widths(d,&tabs,c,space);
            let mut x=r.x;
            for (q,cell) in tabs.iter().zip(widths){
                let op=if s.zoom.is_none()&&c.drag!=Dnd::Off{W::Move(q.id)}else{W::Focus(q.id)};
                let hot=d.hit(A::Work(op),x,r.y,cell,height);
                let active=q.id==p.id;
                let focused=q.id==s.focus;
                let inset=if t.radius>0{2_f64.min(cell*0.1)}else{0.};
                let paint=Rect::new(x,r.y,cell,height).inset(inset);
                let rad=(t.radius as f64).min(paint.width.min(paint.height)*0.5);
                if hot||focused||active&&rad>0.{
                    d.rect(if hot{"#e6e9fb"}else{&t.selected},paint.x,paint.y,paint.width,paint.height,rad);
                }
                if active{
                    let trim=if rad>0.{(rad+2.).min(cell*0.32)}else{0.};
                    d.rect(if focused{&t.accent}else{"#9ba6bc"},x+trim,paint.bottom()-2.,cell-2.*trim,2.,rad.min(1.));
                }
                let marker=t.marker&&cell>60.;
                if marker{d.dot(HUES[q.kind],x+13.,paint.center_y(),4.);}
                let pad=if marker{24.}else if cell>42.{11.}else{4.};
                let max=cell-pad-if rad>0.{10.}else{6.};
                let title=fit_label(d,&q.name,t.font,max);
                if !title.is_empty(){
                    d.c.save();
                    d.c.clip_rect(x+pad,r.y,max,height);
                    d.label(&title,x+pad,paint.center_y(),t.font as i32,&t.text);
                    d.c.restore();
                }
                g.chips.push(json!({"panel":q.id,"active":active,"focused":focused,"title":q.name,"display":title,
                    "rect":rect_json(global(d,Rect::new(x,r.y,cell,height))),"paint":rect_json(global(d,paint))}));
                x+=cell+gap;
            }
            if tools&&hover{
                let h=26_f64.min(height-2.);
                let y=r.y+(height-h)/2.;
                btn(d,W::Fit(p.id),Rect::new(r.right()-59.,y,27.,h),if s.zoom.is_some(){"−"}else{"↗"},SOFT,INK);
                if s.visible().count()>1{btn(d,W::Hide(p.id),Rect::new(r.right()-29.,y,27.,h),"×",SOFT,INK);}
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
