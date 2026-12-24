use super::*;
impl Boring{
    pub(crate) fn scatter_data(&self,d:&mut Draw<'_>,r:Rect,action:A,preview:Option<Bounds>,selection:Option<Bounds>,primary:Option<usize>){
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let g=Rect::new(x+40.,y+56.,w-64.,(h-92.).max(17.));
        d.hit(action,g.x,g.y,g.width,g.height);
        let px=|n:u32|g.x+g.width*n as f64/100.;
        let py=|n:u32|g.bottom()-g.height*n as f64/100.;
        for n in (0..=100).step_by(if g.height<110.{50}else{20}){
            d.rect("#dfe1ee",g.x,py(n),g.width,1.,0.);d.rect("#dfe1ee",px(n),g.y,1.,g.height,0.);
            d.end(&n.to_string(),g.x-7.,py(n),12,"#626981");
            d.mid(&n.to_string(),px(n),g.bottom()+16.,12,"#626981");
        }
        let bounds=preview.map(|[a,b,c,e]|[a.min(b),a.max(b),c.min(e),c.max(e)]).or(selection);
        if let Some([a,b,c,e])=bounds{
            let (left,top,width,height)=(px(a),py(e),px(b)-px(a),py(c)-py(e));
            d.rect("#28b69822",left,top,width,height,0.);
            d.c.set_stroke_color("#0d837c");d.c.set_stroke_width(1.7);
            d.c.stroke_rect(left,top,width,height);
            for u in [left,left+width]{for v in [top,top+height]{d.rect("#0d837c",u-2.5,v-2.5,5.,5.,1.);}}
        }
        for (i,j) in self.jobs.iter().enumerate(){
            let (u,v)=(px(j.mb),py(j.seconds));
            let clr=if primary==Some(i){"#de6927"}else if bounds.is_none_or(|b|Self::inside(j,b)){"#0d837c"}else{"#a7abc4"};
            d.dot("#ffffff",u,v,6.6);d.dot(clr,u,v,5.1);
            if primary==Some(i){
                let at=if u>g.right()-45.{u-26.}else{u+26.};
                d.rect("#ffebda",at-18.,v-11.,36.,22.,5.);d.mid(&j.id,at,v,12,"#96390d");
            }
        }
    }

}
