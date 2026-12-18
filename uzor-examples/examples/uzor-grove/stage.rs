use crate::{
    ground::View, ui::{D, GOLD, PAPER, RED, LIME, BG}, world::World,
};
use uzor_simulation::{contact::P, game::Outcome, texture::Image};

pub fn image(d: &mut D, src: &Image, x: f64, y: f64, w: f64, h: f64) {
    if let Some(target) = d.c.image_painter() {
        target.draw_image_rgba(&src.pixels,src.width as u32,src.height as u32,x,y,w,h);
    }
}

fn xy(p: P) -> (f64,f64) { (p.0,p.1) }

fn ring(d: &mut D, camera: View, p: P, r: f64, color: &str, width: f64) {
    let edge: Vec<_> = (0..=32).map(|i| {
        let t = i as f64 * std::f64::consts::TAU/32.;
        xy(camera.project(p+P(t.cos(),t.sin())*r,0.))
    }).collect();
    d.path(color,&edge,width);
}

fn terrain(d: &mut D, world: &World, v: View) {
    let q = |x,z,h| xy(v.project(P(x,z),h));
    d.rect("#173c3d",0.,0.,600.,400.,0.);
    if v == View::Perspective {
        d.rect("#305557",0.,0.,600.,123.,0.);
        d.dot("#ffe49d",487.,45.,24.);
        for (i,c) in ["#427274","#2a5458","#193d40"].iter().enumerate() {
            let mut outline = vec![(0.,149.)];
            for j in 0..=36 {
                let x = j as f64 * 17.;
                let y = 44. + i as f64*21. + (0.046*x+i as f64*3.4).sin()*14. + (j*17%11) as f64;
                outline.push((x,y));
            }
            outline.push((600.,149.));
            d.path(c,&outline,0.);
        }
        let edge = |z,h| [q(-7.,z,h),q(7.,z,h)];
        let [a,b] = edge(4.,0.);
        let [c,e] = edge(4.,-0.58);
        d.path("#503f32",&[a,b,e,c],0.);
        for k in -7..7 {
            let x = k as f64;
            d.path("#77573a",&[q(x+0.03,4.,0.),q(x+0.96,4.,0.),q(x+0.96,4.,-0.4),q(x+0.03,4.,-0.4)],0.);
        }
    }
    image(d,&world.assets.views[if v == View::Top {0} else {1}],0.,0.,600.,400.);
    let outline = [q(-7.,-4.,0.),q(7.,-4.,0.),q(7.,4.,0.),q(-7.,4.,0.),q(-7.,-4.,0.)];
    d.path("#dce88a99",&outline,2.);
    // The thin border and posts remain visible under all exposure settings.
    for j in -7..=7 {
        for z in [-4.,4.] {
            let p = v.project(P(j as f64,z),0.);
            d.dot("#314e41",p.0,p.1,3.8);
            d.dot("#e0da98",p.0,p.1-1.,2.2);
        }
    }
}

fn crystal(d: &mut D, v: View, p: P, time: f64) {
    ring(d,v,p,0.32,"#19342d70",0.);
    let P(x,mut y) = v.project(p,0.55);
    y -= 3.*(time*4.+p.0).sin();
    d.dot("#f9d45238",x,y,21.);
    d.path("#764819",&[(x,y-17.),(x+13.,y-2.),(x,y+16.),(x-13.,y-2.)],0.);
    d.path(GOLD,&[(x,y-14.),(x+10.,y-2.),(x,y+13.),(x-10.,y-2.)],0.);
    d.path("#fffad4",&[(x,y-14.),(x-10.,y-2.),(x+1.,y-4.)],0.);
    d.path("#f69727",&[(x+1.,y-4.),(x+10.,y-2.),(x,y+13.)],0.);
    d.dot(PAPER,x-2.,y-6.,2.);
}

fn spike(d: &mut D, v: View, p: P) {
    ring(d,v,p,0.42,"#5b332f",0.);
    ring(d,v,p,0.42,"#ffb09c",1.4);
    let P(x,y) = v.project(p,0.02);
    for a in [-0.95f64,0.,0.95] {
        let x = x + a*10.;
        let top = y - if a==0. {18.} else {10.};
        d.path(RED,&[(x-7.,y+6.),(x,top),(x+7.,y+6.)],0.);
        d.path("#ffa486",&[(x-7.,y+6.),(x,top),(x,y+1.)],0.);
    }
    d.dot("#632835",x,y-27.,9.);
    d.mid("!",x,y-27.,14,PAPER);
}

