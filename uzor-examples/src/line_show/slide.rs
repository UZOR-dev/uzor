use super::*;

#[derive(Clone, Copy)]
struct Paint {
    ink:&'static str, muted:&'static str, edge:&'static str, soft:&'static str,
    accent:&'static str, ground:&'static str,
}
fn colors(light:bool)->Paint {
    if light {
        Paint {ink:INK, muted:"#536769", edge:"#d3ceba", soft:"#efe5cf", accent:"#c94527", ground:PAPER}
    } else {
        Paint {ink:LIGHT, muted:"#acc6ca", edge:"#365361", soft:"#213f4d", accent:"#ff9366", ground:NAVY}
    }
}
fn amount(n:i32)->String {
    if n<1000 {n.to_string()} else {format!("{} {:03}",n/1000,n%1000)}
}
fn address((r,c):At)->String {format!("{}{r}",char::from(b'A'+c as u8-1))}

fn emblem(d:&mut Desk,x:f64,y:f64,p:Paint) {
    // A rail junction with a north star in the negative space.
    d.path(p.ink,&[(x,y+12.),(x+10.,y-12.),(x+16.,y-12.),(x+6.,y+12.)],0.);
    d.path(p.ink,&[(x+14.,y+12.),(x+21.,y-5.),(x+28.,y+12.),(x+22.,y+12.),(x+21.,y+8.),(x+19.,y+12.)],0.);
    let (a,b)=(x+26.,y-9.);
    d.path(p.accent,&[(a,b-7.),(a+1.9,b-2.),(a+7.,b),(a+1.9,b+1.8),
        (a,b+7.),(a-1.9,b+1.8),(a-7.,b),(a-1.9,b-2.)],0.);
}

fn capsule(d:&mut Desk,a:Action,x:f64,y:f64,w:f64,h:f64,label:&str,p:Paint,primary:bool,enabled:bool) {
    let hot=enabled && d.hit(a,x,y,w,h);
    let fill=if hot && enabled {p.accent} else if primary && enabled {p.ink} else {p.soft};
    let text=if !enabled {p.muted} else if hot {p.ground} else if primary {p.ground} else {p.ink};
    d.rect(fill,x,y,w,h,(h*0.5).min(20.));
    d.mid(label,x+w/2.,y+h/2.,if label=="+" || label=="−" {22} else {14},text);
}

impl Show {
    pub(super) fn controls(&self,d:&mut Desk,phone:bool) {
        let p=colors(self.page==1);
        let (w,m,y)=if phone {(400.,18.,29.)} else {(1200.,58.,40.)};
        emblem(d,m,y,p);
        d.label("Л И Н И Я",m+44.,y,14,p.ink);
        let start=if phone {15.} else {377.};
        let nav_y=if phone {78.} else {y};
        let gap=if phone {123.} else {146.};
        for (i,title) in ["Маршрут","Пассажиры","Выручка"].into_iter().enumerate() {
            let x=start+gap*i as f64;
            let over=d.hit(Action::Page(i),x,nav_y-19.,gap,39.);
            let active=i==self.page;
            d.mid(title,x+gap/2.,nav_y,if phone {14} else {16},
                if active || over {p.ink} else {p.muted});
            if active {d.rect(p.accent,x+(gap-33.)/2.,nav_y+17.,33.,2.6,1.3);}
        }
        let x=w-m-159.;
        let over=d.hit(Still,x,y-18.,159.,36.);
        d.rect(if over {p.edge} else {p.soft},x,y-18.,159.,36.,18.);
        d.dot(if self.still {p.muted} else {p.accent},x+18.,y,4.);
        d.label(if self.still {"Только показ"} else {"Интерактив"},x+31.,y,14,p.ink);
        let toggle=x+137.;
        d.rect(if self.still {p.muted} else {p.accent},toggle-13.,y-7.,26.,14.,7.);
        d.dot(LIGHT,toggle+if self.still {-6.} else {6.},y,5.);
        if self.page!=0 {d.rect(p.edge,m,if phone {102.} else {79.},w-2.*m,1.,0.);}
    }

