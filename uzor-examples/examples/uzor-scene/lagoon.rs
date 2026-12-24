//! An original playable island. All generated geometry is in metres, Y up.
use super::{glb::Scene,world::World,Result};
use std::f32::consts::TAU;
use uzor_simulation::{solid::{Solid as Batch,Vec3 as V,Quat,radial},contact::P,game::Course};
const UP: V = V::Y;
const O: V = V::ZERO;
fn v(x:f32,y:f32,h:f32)->V { V::new(x,h,-y) }
fn ground(p:P)->V { V::new(p.0 as f32,0.,p.1 as f32) }
fn angle(i:i32,n:i32)->f32 { TAU*i as f32/n as f32 }

struct Rand(u32);
impl Rand {
    fn next(&mut self)->u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }
    fn pick<T:Copy>(&mut self, values:&[T])->T {values[((self.next() as u64*values.len() as u64)>>32) as usize]}
    fn range(&mut self,a:f32,b:f32)->f32 {a+(b-a)*((self.next()>>8) as f32/16777216.)}
    fn ring(&mut self, n:i32, radius:f32, jitter:f32, depth:f32)->Vec<V> {
        let start = self.range(0.,TAU);
        (0..n).map(|i|radial(start+angle(i,n))*radius*self.range(1.-jitter,1.+jitter)*V::new(1.,1.,depth)).collect()
    }
}

pub fn generate(w:&World, atlas:&[u8])->Result<Vec<u8>> {
    let level=&w.level;
    let c=&level.course;
    let mut s=Scene::default();
    for (name,color) in [
        ("basalt",0x36304c),("rock",0x594356),("sunrock",0xab6453),("ochre",0xd88252),
        ("sand",0xedb967),("shore",0xf6d490),("pore",0xbc753f),("dust",0xffe5a7),
        ("wood",0x65363d),("woodlit",0xb7663e),("copper",0xb35237),("rope",0xffcf79),
        ("moss",0x73983e),("fern",0x127963),("jade",0x26ab62),("new",0xbddf47),("reed",0x80c140),
        ("pine",0x104451),("bloom",0xfa334a),("petal",0xff7560),("plank",0x92504a),
        ("shell",0xffeabd),("indigo",0x212047),("ocean",0x0b6177),("cloth",0xee3043),
        ("seam",0x7c2d3e),("flame",0xff8730),("velvet",0x562648),("Atlas",0xffffff),
    ] { s.material(name,color,0.76,0.,0.); }
    for (name,color,r,m,g) in [
        ("lagoon",0x09baba,0.26,0.17,0.),("shallows",0x51dfc7,0.35,0.12,0.),("swell",0x32d9cd,0.26,0.14,0.),
        ("glint",0xc3fff4,0.35,0.,0.32),("brass",0xffb936,0.27,0.58,0.),("casing",0x158291,0.31,0.36,0.),
        ("glass",0x14243b,0.16,0.38,0.),("light",0x68fff0,0.25,0.08,2.4),("amber",0xffad19,0.27,0.16,0.95),
        ("tangerine",0xfb6513,0.32,0.21,0.19),("danger",0xff4332,0.31,0.12,0.64),
    ] { s.material(name,color,r,m,g); }
    let mut rng=Rand(level.tree.seed);
    island(&mut s,&mut rng,c);
    shore(&mut s,&mut rng);
    compass(&mut s,c);
    keeper(&mut s,c);
    fixtures(&mut s,c);
    let mut tree=Batch::default();
    tree.0.insert("Atlas".into(),w.assets.mesh.clone());
    s.add("UzorCanopy",ground(level.tree.root),tree);
    s.encode(atlas)
}