fn exit(d: &mut D, v: View, p: P, open: bool) {
    let color = if open { LIME } else { "#bfd3cc" };
    ring(d,v,p,0.56,"#142c35aa",0.);
    ring(d,v,p,0.56,color,2.4);
    let P(x,y) = v.project(p,0.1);
    d.path(color,&[(x-9.,y),(x+8.,y)],3.);
    d.path(color,&[(x+2.,y-7.),(x+9.,y),(x+2.,y+7.)],3.);
    if v == View::Perspective {
        let a = v.project(p+P(-0.49,0.),0.);
        let b = v.project(p+P(0.49,0.),0.);
        d.path(color,&[xy(a),(a.0,a.1-29.),(x,y-42.),(b.0,b.1-29.),xy(b)],3.);
    }
}

fn player(d: &mut D, world: &World, v: View) {
    let s = world.game.state();
    let r = world.level.course.radius;
    let shade = world.assets.shadow.sample(s.position) as f64 / 255.;
    let dx = v.project(s.position+P(r,0.),0.).0-v.project(s.position,0.).0;
    let P(x,y) = v.project(s.position,s.height+r);
    let size = dx*(1.+s.height*0.15);
    ring(d,v,s.position,r*1.22,"#1421287f",0.);
    if s.height > 0.02 { ring(d,v,s.position,r*1.5,"#f4fcda9a",1.5); }
    d.dot("#143646",x,y,size+2.6);
    d.dot("#f3fff0",x,y,size+1.);
    d.dot("#106c82",x,y,size-1.);
    let color = if shade > 0.25 { "#2b9bcf" } else { "#37d5f1" };
    d.dot(color,x-0.09*size,y-0.12*size,size*0.87);
    d.dot("#b6f7ff",x-0.32*size,y-0.39*size,size*0.34);
    d.dot(PAPER,x-0.39*size,y-0.44*size,size*0.19);
}

pub fn render(d: &mut D, w: &World, v: View) {
    let course = w.game.course();
    let s = w.game.state();
    d.c.save();
    d.c.clip_rect(0.,0.,600.,400.);
    terrain(d,w,v);
    if let Some(wall) = &course.wall {
        for edge in wall.edges() {
            let q = |p,h| xy(v.project(p,h));
            let (a,b) = (edge.a,edge.b);
            d.path("#79462d",&[q(a,0.),q(a,0.5),q(b,0.5),q(b,0.)],0.);
            d.path("#463128",&[q(a,0.),q(b,0.)],9.);
            d.path("#f2af74",&[q(a,0.5),q(b,0.5)],6.);
            for p in [a,b] {
                let P(x,y) = v.project(p,0.5);
                d.dot("#784b34",x,y,6.);
                d.dot("#ffd392",x,y,4.);
            }
            let m = (a+b)*0.5;
            let n = edge.normal;
            let tip = m-n*0.37;
            d.path(PAPER,&[q(m+n.perp()*0.13,0.),q(tip,0.),q(m-n.perp()*0.13,0.)],2.);
        }
    }
    exit(d,v,course.exit,s.collected.iter().all(|b|*b));
    for &p in &course.hazards { spike(d,v,p); }
    for (i,&p) in course.pickups.iter().enumerate() {
        if !s.collected[i] { crystal(d,v,p,s.tick as f64/120.); }
    }
    if let Some(p) = w.destination { ring(d,v,p,0.3,PAPER,2.); }
    player(d,w,v);
    d.rect("#0d242bc0",12.,9.,161.,27.,6.);
    d.label(if v==View::Top {"01    ВИД СВЕРХУ"} else {"02    ПЕРСПЕКТИВА"},23.,22.,14,PAPER);
    let caption = match s.outcome {
        Outcome::Won => Some("Выход открыт. Победа!"),
        Outcome::Hit => Some("Шипы! Попробуйте ещё"),
        Outcome::Timeout => Some("Время вышло"),
        Outcome::Playing => None,
    };
    if let Some(text) = caption {
        d.rect(BG,145.,164.,310.,64.,12.);
        d.mid(text,300.,196.,21,if s.outcome==Outcome::Won {LIME} else {GOLD});
    }
    d.c.restore();
}