    pub(super) fn data_slide(&self,d:&mut Desk,phone:bool) {
        let revenue=self.page==2;
        let p=colors(!revenue);
        let m=if phone {18.} else {58.};
        let w=if phone {400.} else {1200.};
        let link=self.pair().unwrap();
        let doc=self.deck.objects(self.page).unwrap();
        let (range,binding)=link.resolve(doc).unwrap();
        let selected=self.selected().unwrap();
        let column=selected.1;
        let val=self.n(self.row,column);
        let snap=self.views.chart(binding).unwrap().as_ref().unwrap();
        let bounds=|id| {
            let b=doc.bounds(id).unwrap();
            Area {x:b.x*1200.,y:b.y*780.,width:b.width*1200.,height:b.height*780.}
        };
        let grid=if phone {Area{x:107.,y:224.,width:275.,height:203.}} else {bounds(link.table)};
        let plot=if phone {Area{x:40.,y:517.,width:318.,height:96.}} else {bounds(link.chart)};
        let summary=if revenue {format!("{} ₽",amount(self.n(7,5)))} else {
            let peak=(1..=6).map(|r|self.n(r,3)).max().unwrap();
            format!("{} из 360",peak)
        };
        d.label(&self.deck.slides[self.page].title,m,if phone {140.} else {146.},if phone {-30} else {-62},p.ink);
        if !phone {
            d.label(if revenue {"Выручка на перегоне равна числу пассажиров, умноженному на тариф."}
                else {"Выберите ячейку, чтобы построить график по её столбцу."},m,201.,17,p.muted);
            d.end(if revenue {"За весь рейс"} else {"Пиковая загрузка"},w-m,123.,15,p.muted);
            d.end(&summary,w-m,170.,-48,p.ink);
        } else {
            d.end(if revenue {"За рейс"} else {"Пик"},w-m,122.,12,p.muted);
            d.end(&summary,w-m,147.,18,p.ink);
            d.label("Нажмите на ячейку или график",m,174.,14,p.muted);
        }
        let gridview=RangeView::fitted(range,grid).unwrap();
        let header_y=grid.y-if phone {18.} else {30.};
        d.label("Станция",m,header_y,if phone {12} else {14},p.muted);
        for (at,b) in gridview.cells() {
            let (r,c)=at;
            let center=b.y+b.height/2.;
            if r==1 {
                d.mid(FIELDS[c-1],b.x+b.width/2.,header_y,if phone {13} else {15},
                    if c==column {p.accent} else {p.muted});
            }
            if c==range.first.1 {
                if r==self.row || d.hot==Some(Station(r)) {
                    d.rect(p.soft,m-5.,b.y,grid.right()-m+5.,b.height,4.);
                }
                d.hit(Station(r),m-5.,b.y,grid.x-m+5.,b.height);
                d.label(STATIONS[r-1],m+3.,center,if phone {14} else {17},p.ink);
                d.rect(p.edge,m,b.y,grid.right()-m,0.8,0.);
            }
            let over=d.hit(Action::Cell(at),b.x,b.y,b.width,b.height);
            let active=at==selected;
            if active || over {
                d.rect(if active {p.ink} else {p.edge},b.x+2.,b.y+2.,b.width-4.,b.height-4.,5.);
            }
            d.mid(&amount(self.n(r,c)),b.x+b.width/2.,center,if phone {14} else {18},
                if active {p.ground} else if c==column {p.accent} else {p.ink});
        }
        d.rect(p.edge,m,grid.bottom(),grid.right()-m,0.8,0.);
        let cy=if phone {460.} else {259.};
        let left=if phone {m} else {plot.x-12.};
        let heading=format!("{}   ·   {} {}",FIELDS[column-1],amount(val),if column>=4 {"₽"} else {"чел."});
        d.label(&heading,left,cy,if phone {15} else {21},p.ink);
        if !self.still {
            for (i,k) in [Kind::Curve,Kind::Bars].into_iter().enumerate() {
                let xx=w-m-84.+i as f64*44.;
                let over=d.hit(Action::Style(k),xx,cy-19.,40.,38.);
                let active=binding.kind==k;
                d.rect(if active {p.ink} else if over {p.edge} else {p.soft},xx,cy-18.,40.,36.,9.);
                let color=if active {p.ground} else {p.ink};
                if i==0 {
                    d.path(color,&[(xx+10.,cy+6.),(xx+16.,cy-2.),(xx+22.,cy+2.),(xx+30.,cy-7.)],2.);
                } else {
                    for (j,h) in [8.,17.,12.].into_iter().enumerate() {
                        d.rect(color,xx+10.+j as f64*7.,cy+8.-h,4.,h,1.);
                    }
                }
            }
        }
        let view=ChartView::new(snap,binding.kind,plot,0,Some(self.row-1)).unwrap();
        for j in 0..=3 {
            d.rect(p.edge,plot.x,plot.y+plot.height*j as f64/3.,plot.width,0.8,0.);
        }
        if binding.kind==Kind::Curve {
            let points:Vec<_>=view.marks.iter().filter_map(|m|match m.shape{
                Shape::Point{x,y}=>Some((x,y)), _=>None,
            }).collect();
            let mut area=points.clone();
            area.push((points.last().unwrap().0,plot.bottom()));
            area.push((points[0].0,plot.bottom()));
            d.c.set_global_alpha(0.09);
            d.path(p.accent,&area,0.);
            d.c.set_global_alpha(1.);
            d.path(p.accent,&points,3.);
        }
        for mark in &view.marks {
            let r=mark.row;
            let active=r==self.row;
            let b=mark.band;
            let over=d.hit(Action::Mark(r),b.x,b.y-23.,b.width,b.height+53.);
            let (x,y)=match mark.shape {
                Shape::Point {x,y}=>{
                    if active {d.path(p.accent,&[(x,y),(x,plot.bottom())],1.7);}
                    d.dot(p.ground,x,y,if active {10.} else {7.});
                    d.dot(if active || over {p.accent} else {p.ink},x,y,if active || over {7.} else {4.});
                    (x,y)
                }
                Shape::Bar(a)=>{
                    d.rect(if active || over {p.accent} else if revenue {"#659498"} else {"#427675"},
                        a.x,a.y,a.width,a.height,3.);
                    (a.x+a.width/2.,a.y)
                }
            };
            let n=self.n(r,column);
            let label=amount(n);
            let font=if phone && n>=100_000 {10} else if phone {12} else {15};
            d.mid(&label,x,y-if phone {16.} else {21.},font,
                if active {p.accent} else {p.ink});
            d.mid(STATIONS[r-1],x,plot.bottom()+if phone {23.} else {31.},if phone {12} else {14},
                if active {p.accent} else {p.muted});
        }
        self.editor(d,phone,p,selected);
    }