fn island(s:&mut Scene,r:&mut Rand,c:&Course) {
    let mut water=Batch::default();
    water.panel(-UP*0.98,[120.,120.,0.2],0.,"lagoon");
    for j in 0..2400 {
        let (x,y)=(r.range(-19.,19.),r.range(-18.,20.));
        if x.abs()<7. && y.abs()<4. {continue;}
        let key=if j%5==1 {"glint"} else {r.pick(&["shallows","swell","lagoon"])};
        let (size,d)=(r.range(0.06,0.68),r.range(0.018,0.09));
        let rays=r.ring(5,size,0.24,1.).into_iter().map(|p|p*V::new(1.,1.,d)).collect::<Vec<_>>();
        water.loft(v(x,y,r.range(-0.874,-0.855)),&rays,&[(0.,1.,key),(0.004,0.94,key)]);
    }
    s.add("TidalShallows",O,water);
    let mut land=Batch::default();
    let mut points=vec![];
    for side in 0..4 {
        for k in 0..28 {
            let t=k as f32/14.-1.;
            points.push([v(7.35*t,-4.32,0.),v(7.35,4.32*t,0.),v(-7.35*t,4.32,0.),v(-7.35,-4.32*t,0.)][side]);
        }
    }
    let mut prev=vec![];
    for (scale,h,key) in [(1.26,-0.95,"swell"),(1.13,-0.844,"shallows"),(1.10,-0.821,"glint"),
        (1.091,-0.80,"shallows"),(1.06,-0.73,"basalt"),(1.05,-0.46,"rock"),(1.04,-0.35,"sunrock"),
        (1.05,-0.23,"ochre"),(1.042,-0.13,"sunrock"),(1.025,-0.04,"sand"),(1.,0.,"shore")] {
        let ring:Vec<_>=points.iter().map(|&p|p*(scale+r.range(-0.009,0.009))+UP*h).collect();
        if !prev.is_empty(){land.skin(&prev,&ring,key);}
        prev=ring;
    }
    for i in 0..prev.len() {land.face(&[O,prev[i],prev[(i+1)%prev.len()]],"sand");}
    s.add("IslandShelf",O,land);
    let mut marks=Batch::default();
    for i in 0..1200 {
        let p=v(r.range(-7.22,7.22),r.range(-4.22,4.22),r.range(0.001,0.002));
        let key=r.pick(&["shore","shore","pore","dust","sand"]);
        let size=r.range(0.013,0.083)*if i%6==0 {3.} else {1.};
        let depth=r.range(0.10,0.51);
        marks.loft(p,&r.ring(5,size,0.32,depth),&[(0.,1.,key),(0.003,0.88,key)]);
    }
    for _ in 0..50 {
        let p=v(r.range(-7.,7.),r.range(-3.9,3.9),0.002);
        marks.rod(p,p+v(r.range(0.2,0.8),0.08,0.),0.008,0.001,4,"shore");
    }
    for p in [ground(c.spawn),ground(c.exit)] {
        for j in 0..18 {
            let a=angle(j,18);
            marks.panel(p+radial(a)*0.86+UP*0.009,[0.14,0.239,0.018],a,"ochre");
            marks.panel(p+radial(a)*0.857+UP*0.023,[0.045,0.136,0.013],a,"rope");
        }
    }
    s.add("ShellAndInlay",O,marks);
}

fn compass(s:&mut Scene,c:&Course) {
    let mut b=Batch::default();
    for j in 0..24 {
        let a=angle(j,24);
        let axis=radial(a);
        let p=axis*1.22+UP*0.012;
        b.panel(p,[0.22,0.277,0.025],a,"pore");
        b.panel(p+UP*0.014,[0.172,0.25,0.016],a,if j%3==0 {"rock"} else {"sunrock"});
        b.panel(p+UP*0.025,[if j%3==0 {0.132} else {0.067},0.027,0.008],a,"rope");
        if j%3==0 {
            let base=axis*0.42+UP*0.012;
            let tip=axis*if j%2==0 {1.01} else {0.86}+UP*0.012;
            let side=UP.cross(axis)*0.128;
            b.face(&[base,base+axis*0.09-side,tip],"ochre");
            b.face(&[base,tip,base+axis*0.09+side],"shore");
        }
    }
    for j in 0..64 {
        let d=radial(angle(j,64));
        b.rod(d*1.055+UP*0.011,radial(angle(j+1,64))*1.055+UP*0.011,0.012,0.012,5,"pore");
        if j%4==0 { b.lathe(d*1.421,0.045,&[(0.003,1.,"pore"),(0.015,0.72,"shore")],5,1.); }
    }
    let mut start=ground(c.spawn);
    for &end in c.pickups.iter().chain([&c.exit]) {
        let delta=ground(end)-start;
        let dir=delta.normalize_or_zero();
        for i in 2..(delta.length()/0.34) as i32-1 {
            let p=start+dir*(i as f32*0.34);
            if p.length()<1.6 || c.hazards.iter().any(|&h|p.distance(ground(h))<0.5) {continue;}
            let step=if i%2==0 {1.} else {-1.};
            b.panel(p+UP*0.011+UP.cross(dir)*0.085*step,[0.124,0.068,0.011],(-dir.z).atan2(dir.x)+0.22*step,"pore");
        }
        start=ground(end);
    }
    s.add("CompassRose",O,b);
}

