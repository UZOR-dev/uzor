//! Modal chrome belongs to the host. The body and its state stay with the
//! original figure. The backdrop replaces all hit targets of the underlying app.
use super::*;

fn button(d:&mut Draw<'_>,a:A,r:Rect,label:&str,active:bool){
    let hot=d.hit(a,r.x,r.y,r.width,r.height);
    if active||hot{
        d.rect(if active{"#23493e"}else{"#343336"},r.x,r.y,r.width,r.height,6.);
    }
    let text=fit(d,label,r.width-9.,13);
    d.mid(&text,r.center_x(),r.center_y(),13,if active{MINT}else if hot{TEXT}else{"#d2d1d6"});
}
impl Boring{
    pub(super) fn panel_projection(&self,d:&mut Draw<'_>,b:&Block,panel:Id,r:Rect,view:View){
        let Some(p)=self.work.doc.get(panel)else{return};
        if p.kind!=9||r.width<100.{return}
        let start=d.hits.len();
        d.c.save();
        d.c.clip_rect(r.x,r.y,r.width,r.height);
        let side=view==View::Detail;
        let h=if side{r.height.min((r.width*0.88+110.).max(226.))}else{r.height};
        let body=Rect::new(r.x,r.y,r.width,h);
        if side{
            hit(d,action(b.id,Op::Companion),body);
            hit(d,action(b.id,Op::Shift),Rect::new(r.x,r.y,r.width-32.,38.));
        }
        let first=d.hits.len();
        self.work_widget(d,p,body);
        if side{
            for (a,_) in &mut d.hits[first..]{
                if let A::Work(W::Inspect(_,n))=*a{*a=A::Work(W::Story(action(b.id,Op::Candle(n))));}
            }
            d.rect(PAPER,r.right()-56.,r.y,56.,35.,0.);
            cross(d,0,Op::Close,Rect::new(r.right()-30.,r.y,30.,30.));
            if r.height>h+66.{
                let live=&self.work.live[&panel];
                d.rect(RULE,r.x,r.y+h+12.,r.width,1.,0.);
                d.label(&format!("Свеча № {}",live.inspect.unwrap_or(31)+1),r.x,r.y+h+37.,13,TEXT);
                d.end(workshop::PERIODS[self.work.route(panel).min(2)],r.right(),r.y+h+37.,13,MINT);
            }
        }
        if view==View::Phantom{d.hits.truncate(start);}else{crop(d,start,r);}
        d.c.restore();
    }

    pub(in crate::boring) fn full_figure(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let rt=&self.story.blocks;
        let Some(id)=rt.full else{return};
        let Some(b)=self.work.thread().and_then(|t|t.blocks.iter().find(|b|b.id==id))else{return};
        d.hits.clear();
        d.rect("#000000b5",0.,0.,w,h,0.);
        hit(d,action(id,Op::Shield),Rect::new(0.,0.,w,h));
        if w<175.||h<154.{return}
        let small=w<625.;
        let pad=if small{13.}else{26.};
        let foot=if small{94.}else{60.};
        let width=(w-if small{22.}else{82.}).min(915.);
        let wanted=match &b.content{
            Content::Trace{spans,..}=>261.+36.*spans.len() as f64,
            Content::Series{rows,..}=>82.+rows.len() as f64*if small{51.}else{65.},
            _=>(width*0.54).clamp(268.,440.),
        };
        let height=(wanted+pad+foot+12.).min(h-if small{24.}else{60.});
        let r=Rect::new(((w-width)/2.).round(),((h-height)/2.).round(),width,height);
        rt.full_rect.set(Some(global(d,r)));
        rt.full_track.set(None);
        let cy=r.bottom()-foot;
        let clip=Rect::new(r.x+pad,r.y+pad,r.width-2.*pad,(cy-r.y-pad-6.).max(16.));
        rt.full_max.set((wanted-clip.height).max(0.));
        let offset=rt.full_scroll.min(rt.full_max.get());
        let body=Rect::new(clip.x,clip.y-offset,clip.width,wanted);
        d.rect("#48474a",r.x-1.,r.y-1.,r.width+2.,r.height+2.,15.);
        d.rect(PAPER,r.x,r.y,r.width,r.height,14.);
        hit(d,action(id,Op::FloatBody),r);
        d.c.save();
        d.c.clip_rect(clip.x,clip.y,clip.width,clip.height);
        let start=d.hits.len();
        match b.content{
            Content::Trace{..}|Content::Series{..}=>data_view::figure(d,rt,b,body,View::Full),
            Content::Plot{..}=>chart_area(d,rt,b,body,View::Full),
            Content::Panel{panel,..}=>self.panel_projection(d,b,panel,body,View::Full),
            _=>{}
        }
        d.c.restore();
        crop(d,start,clip);
        if rt.full_max.get()>0.{
            d.rect(QUIET,r.right()-7.,clip.y+offset*clip.height/wanted,3.,clip.height*clip.height/wanted,1.5);
        }
        d.rect(RULE,clip.x,cy,clip.width,1.,0.);
        let y=cy+if small{6.}else{12.};
        let pin=rt.side==Some(id)&&rt.spot==Place::Side;
        let operation=|op|A::Work(W::Story(action(id,op)));
        let commands=match &b.content{
            Content::Series{..}=>{
                let st=&rt.controls[&id].data;
                vec![(operation(Op::Numbers),"Числа",!st.hide_numbers),
                    (operation(Op::RowScale),"По строкам",st.by_row),(operation(Op::ResetView),"Сброс",false)]
            }
            Content::Trace{..}=>{
                let mut v=vec![];
                if rt.controls[&id].selected.is_some(){v.push((operation(Op::FocusRange),"К событию",false));}
                v.push((operation(Op::ResetView),"Сбросить всё",false));
                v
            }
            Content::Plot{..}=>vec![(operation(Op::Previous),"Назад",false),(operation(Op::Peak),"Пик",false),
                (operation(Op::Next),"Вперёд",false),(operation(Op::ResetView),"Сброс",false)],
            Content::Panel{panel,..}=>workshop::PERIODS.iter().enumerate()
                .map(|(i,name)|(A::Work(W::Period(*panel,i)),*name,self.work.route(*panel)==i)).collect(),
            _=>vec![],
        };
        let space=if small{clip.width}else{clip.width-258.};
        let mut u=clip.x;
        let n=commands.len().max(1) as f64;
        for (a,label,selected) in commands{
            d.c.set_font("13px Inter");
            let size=if small{space/n}else{(d.c.measure_text(label)+28.).min(space/n)};
            button(d,a,Rect::new(u,y,size-2.,35.),label,selected);
            u+=size;
        }
        let y=if small{y+40.}else{y};
        let end=clip.right();
        let size=if small{(clip.width*0.33).min(93.)}else{93.};
        let side_w=if small{clip.width-size-6.}else{155.};
        let pin_label=if pin{"Убрать сбоку"}else if small{"Показать рядом"}else{"В боковую панель"};
        button(d,operation(Op::Pin),Rect::new(end-size-5.-side_w,y,side_w,35.),pin_label,pin);
        let done=Rect::new(end-size,y,size,35.);
        let hot=hit(d,action(0,Op::Close),done);
        d.rect(if hot{"#ffffff"}else{"#e6e5e7"},done.x,done.y,size,35.,8.);
        d.mid("Готово",done.center_x(),done.center_y(),13,PAPER);
    }
}