    fn editor(&self,d:&mut Desk,phone:bool,p:Paint,at:At) {
        let (r,c)=at;
        let (w,m,y)=if phone {(400.,18.,664.)} else {(1200.,58.,643.)};
        d.rect(p.edge,m,y,w-2.*m,1.,0.);
        let label=format!("{}    /    {}    ·    {}",address(at),STATIONS[r-1],FIELDS[c-1]);
        d.label(&label,m,y+32.,if phone {15} else {18},p.ink);
        let desc=if let Some(msg)=self.warning {msg.into()} else if c==3 || c==5 {
            format!("ƒx    {}",self.sheet.input(at).unwrap_or_default())
        } else if c==2 && r==1 {"Здесь начинается рейс".into()}
        else if self.still {"Данные зафиксированы".into()}
        else {"Влияет на".into()};
        d.label(&desc,m,y+63.,if phone {13} else {15},if self.warning.is_some() {p.accent} else {p.muted});
        if self.still {return;}
        if self.warning.is_none() && !(c==2 && r==1) {
            let formula = c==3 || c==5;
            let mut cells:Vec<_> = if formula {
                self.sheet.precedents(at).collect()
            } else {
                self.sheet.dependents(at).collect()
            };
            let expr=self.sheet.input(at).unwrap_or_default();
            cells.sort_by_key(|&a|(expr.find(&address(a)),a));
            let x=m+if formula {if phone {164.} else {190.}} else {98.};
            for (i,key) in cells.into_iter().filter(|&a|self.target(a).is_some()).take(3).enumerate() {
                let u=x+i as f64*61.;
                let v=y+63.;
                let over=d.hit(Action::Follow(key),u,v-17.,56.,34.);
                d.rect(if over {p.accent} else {p.soft},u,v-15.,56.,30.,9.);
                let ink=if over {p.ground} else {p.ink};
                d.label(&address(key),u+9.,v,13,ink);
                d.path(ink,&[(u+36.,v+4.),(u+44.,v-4.)],1.3);
                d.path(ink,&[(u+36.,v-4.),(u+44.,v-4.),(u+44.,v+4.)],1.3);
            }
        }
        let ax=if phone {m} else {535.};
        let ay=if phone {y+91.} else {y+30.};
        if self.editable() {
            capsule(d,Change(-1),ax,ay,42.,42.,"−",p,false,true);
            capsule(d,Enter,ax+49.,ay,96.,42.,&self.n(r,c).to_string(),p,true,true);
            capsule(d,Change(1),ax+152.,ay,42.,42.,"+",p,false,true);
        } else {
            let input=if self.page==1 {1} else {4};
            let caption=if input==1 {"Изменить посадку"} else {"Изменить тариф"};
            capsule(d,Action::Cell((r,input)),ax,ay,196.,42.,caption,p,true,true);
        }
        let x=if phone {241.} else {925.};
        let bw=if phone {68.} else {104.};
        capsule(d,Undo,x,ay,bw,42.,if phone {"Назад"} else {"Отменить"},p,false,self.sheet.can_undo());
        capsule(d,Redo,x+bw+7.,ay,bw,42.,if phone {"Вперёд"} else {"Повторить"},p,false,self.sheet.can_redo());
    }