fn plant(b:&mut Batch,r:&mut Rand,p:V,size:f32,flower:bool) {
    for k in 0..8 {
        let d=radial(angle(k,8)+r.range(-0.2,0.2));
        let h=r.range(0.58,1.25)*size;
        let leaf=r.pick(&[["pine","fern"],["fern","jade"],["jade","reed"],["reed","new"]]);
        b.ribbon(p,d*size*r.range(0.39,1.1),0.21*size,[h*1.9,h*1.38],leaf,4,false);
    }
    if flower {
        for i in 0..6 {
            b.ribbon(p+UP*size*0.48,radial(angle(i,6))*size*0.36,size*0.12,[size,0.58*size],["bloom","petal"],4,false);
        }
        b.orb(p+UP*0.96*size,0.11*size,"amber",6,1.,1.);
    }
}

fn palm(s:&mut Scene,r:&mut Rand,root:V,height:f32,lean:V,name:&str) {
    let mut b=Batch::default();
    let center=|t:f32|root+lean*(1.55*t-0.55*t*t)+UP*height*t;
    for i in 0..13 {
        let t=i as f32/13.;
        let radius=height*(0.058-0.028*t);
        b.rod(center(t),center(t+1./13.),radius,radius*0.8,9,r.pick(&["woodlit","plank","woodlit"]));
        b.rod(center(t),center(t+0.009),radius*1.04,radius,9,"wood");
    }
    let tip=center(1.);
    for i in 0..18 {
        let d=radial(angle(i,11));
        let size=height*r.range(0.36,0.60);
        let keys=if i<11 {r.pick(&[["pine","fern"],["fern","jade"]])} else {r.pick(&[["jade","reed"],["reed","new"]])};
        let (rise,stalk)=if i<11 {(0.63,0.07)} else {(1.18,0.28)};
        b.ribbon(tip,d*size,0.19*size,[size*rise,size*r.range(1.02,1.29)],keys,10,true);
        b.rod(tip,tip+d*size*0.35+UP*size*stalk,0.018,0.006,7,"moss");
    }
    for i in 0..6 {
        b.orb(tip+radial(angle(i,6))*0.17-UP*r.range(0.06,0.3),0.135,r.pick(&["flame","bloom","ochre"]),7,1.23,1.);
    }
    s.add(name,O,b);
}

fn shore(s:&mut Scene,r:&mut Rand) {
    let (mut cliffs,mut green)=(Batch::default(),Batch::default());
    let mut basalt=|p:V,size:f32,h:f32,r:&mut Rand|{
        cliffs.loft(p,&r.ring(7,size,0.18,1.),&[(-0.30,1.,"basalt"),(0.32*h,1.07,"rock"),
            (0.50*h,1.,"sunrock"),(0.58*h,1.02,"rock"),(0.79*h,0.91,"sunrock"),(0.84*h,0.99,"ochre"),
            (0.95*h,0.97,"sunrock"),(h,0.83,r.pick(&["sand","shore","ochre"]))]);
    };
    for j in 0..210 {
        let sign=if j%4==0 || j%4==3 {1.} else {-1.};
        let p=if j%4<2 {v(r.range(-7.52,7.52),sign*r.range(4.09,4.53),-0.22)}
            else {v(sign*r.range(7.05,7.53),r.range(-4.15,4.15),-0.22)};
        let size=r.range(0.08,0.47);
        let h=0.2+r.range(0.25,1.36)*size;
        basalt(p,size,h,r);
        let leaf=r.range(0.12,0.58);
        if j%3!=0 {plant(&mut green,r,p+UP*(h-0.06),leaf,j%9==1);}
    }
    for (x,y,h) in [(-8.6,3.4,2.1),(8.2,4.,1.6),(-5.,7.65,2.8),(1.6,7.6,1.5),
        (7.4,8.2,3.5),(-8.8,-3.1,1.7),(9.3,-4.1,1.2),(12.,1.,1.4),(-4.,-7.2,1.2),(4.5,-7.5,1.3)] {
        for i in 0..11 {
            let p=v(x,y,-0.92)+radial(angle(i,11))*r.range(0.3,1.5);
            let summit=h*r.range(0.32,1.38);
            basalt(p,r.range(0.38,1.1),summit,r);
            let size=r.range(0.3,0.88);
            if i%2==0 {plant(&mut green,r,p+UP*summit,size,true);}
        }
    }
    for _ in 0..90 {
        let (x,y)=(r.range(-13.,13.),r.range(-10.,11.));
        if x.abs()>=7.8 || y.abs()>=5. {basalt(v(x,y,-0.92),r.range(0.07,0.53),r.range(0.08,0.42),r);}
    }
    for j in 0..95 {
        let p=v(r.range(-6.9,6.9),r.pick(&[-1.,1.])*r.range(3.77,4.19),0.002);
        let size=r.range(0.09,0.38);
        plant(&mut green,r,p,size,j%5==0);
    }
    for (x,y) in [(4.8,5.6),(-3.2,6.12),(-4.2,-6.12),(4.8,-6.45)] {
        basalt(v(x,y,-0.92),0.99,0.84,r);
        for i in 0..6 {plant(&mut green,r,v(x,y,-0.16)+radial(angle(i,6))*0.52,0.47,i%3==0);}
    }
    s.add("Cliffs",O,cliffs);
    s.add("ShoreGarden",O,green);
    for (j,(x,y,h,dx,dy)) in [(-7.2,3.6,3.2,1.1,-0.28),(-6.9,-4.,2.5,1.1,-0.3),
        (7.05,3.75,3.,-0.7,0.1),(7.6,-4.04,2.64,-0.83,-0.6),(4.8,5.6,2.42,0.9,0.13),
        (-3.2,6.12,2.6,0.6,0.),(-4.2,-6.12,3.,0.6,-0.3),(4.8,-6.45,3.1,-0.4,-0.3)].into_iter().enumerate() {
        palm(s,r,v(x,y,-0.42),h,v(dx,dy,0.),&format!("FanPalm{j:02}"));
    }
}

