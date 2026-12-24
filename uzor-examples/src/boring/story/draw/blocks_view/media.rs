//! The widget title and controls belong to Uzor. The media host only owns the content rectangle.
use super::*;

pub(super) fn targets(d:&mut Draw<'_>,rt:&Runtime,id:u16,r:Rect){
    let Some(c)=rt.controls.get(&id)else{return};
    for (i,t) in c.targets.iter().take(64).enumerate(){
        if !t.valid(){continue}
        let [x,y,w,h]=t.rect;
        hit(d,action(id,Op::Element(i)),Rect::new(r.x+x*r.width,r.y+y*r.height,w*r.width,h*r.height));
    }
}
impl Boring{
    pub(super) fn media_figure(&self,d:&mut Draw<'_>,b:&Block,r:Rect,preview:bool,host:panels::Host){
        use panels::{Op as Tool,Host};
        let rt=&self.story.blocks;
        if preview{
            if rt.images.borrow().contains_key(&b.id){picture(d,rt,b.id,r);}
            else if matches!(&b.content,Content::Video{src,..} if src=="uzor:ridge"){
                let t=rt.controls.get(&b.id).map_or(0,|c|c.time(self.clock));
                ridge(d,r,t as f64/12000.);
            }else{d.mid(b.content.title(),r.center_x(),r.center_y(),13,TEXT);}
            return
        }
        let clip=if host==Host::Origin{
            rt.view.get().map_or(r,|v|Rect::new((v.x-d.x)/d.scale,(v.y-d.y)/d.scale,v.width/d.scale,v.height/d.scale))
        }else{r};
        let target=panels::Target::Block(b.id);
        let rt_side=matches!(host,Host::Left|Host::Right);
        let r=if host==Host::Modal||rt_side{r.inset(6.)}else{r};
        if matches!(b.content,Content::Video{..}){
            // Keep the seek bar next to the picture on tall surfaces.
            let h=r.height.min(r.width*9./16.+66.);
            motion(d,rt,b,Rect::new(r.x,r.y,r.width,h),clip,self.clock);
        }else{
            icon(d,"web",r.x,r.y+15.,QUIET);
            title(d,b.content.title(),r.x+23.,r.y+15.,r.width-101.,14);
            web_body(d,rt,b,r,clip,View::Inline);
        }
        let expand=if host==Host::Modal{Tool::Back}else{Tool::FullView};
        for (i,op) in [Tool::SideView,expand].into_iter().enumerate(){
            let x=r.right()-52.+i as f64*35.;
            let y=r.y+15.;
            let hot=d.hit(A::Work(W::Surface(target,op)),x-16.,y-15.,32.,30.);
            let active=i==0&&rt_side;
            if hot||active{d.rect(if active{"#244239"}else{"#353539"},x-14.,y-13.,28.,26.,5.);}
            let color=if active{MINT}else if hot{TEXT}else{QUIET};
            if i==0{
                d.path(color,&[(x-8.,y-6.),(x+8.,y-6.),(x+8.,y+6.),(x-8.,y+6.),(x-8.,y-6.)],1.4);
                d.rect(color,x+1.,y-6.,1.5,12.,0.);
                if active{d.rect(color,x+4.,y-4.,2.,8.,0.);}
            }else if host==Host::Modal{
                for k in [-1.,1.]{
                    d.path(color,&[(x-5.,y-5.*k),(x+5.,y+5.*k)],1.5);
                }
            }else{
                for k in [-1.,1.]{
                    let (n,m)=(7.,2.);
                    d.path(color,&[(x+n*k,y-m*k),(x+n*k,y-n*k),(x+m*k,y-n*k)],1.4);
                    d.path(color,&[(x+n*k,y-n*k),(x+m*k,y-m*k)],1.4);
                }
            }
        }
    }
}
