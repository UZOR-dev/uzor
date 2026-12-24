//! Narrow application layouts keep the same panel instances and command recipients.
use super::*;

impl Boring{
    pub(super) fn phone_panels(&self,d:&mut Draw<'_>,r:Rect){
        let s=&self.work;
        let views:Vec<_>=s.visible().filter(|p|!self.external_panel(p.id)).collect();
        let Some(&main)=views.first()else{return};
        let current=views.iter().find(|p|p.id==s.focus).copied().unwrap_or(main);
        let mode=s.doc.layout;
        let show=|d:&mut Draw<'_>,p:&Panel,area:Rect|{
            if area.height>58.{self.panel_body(d,p,area);}
        };
        let choose=|p:&Panel|if s.doc.dock&&p.pinned{W::Dock(p.id)}else{W::Focus(p.id)};
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let android=self.mount.as_ref().is_some_and(|m|m.android);
        let ink=if android{"#086e60"}else{"#285ace"};
        let pale=if android{"#daf2e9"}else{"#e6efff"};
        let nav=|d:&mut Draw<'_>,panels:&[&Panel],rect:Rect,icons:bool|{
            let step=rect.width/panels.len() as f64;
            d.rect(PAPER,rect.x,rect.y,rect.width,rect.height,0.);
            for (j,p) in panels.iter().enumerate(){
                let u=rect.x+step*j as f64;
                let active=p.id==s.focus;
                let hot=d.hit(A::Work(choose(p)),u,rect.y,step-1.,rect.height);
                if hot||active{
                    d.rect(pale,u+2.,rect.y+3.,step-5.,rect.height-6.,if android{21.}else{9.});
                }
                let mid=u+step/2.;
                let label=if step<47.{format!("{}",j+1)}else{short(&p.name,step-5.,12.)};
                if icons{mark(d,p.kind,mid-11.,rect.y+6.);}
                d.mid(&label,mid,if icons{rect.bottom()-13.}else{rect.center_y()},12,if active{ink}else{DIM});
            }
        };
        if views.len()==1||s.zoom.is_some(){show(d,current,r);return;}
        if h<208.||mode==3{
            nav(d,&views,Rect::new(x,y,w,42.),false);
            show(d,current,Rect::new(x,y+43.,w,h-43.));return;
        }
        let rest=&views[1..];
        if mode==2{
            let pct=s.preview.filter(|(z,_)|*z==3).map_or(s.doc.sizes[2],|(_,v)|v);
            let lower=(h*pct as f64/100.).max(191.).min(h*0.55);
            let v=r.bottom()-lower;
            let secondary=if current.id==main.id{rest[0]}else{current};
            show(d,main,Rect::new(x,y,w,h-lower-13.));
            self.divider(d,3,Rect::new(x,v-13.,w,13.));
            nav(d,rest,Rect::new(x,v,w,38.),false);
            show(d,secondary,Rect::new(x,v+39.,w,lower-39.));return;
        }
        if mode==5{
            let header=43.0_f64.min(((h-117.)/views.len() as f64).max(17.));
            let inner=h-header*views.len() as f64;
            let mut v=y;
            for p in &views{
                let active=p.id==current.id;
                let hot=d.hit(A::Work(choose(p)),x,v,w,header-1.);
                d.rect(if active||hot{pale}else{PAPER},x,v,w,header-1.,5.);
                if header>=28.{mark(d,p.kind,x+10.,v+header/2.-12.);}
                if header>=16.{
                    d.label(&short(&p.name,w-82.,14.),x+45.,v+header/2.,14,if active{ink}else{INK});
                    d.end(if active{"−"}else{"+"},r.right()-16.,v+header/2.,18,ink);
                }
                v+=header;
                if active{show(d,p,Rect::new(x,v,w,inner));v+=inner;}
            }
            return;
        }
        if mode==7{
            d.rect(NIGHT,x,y,49.,h,13.);
            let step=((h-14.)/views.len() as f64).min(65.);
            for (j,p) in views.iter().enumerate(){
                let v=y+7.+step*j as f64;
                let hot=d.hit(A::Work(choose(p)),x,v,49.,step-1.);
                if hot||p.id==s.focus{d.rect(PAPER,x+4.,v,41.,step-1.,14.);}
                mark(d,p.kind,x+13.,v+step/2.-11.);
            }
            show(d,current,Rect::new(x+54.,y,w-54.,h));return;
        }
        // A separate clip and target set prevent click-through while the surface travels.
        let open=current.id!=main.id;
        let progress=s.transition.map_or(1.,|t|{
            let dt=(self.clock.saturating_sub(t) as f64/185.).min(1.);
            1.-(1.-dt).powi(3)
        });
        let f=s.pull.unwrap_or(if open{progress}else{1.-progress});
        let child=if open{current}else{rest[0]};
        // Keep the main view readable behind short supporting content.
        let extent=if mode==0&&s.pull.is_none()&&!s.expanded&&h>426.{
            let rows=if child.kind==0{s.indices(child.id,&self.jobs).len()}else{0};
            let useful=match child.kind{
                0=>191.+31.*rows.min(13) as f64,
                2..=4=>241.,
                11=>490.,
                _=>h*0.73,
            };
            (useful.clamp(h*0.48,h-32.)-71.)*f
        }else{(h-103.)*f};
        let before=d.hits.len();
        match mode{
            1=>{
                d.rect(PAPER,x,y,w,49.,0.);
                btn(d,choose(child),Rect::new(x+4.,y+4.,105.,41.),"☰   Панели",pale,ink);
                d.end(&short(&main.name,w-135.,15.),r.right()-12.,y+24.,15,INK);
                show(d,main,Rect::new(x,y+50.,w,h-50.));
            }
            4=>{
                show(d,main,Rect::new(x,y,w-40.,h));
                let step=(h/rest.len() as f64).min(55.);
                for (j,p) in rest.iter().enumerate(){
                    let v=y+j as f64*step;
                    let hot=d.hit(A::Work(choose(p)),r.right()-39.,v,39.,step-1.);
                    d.rect(if hot{pale}else{PAPER},r.right()-39.,v,39.,step-1.,7.);
                    mark(d,p.kind,r.right()-31.,v+step/2.-11.);
                }
            }
            6=>{
                show(d,main,Rect::new(x,y,w,h-66.));
                nav(d,&views,Rect::new(x,r.bottom()-61.,w,61.),true);
            }
            _=>show(d,main,Rect::new(x,y,w,h-73.)),
        }
        if mode!=0&&f<=0.&&s.pull.is_none(){return;}
        if open||f>0.{d.hits.truncate(before);}
        let card=match mode{
            1=>Rect::new(x-w*0.85*(1.-f),y,w*0.85,h),
            4=>Rect::new(r.right()-w*0.88*f,y,w*0.88,h),
            6=>Rect::new(x+11.,r.bottom()-h*0.86*f,w-22.,h*0.81),
            _=>Rect::new(x,r.bottom()-71.-extent,w,71.+extent),
        };
        let a=d.hits.len();
        d.c.save();d.c.clip_rect(x,y,w,h);
        if f>0.{
            d.c.set_fill_color_alpha("#0f1937",f*0.4);d.c.fill_rect(x,y,w,h);
        }
        if open&&progress>=1.{
            let outside=match mode{
                1=>Rect::new(card.right(),y,r.right()-card.right(),h),
                4=>Rect::new(x,y,card.x-x,h),
                _=>Rect::new(x,y,w,card.y-y),
            };
            if outside.width>0.&&outside.height>0.{d.hit(A::Work(W::ReturnMain),outside.x,outside.y,outside.width,outside.height);}
        }
        d.rect("#18255021",card.x-3.,card.y-3.,card.width+6.,card.height+8.,21.);
        d.rect(PAPER,card.x,card.y,card.width,card.height,if android{22.}else{15.});
        let side=matches!(mode,1|4);
        let handle=if side{43.}else{25.};
        let hot=d.hit(A::Work(W::Pull),card.x,card.y,card.width,handle);
        if side{
            d.label(if mode==1{"‹   Закрыть меню"}else{"Инспектор"},card.x+17.,card.y+22.,15,ink);
            d.end("×",card.right()-15.,card.y+22.,20,ink);
        }else{d.rect(if hot{ink}else{"#a7afc1"},card.center_x()-25.,card.y+10.,50.,5.,3.);}
        let tabs=Rect::new(card.x+4.,card.y+handle,card.width-8.,42.);
        nav(d,rest,tabs,false);
        if card.height>handle+108.{
            show(d,child,Rect::new(card.x+4.,tabs.bottom()+2.,card.width-8.,card.height-handle-49.));
        }
        d.c.restore();
        if progress<1.||s.pull.is_some(){
            // Keep the captured grip registered, even if the displaced panel is clipped.
            d.hits.truncate(a);
            if s.pull.is_some(){
                d.hit(A::Work(W::Pull),x,y,w,h);
            }
        }
    }
}