fn keeper(s:&mut Scene,c:&Course) {
    let root=Some(s.node("Keeper",ground(c.spawn),Quat::from_rotation_y(0.62),None,Batch::default()));
    let mut b=Batch::default();
    for (i,d) in [-1.,1.].into_iter().enumerate() {
        let mut leg=Batch::default();
        leg.rod(O,-UP*0.17,0.085,0.071,7,"indigo");
        leg.orb(v(0.,-0.036,-0.205),0.118,"wood",8,0.72,1.3);
        leg.rod(-UP*0.101,-UP*0.153,0.109,0.114,9,"brass");
        s.node(&format!("Boot{i}"),v(d*0.133,0.,0.295),Quat::IDENTITY,root,leg);
        b.rod(v(d*0.226,0.,0.59),v(d*0.294,-0.045,0.384),0.093,0.073,8,"casing");
        b.orb(v(d*0.295,-0.056,0.351),0.102,"indigo",8,1.,1.);
        b.rod(v(d*0.30,-0.04,0.407),v(d*0.287,-0.045,0.459),0.096,0.098,8,"brass");
        b.orb(v(d*0.119,-0.393,0.913),0.046,"light",10,1.67,0.66);
        b.rod(v(d*0.304,0.,0.918),v(d*0.376,0.,0.918),0.121,0.103,9,"brass");
    }
    b.lathe(O,0.267,&[(0.246,0.94,"indigo"),(0.32,1.,"ocean"),(0.512,0.9,"casing"),
        (0.596,1.,"brass"),(0.65,0.82,"indigo")],12,0.81);
    b.lathe(O,0.266,&[(0.34,1.,"wood"),(0.40,0.98,"woodlit")],12,0.84);
    b.panel(v(0.,-0.231,0.376),[0.128,0.032,0.088],0.,"brass");
    b.orb(v(0.,0.199,0.507),0.174,"copper",9,1.15,0.88);
    b.orb(UP*0.648,0.302,"cloth",13,0.29,0.88);
    b.orb(v(0.,-0.265,0.597),0.08,"brass",8,0.87,0.49);
    b.orb(UP*0.909,0.34,"indigo",16,0.96,1.);
    b.orb(v(0.,-0.151,0.917),0.321,"glass",16,0.787,0.81);
    b.lathe(O,0.46,&[(1.018,0.95,"brass"),(1.047,1.,"brass"),(1.092,0.77,"casing"),
        (1.161,0.695,"ocean"),(1.273,0.53,"casing"),(1.335,0.29,"brass"),(1.36,0.16,"brass")],16,1.);
    b.orb(UP*1.358,0.074,"brass",8,1.,1.);
    b.rod(UP*1.397,v(-0.097,0.03,1.55),0.021,0.019,7,"indigo");
    b.orb(v(-0.098,0.03,1.557),0.061,"amber",8,1.,1.);
    s.node("Oilskin",O,Quat::IDENTITY,root,b);
    let mut tail=Batch::default();
    tail.ribbon(O,v(-0.24,0.79,0.),0.141,[0.51,0.82],["cloth","bloom"],8,false);
    tail.ribbon(O,v(0.15,0.54,0.),0.137,[0.22,0.52],["cloth","seam"],6,false);
    s.node("Scarf",v(0.,0.16,0.651),Quat::IDENTITY,root,tail);
}

