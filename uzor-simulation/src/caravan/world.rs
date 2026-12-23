use super::*;
use crate::{solid::{Solid,radial},mesh::Mesh,texture::noise};
use glam::Vec2;

pub const POOL:Vec2=Vec2::new(1.7,-9.8);
pub const POOL_R:Vec2=Vec2::new(10.2,6.6);
pub const WATER:f32=-0.26;
pub const SIGILS:[[f32;2];6]=[[6.,0.],[14.,-6.],[11.,-16.],[1.,-19.],[-11.,-11.],[-7.,-1.6]];
pub fn bank(p:Vec2)->f32 {
    ((p-POOL)/POOL_R).length()+0.042*(p.x*1.23+p.y*0.49).sin()+0.02*(p.y*2.7).cos()
}
pub fn ground(p:Vec2)->f32 {
    let edge=bank(p);
    let wave=(p.x*0.44+p.y*0.28).sin()*0.22+0.14*(p.y*0.74-p.x*0.24).sin();
    let dry=((edge-1.)*2.).clamp(0.,1.);
    let flat=((p.length()-1.6)*0.4).clamp(0.,1.);
    WATER+(edge-1.).clamp(-0.45,0.31)*0.88+wave*dry*flat
        +((p-POOL).length()-20.).clamp(0.,13.)*(0.057+wave*0.24)
}
pub use self::SIGILS as TRAIL;
pub struct Landscape {
    pub mesh:Mesh, pub material:Vec<Mat>, pub obstacles:Vec<[f32;3]>,
}
impl Landscape {
    pub fn new()->Self {
        let mut f=Form::default();
        let mut obstacles=Vec::new();
        let mut props=Solid::default();
        let mut rnd=0;
        let mut roll=||{rnd+=1;noise(249,rnd,12)};
        f.grid(126,126,Sand,false,|_,_,u,w|{
            let p=Vec2::new(80.*u-40.,80.*w-45.);
            (v(p.x,ground(p),p.y),V::Y,0.into())
        });
        f.grid(24,16,Lake,false,|_,_,u,w|(v(POOL.x+(u-0.5)*24.,WATER,POOL.y+(w-0.5)*16.),V::Y,0.into()));
        // Ripple strips hug the water. Land above the waterline occludes them.
        for _ in 0..165{
            let p=v(POOL.x+20.*roll()-10.,WATER+0.012,POOL.y+13.*roll()-6.5);
            let d=0.16+1.15*roll();
            props.face(&[p,p+v(0.5*d,0.,0.04),p+v(d,0.,0.)],Wave.name());
        }
        // Three continuous horizon rings, each with a separate dune rhythm.
        for i in 0..3 {
            let k=i as f32;
            f.grid(240,9,if i==0{Ridge}else{Rock},true,|_,_,u,w|{
                let a=TAU*u;
                let x=(a*7.+k*1.5).sin()+0.47*(a*15.-k*1.8).cos()+0.27*(a*31.+k*2.).sin();
                let h=2.7+k*2.35+x*(1.4+k*0.65);
                let r=27.+k*15.+w*20.;
                (radial(a)*r+V::Y*(-1.5+h*(PI*w).sin()),V::Y,0.into())
            })
        }
        for (x,z,h,lean) in [
            (-4.65,-2.4,4.35,1.34),(-6.5,-4.4,3.8,-0.5),(-8.2,-4.7,4.9,1.1),
            (7.,-4.1,4.6,-0.9),(8.2,-3.3,3.6,0.48),(10.,-5.,5.4,-0.51),
            (-9.6,-9.,4.,0.8),(-8.8,-14.4,3.2,1.1),(-7.9,-15.8,3.9,0.85),
            (7.55,-17.,2.85,0.96),(9.9,-17.5,4.8,1.35),(8.4,-16.,2.1,-0.46),
            (9.5,-15.5,3.2,0.18),(12.3,-11.,5.,-1.5),(12.3,-10.,3.74,0.6),
            (-6.6,7.3,4.,0.72),(5.,7.,3.9,-1.45),(8.,7.,3.1,-0.9)
        ] {
            let root=v(x,ground(Vec2::new(x,z))-0.09,z);
            obstacles.push([x,z,0.29]);
            let trunk=|u:f32|root+v(lean*(0.94*u+0.19*(PI*u).sin()),h*u,0.23*(u*PI).sin());
            for i in 0..12 {
                let t=i as f32/12.;
                let r=(0.22-0.108*t)*h*0.25;
                props.rod(trunk(t),trunk(t+0.091),r*0.8,r,7,if i%3==0{Sole}else{Bark}.name());
            }
            for j in 0..15{
                let a=j as f32*2.399+z;
                let (d,b)=(radial(a),radial(a+1.571));
                let depth=0.7-0.077*j as f32;
                let reach=(0.36+0.16*roll())*h;
                let lift=0.13+0.08*roll();
                let base=trunk(1.);
                let axis=|t:f32|base+t*d*reach+V::Y*(depth*t*reach+lift*h*(PI*t).sin());
                f.grid(10,2,if j<7{Frond}else{Palm},false,|i,_,u,w|{
                    let off=2.*w-1.;
                    let width=(u*PI).sin().max(0.).powf(0.6)*0.34;
                    let tooth=if i%2==0{0.94}else{0.53};
                    (axis(u)+b*off*width*tooth+V::Y*(1.-off.abs())*width*0.42,V::Y,0.into())
                });
                for n in 2..8{
                    let u=n as f32/9.;
                    for s in [-1.,1.]{
                        let p=axis(u);
                        props.face(&[p,p+b*s*0.41+d*0.21-V::Y*(0.09+0.2*u),axis(u+0.12)],Palm.name())
                    }
                }
            }
        }
        // Reed beds, stones and fine wind-scoured outcrops.
        for _ in 0..198{
            let a=roll()*TAU;
            let p=POOL+Vec2::from_angle(a)*POOL_R*(1.01+roll()*0.09);
            let root=v(p.x,ground(p)-0.055,p.y);
            let r=0.055+roll().powi(5)*0.43;
            if a.sin()>0.86&&r>0.29{continue}
            if roll()<0.45 {
                for j in 0..6{
                    let side=radial(j as f32);
                    props.face(&[root-side*0.06,root+V::Y*(0.15+roll()*0.5)+side*0.31,root+V::Z.cross(side+V::Y)*0.07],if j%2==0{Frond}else{Palm}.name());
                }
            }else{
                props.orb(root,r,if r>0.23{Rock}else{Ridge}.name(),6,0.83,0.7);
            }
        }
        for i in 0..440 {
            let mut x=(roll()-0.5)*36.;
            let mut z=(roll()-0.5)*31.;
            if i<100 {x*=0.34;z=1.6+z*0.13}
            let p=Vec2::new(x,z);
            if bank(p)<1.02||p.length()<1.2{continue}
            let size=0.016+(roll().powi(4))*0.16;
            let a=v(x,ground(p)+0.018,z);
            let (dx,dz)=(V::X*size,V::Z*size*0.54);
            let name=if i%4==0{Lime}else{Ridge}.name();
            props.face(&[a-dx,a+V::Y*size*0.65,a+dz],name);
            props.face(&[a+dz,a+V::Y*size*0.65,a+dx],name);
        }
        // A stepped cliff-side town across the water. All roofs are accessible
        // to the orbit camera. Columns and archways are real geometry.
        for i in 0..26{
            let x=7.85+roll()*12.;
            let z= -21.5-roll()*6.;
            let p=v(x,ground(Vec2::new(x,z))-0.3,z);
            let w=1.5+roll()*2.9;
            let h=1.6+roll()*1.7;
            let c=if i%3==0{Adobe}else{Lime};
            props.panel(p+V::Y*(0.5*h),[w,2.4,h],0.,c.name());
            props.panel(p+V::Y*(h-0.23),[w+0.18,2.61,0.18],0.,Ridge.name());
            for j in -1..=1 {
                let d=p+v(w*0.26*j as f32,h-1.12,1.21);
                props.panel(d+V::Y*0.25,[0.25,0.04,0.5],0.,Leather.name());
                props.orb(d+V::Y*0.5,0.128,Leather.name(),6,1.,0.3);
            }
        }
        for (x,z,h,w) in [(6.85,-24.,3.7,1.22),(8.85,-23.,5.25,1.84),(13.,-22.,3.5,1.42),
            (13.,-24.,6.1,0.54),(11.7,-22.,6.4,0.47),(7.2,-21.,5.6,0.42),(-12.,4.,5.4,0.7)]{
            let p=v(x,ground(Vec2::new(x,z))-0.3,z);
            props.lathe(p,w,&[(0.,1.25,Lime.name()),(h-1.,0.94,Lime.name()),(h-0.84,1.24,Adobe.name()),
                (h-0.63,1.21,Brass.name()),(h-0.61,1.,Lime.name()),(h,1.,Lime.name()),
                (h+0.13,1.06,Brass.name()),(h+0.25,1.1,Tile.name()),(h+w*0.75,0.85,Tile.name()),
                (h+w*1.14,0.36,Tile.name()),(h+w*1.46,0.,Tile.name())],16,1.);
            props.rod(p+V::Y*(h+w),p+V::Y*(h+w*1.5+0.68),0.06,0.025,7,Brass.name());
            props.orb(p+V::Y*(h+w*1.5+0.34),0.14,Brass.name(),8,1.,1.);
        }
        for (x,z,yaw) in [(7.,2.8,1.2),(-13.,-2.,0.5),(13.,-12.,0.2),(-5.65,-18.,0.),(1.,9.,0.)]{
            let base=v(x,ground(Vec2::new(x,z))-0.22,z);
            let axis=radial(yaw);
            for s in [-1.,1.]{
                let d=base+axis*1.9*s;
                props.panel(d+V::Y*1.8,[0.77,0.85,3.6],yaw,Adobe.name());
                obstacles.push([d.x,d.z,0.51]);
                for y in [0.3,2.9,3.17]{props.panel(d+V::Y*y,[0.88,0.91,0.16],yaw,if y>3.{Tile}else{Lime}.name())}
            }
            let pillar=|i:usize|{
                let a=i as f32*PI/14.;
                base+axis*(a.cos()*1.9)+V::Y*(3.45+a.sin()*1.7)
            };
            for i in 0..14{
                props.rod(pillar(i),pillar(i+1),0.48,0.48,8,if i%2==0{Lime}else{Adobe}.name());
                props.orb(pillar(i),0.465,Adobe.name(),8,1.,1.);
            }
        }
        // Tufts of desert lilies at different depths frame the waterline.
        // Use the same pigments as the saddle and bind their leaves to wind.
        for (x,z,scale) in [(-2.51,0.87,1.05),(2.93,0.94,1.17),(-2.82,-2.36,0.82),
            (3.11,-2.45,0.86),(5.07,-2.82,1.),(-5.62,-2.11,1.),(9.26,-3.35,1.)]{
            for _ in 0..11{
                let p=Vec2::new(x+roll()*0.72-0.36,z+roll()*0.51-0.25);
                let root=v(p.x,ground(p)-0.055,p.y);
                let h=scale*(0.14+0.38*roll());
                let tip=root+h*(V::Y+0.55*radial(TAU*roll()));
                props.rod(root,tip,0.012,0.006,4,Palm.name());
                for j in 0..5{
                    let axis=radial(j as f32*2.4+x);
                    let side=V::Y.cross(axis);
                    let mid=root+(axis*0.25+V::Y*0.38)*h;
                    let end=mid+(axis*0.39+V::Y*roll()*0.51)*h;
                    let name=if j%2==0{Frond}else{Palm}.name();
                    props.face(&[root,mid-side*h*0.13,end,mid+side*h*0.13],name);
                    let lip=tip+h*(axis*0.11+V::Y*0.13);
                    props.face(&[tip,lip-side*h*0.072,lip+axis*0.095*h,lip+side*h*0.072],
                        if j%2==0{Scarf}else{Carpet}.name());
                }
                props.orb(tip+V::Y*h*0.11,h*0.068,Gilt.name(),5,1.4,0.9);
            }
        }
        let mut mesh=f.geo.mesh;
        for t in mesh.indices.chunks_exact_mut(3){t.swap(1,2)}
        let mut material=f.geo.material;
        for (name,part) in props.0 {
            let mat=*PAINT.iter().find(|m|m.name()==name).unwrap();
            let start=mesh.vertices.len() as u32;
            material.resize(material.len()+part.vertices.len(),mat);
            mesh.vertices.extend(part.vertices);
            mesh.indices.extend(part.indices.iter().map(|&i|i+start));
        }
        Self {mesh,material,obstacles}
    }
}
impl Default for Landscape {fn default()->Self {Self::new()}}