    pub(super) fn dial(&self,d:&mut Desk,phone:bool,calc:&Calculator) {
        let (w,h) = if phone {(400.,824.)} else {(1200.,780.)};
        let x=(w-360.)/2.;
        let y=(h-574.)/2.;
        let p=colors(true);
        d.c.set_global_alpha(0.65);
        d.rect("#081a24",0.,0.,w,h,0.);
        d.c.set_global_alpha(1.);
        d.rect(PAPER,x,y,360.,574.,22.);
        let at=self.selected().unwrap();
        let label=format!("{}   ·   {}",STATIONS[at.0-1],FIELDS[at.1-1]);
        d.label(&label,x+22.,y+31.,19,INK);
        let hint=self.warning.map(str::to_string).unwrap_or_else(||
            format!("Сейчас    {} {}",self.n(at.0,at.1),if at.1==4 {"₽"} else {"чел."}));
        d.label(&hint,x+22.,y+61.,14,if self.warning.is_some(){p.accent}else{p.muted});
        let (u,v)=(x+20.,y+85.);
        let hot=match d.hot {Some(Calculate(k))=>Some(k),_=>None};
        d.c.save();
        d.c.translate(u,v);
        keypad::paint(d.c,calc,hot,keypad::Palette{digits:"#e9e1cb",operators:"#d7cdb5",..Default::default()});
        d.c.restore();
        for (k,b) in keypad::targets(){d.hit(Calculate(k),u+b.x,v+b.y,b.width,b.height);}
        capsule(d,Cancel,x+20.,y+505.,120.,46.,"Отмена",p,false,true);
        capsule(d,Commit,x+149.,y+505.,191.,46.,"Применить",p,true,true);
    }
}