fn fixtures(s:&mut Scene,c:&Course) {
    for (i,&p) in c.pickups.iter().enumerate() {
        let (mut base,mut orb)=(Batch::default(),Batch::default());
        base.lathe(O,0.31,&[(0.,0.89,"rock"),(0.048,1.,"copper"),(0.093,0.94,"brass"),(0.115,0.71,"indigo")],9,1.);
        base.rod(UP*0.113,UP*0.127,0.165,0.165,7,"light");
        s.add(&format!("Socket{i}"),ground(p),base);
        orb.lathe(O,0.218,&[(-0.33,0.05,"brass"),(-0.055,1.,"tangerine"),(0.047,1.,"amber"),(0.31,0.035,"flame")],6,1.);
        let circle=|a:f32|v(a.cos()*0.329,0.,a.sin()*0.41);
        for k in 0..10 {orb.rod(circle(angle(k,10)),circle(angle(k+1,10)),0.024,0.024,7,"brass");}
        s.node(&format!("Prism{i}"),ground(p)+UP*0.653,Quat::from_rotation_x(-0.52),None,orb);
    }
    for (i,&p) in c.hazards.iter().enumerate() {
        let mut b=Batch::default();
        b.lathe(O,0.414,&[(0.003,0.92,"rock"),(0.055,1.,"indigo"),(0.081,0.95,"danger"),(0.107,0.91,"velvet")],10,1.);
        for k in 0..7 {
            let d=radial(angle(k,7));
            b.rod(d*0.221+UP*0.09,d*0.35+UP*0.31,0.105,0.023,5,"bloom");
            b.rod(d*0.30+UP*0.221,d*0.39+UP*0.392,0.055,0.002,5,"danger");
        }
        b.rod(UP*0.12,UP*0.564,0.17,0.006,5,"seam");
        b.rod(UP*0.31,UP*0.596,0.106,0.002,5,"danger");
        s.add(&format!("Urchin{i}"),ground(p),b);
    }
    let mut gate=Batch::default();
    for sign in [-1.,1.] {
        let x=sign*0.58;
        gate.lathe(v(x,0.,0.),0.22,&[(0.,1.12,"basalt"),(0.17,1.22,"rock"),(0.25,1.02,"brass"),
            (0.31,0.81,"indigo"),(1.48,0.67,"ocean"),(1.55,0.83,"brass"),(1.67,0.85,"wood")],8,1.);
        for k in 0..3 {
            gate.panel(v(x,-0.158,0.44+k as f32*0.34),[0.063,0.042,0.201],0.,"light");
        }
        gate.panel(v(sign*0.81,-0.15,1.225),[0.215,0.054,0.825],0.,"cloth");
        gate.panel(v(sign*0.81,-0.18,0.949),[0.204,0.032,0.048],0.,"rope");
        gate.panel(v(sign*0.81,-0.18,1.196),[0.074,0.042,0.119],0.,"rope");
        gate.rod(v(sign*0.83,0.,1.83),v(sign*1.13,0.,2.1),0.124,0.036,7,"brass");
    }
    gate.panel(UP*1.67,[1.83,0.41,0.177],0.,"brass");
    gate.panel(UP*1.82,[2.02,0.52,0.174],0.,"casing");
    for x in [-0.52,0.,0.52] {gate.panel(v(x,0.,1.926),[0.186,0.186,0.045],TAU/8.,"brass");}
    gate.rod(UP*1.54,v(0.,-0.32,1.54),0.23,0.207,8,"brass");
    gate.rod(v(0.,-0.32,1.54),v(0.,-0.35,1.54),0.139,0.117,6,"light");
    s.add("Beacon",ground(c.exit),gate);
    if let Some(wall)=&c.wall {
        let mut b=Batch::default();
        for &p in &wall.points {
            let p=ground(p);
            b.rod(p,p+0.6*UP,0.099,0.082,7,"wood");
            b.rod(p+UP*0.488,p+UP*0.56,0.093,0.093,7,"rope");
            b.rod(p+UP*0.587,p+UP*0.624,0.086,0.086,7,"brass");
        }
        for span in wall.points.windows(2) {
            let (a,p)=(ground(span[0]),ground(span[1]));
            for h in [0.18,0.391] {b.rod(a+h*UP,p+h*UP,0.061,0.061,6,"woodlit");}
            let d=(p-a).normalize();
            let n=d.cross(UP)*if wall.block_left {1.} else {-1.};
            for k in [0.29,0.66] {
                let mid=a.lerp(p,k)+0.022*UP;
                for sign in [-1.,1.] {b.rod(mid+d*sign*0.092,mid+n*0.203,0.018,0.018,7,"shell");}
            }
        }
        s.add("Breakwater",O,b);
    }
}
