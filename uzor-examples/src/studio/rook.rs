//! Rook, an aviator. The mask, muzzle, ears and goggles have independent
//! surfaces. Both actors consume the same rig units and world axes.
use super::*;

const COAL:V=V(44.,26.,37.);
const FUR:V=V(239.,102.,37.);
const BISCUIT:V=V(255.,227.,170.);
const BRASS:V=V(246.,170.,68.);
const LEATHER:V=V(74.,34.,32.);
const SAGE:V=V(47.,108.,108.);

fn plane(x:f32,y:f32)->V{
    let dx=x/(1.018-0.182*y);
    let z=0.81*(1.-dx*dx-((y-0.06)/0.902).powi(2)).max(0.).sqrt();
    V(x,y,z+0.168*(-(x/0.445).powi(2)-((y+0.34)/0.315).powi(2)).exp())
}
fn mixband(t:f32)->f32{
    let a=t.clamp(0.,1.);a*a*(3.-2.*a)
}

impl Mesh{
    pub(super) fn rook(&mut self){
        let r=self.r;
        self.head=true;
        self.grid(144,78,0.101,|u,v|{
            let (a,b)=((u-0.5)*TAU).sin_cos();
            let y=0.06-0.902*(PI*v).cos();
            let x=(1.018-0.182*y)*(PI*v).sin()*a;
            let mut p=if b>=0.{plane(x,y)}else{V(x,y,0.8*b*(PI*v).sin())};
            let t=x.abs();
            let strand=0.026*(x*101.+y*49.+(y*25.).sin()).sin();
            let mut c=FUR.mix(BRASS,0.24*(a*5.).cos());
            if b>0.{
                let band=0.315+y*0.239+0.024*(y*12.).cos();
                let mask=(t-band).abs()-0.167+0.035*y+strand*0.32;
                c=c.mix(COAL,mixband(-mask*37.)*mixband((0.242-y)*18.)*0.93);
                let cheek=t-(0.696+y*0.46+strand);
                c=c.mix(BISCUIT,mixband(cheek*25.)*mixband((0.19-y)*12.));
                c=c.mix(BISCUIT,mixband((0.59-(t*0.81).hypot(y+0.583)+strand*0.34)*27.));
                c=c.mix(BISCUIT,mixband((0.108-t+y*0.24)*34.)*mixband((0.475-y)*13.));
            }
            p.1-=r.lips[0]*0.05*mixband((-y-0.46)*4.);
            (p,c*(0.99+0.023*(117.*x+41.*y).sin()))
        });
        for f in [-1.,1.]{
            self.ear(f);
            self.rook_eye(f);
            for k in 0..3{
                let u=k as f32;
                let tip=V(f*(1.15-0.071*u),-0.13-0.182*u,0.142);
                let root=V(f*0.724,-0.026-0.125*u,0.364);
                self.lock([root,root+X*(f*0.191),tip+V(-f*0.143,0.04,0.055),tip],0.108,
                    if k==0{FUR}else{BISCUIT},f+u);
                self.line([V(0.51*f,-0.307-u*0.054,0.667),V(0.674*f,-0.23-u*0.085,0.713),
                    V(0.868*f,-0.21-u*0.097,0.731),V((0.962-u*0.021)*f,-0.21-u*0.125,0.694)],0.006,0.001,LEATHER,-1.);
            }
            self.goggle(f);
        }
        self.line([V(-0.184,0.697,0.691),V(-0.064,0.723,0.829),V(0.064,0.723,0.829),V(0.184,0.697,0.691)],0.039,0.039,BRASS,0.52);
        let [jaw,round,wide]=r.lips;
        let width=(0.184+0.056*r.smile+0.056*wide-0.076*round).max(0.08);
        let lip=|t:f32,v:f32|{
            let a=(1.-t*t).max(0.);
            let y=-0.415+0.054*t*t*r.smile-0.032*(1.-(t.abs()*1.8).min(1.))+0.029*t*r.accent[1]
                +jaw*0.037-v*(0.019+jaw*0.209)*a.sqrt();
            plane(t*width,y)+Z*0.02
        };
        self.grid(54,27,-1.,|u,v|{
            let t=u*2.-1.;
            let color=if jaw>0.25&&v<0.17&&t.abs()<0.79{BISCUIT}
                else if v>0.49+t*t*0.57&&jaw>0.16{V(254.,111.,112.)}else{COAL};
            (lip(t,v),color)
        });
        self.grid(30,18,0.37,|u,v|{
            let (a,b)=(u*TAU).sin_cos();
            let (s,c)=((v-0.5)*PI).sin_cos();
            (V(0.128*a*c*(1.+s*0.37),-0.266+0.083*s,0.975+0.086*b*c),COAL)
        });
        self.oval(V(-0.033,-0.237,1.055),V(0.037,0.011,0.007),BISCUIT,-1.);
        self.rod(V(0.,-0.329,0.972),lip(0.,0.),0.013,COAL);
        self.head=false;
        self.flight_jacket();
        if r.body.is_none()&&r.lift>0.03{
            let w=V(1.04+0.117*(r.age*13.).sin(),-2.95+2.67*r.lift,0.881);
            self.line([V(0.837,-2.14,0.176),V(1.38,-2.56,0.354),w-Y*0.825,w],0.317,0.206,SAGE,0.14);
            self.oval(w,V(0.238,0.154,0.247),BRASS,0.29);
            self.oval(w+Y*0.24,V(0.243,0.318,0.181),COAL,0.08);
            self.oval(w+Y*0.209+Z*0.165,V(0.128,0.102,0.027),V(223.,99.,82.),0.02);
            for j in 0..3{
                let t=j as f32-1.;
                let up=match r.hand{2=>j<2,3=>j==0,_=>true};
                let q=w+V(t*0.157,0.396+if up{0.078}else{0.}-0.04*t.abs(),0.067);
                self.oval(q,V(0.091,if up{0.149}else{0.088},0.099),COAL,0.08);
                self.oval(q+Z*0.092,V(0.049,0.052,0.016),V(242.,135.,107.),0.04);
            }
        }
    }
    fn ear(&mut self,f:f32){
        let r=self.r;
        let bob=r.follow[1]+r.follow[0]*f*0.52+r.brow*0.106+r.smile*0.052+r.breath*0.023;
        for (z,k,c) in [(-0.016,1.,BISCUIT),(0.014,0.83,FUR),(0.039,0.69,LEATHER),(0.061,0.48,V(232.,114.,98.))]{
            self.grid(31,26,0.065,|u,v|{
                let (s,t)=(u*TAU).sin_cos();
                let y=(v-0.39)*k;
                let taper=(1.-v).powf(0.61);
                let x=(0.735+0.228*y+0.42*s*k*taper)*f;
                (V(x,0.695+y*(0.987+bob),-0.172+0.24*t*taper+z),c)
            });
        }
    }
    fn rook_eye(&mut self,f:f32){
        let r=self.r;
        let lift=r.brow+f*0.23*r.accent[0];
        let open=((1.-r.blink[usize::from(f>0.)])*(1.-r.accent[2]*0.291)).clamp(0.,1.12);
        let surface=|t:f32,v:f32,open:f32|{
            let arch=(1.-t*t).max(0.).sqrt();
            let y=0.024+0.024*t+0.062*(1.-open)*arch+open*arch*(v*(0.312+0.04*lift)-0.176);
            plane(f*(0.354+0.208*t),y)+Z*(0.017+0.133*arch*open*v*(1.-v))
        };
        let eye=|t,v|surface(t,v,open);
        // Roll the two lids over the globe. Without these surfaces a
        // full blink exposes the dark fur mask and loses the lash line.
        if open<0.992{
            for edge in [0.,1.]{
                self.grid(42,9,0.038,|u,v|{
                    let t=2.*u-1.;
                    let a=eye(t,edge);
                    let b=surface(t,edge,1.);
                    let y=a.1*(1.-v)+b.1*v;
                    let arc=(1.-t*t).max(0.).sqrt();
                    let p=plane(a.0,y)+Z*(0.018+0.017*(PI*v).sin()*arc*(1.-open));
                    let fur=FUR.mix(BISCUIT,(0.28+0.33*(1.-edge)+0.13*(PI*v).sin())*arc);
                    (p,fur.mix(LEATHER,0.4*mixband((v-0.64)*3.)+0.16*t*t))
                });
            }
        }
        self.grid(62,42,-1.,|u,v|{
            let t=2.*u-1.;
            let p=eye(t,v);
            let x=(p.0-0.345*f-r.look[0]*0.077)/0.151;
            let y=(p.1-0.018-r.look[1]*0.061)/0.174;
            let d=x*x+y*y;
            let mut c=if d>1.{BISCUIT.mix(V(255.,255.,244.),0.66)}else if d>0.84||d<0.372{COAL}
                else{V(17.,62.,72.).mix(V(68.,238.,179.),(-y+0.21).clamp(0.,1.))};
            if (x+0.27).powi(2)+(y-0.44).powi(2)<0.06||(x-0.452).powi(2)+(y+0.325).powi(2)<0.016{
                c=V(255.,255.,255.);
            }
            (p,c)
        });
        self.grid(44,4,-1.,|u,v|{
            let t=u*2.-1.;
            (eye(t,1.)+Y*((v-0.32)*(0.039-0.021*t*t))+Z*0.012,COAL)
        });
        self.grid(40,5,0.075,|u,v|{
            let y=0.164+0.183*lift+u*(0.155-0.193*lift)+0.077*(PI*u).sin();
            (plane((0.143+u*0.425)*f,y+(v-0.41)*(0.102*(PI*u).sin()+0.017))+Z*0.033,BISCUIT)
        });
    }
    fn goggle(&mut self,f:f32){
        let center=V(0.37*f,0.714,0.528);
        let at=|x,y,z|center+rot(V(x,y,z),f*0.273,0.594,-f*0.145);
        for (rad,w,z,col) in [(0.313,0.068,-0.065,LEATHER),(0.305,0.031,0.011,BRASS),(0.269,0.024,0.021,COAL)]{
            self.grid(44,11,0.73,|u,v|{
                let (s,c)=(u*TAU).sin_cos();
                let (a,b)=(v*TAU).sin_cos();
                (at(s*(rad+a*w),c*(rad+a*w),z+b*w),col)
            });
        }
        self.grid(48,24,0.25,|u,v|{
            let (s,c)=(u*TAU).sin_cos();
            let y=c*v;
            let q=(0.18+y+0.35*s*v).abs();
            let base=V(23.,37.,60.).mix(V(60.,167.,175.),(0.6*y+0.55).clamp(0.,1.));
            let ink=if q<0.037||(0.11.. 0.27).contains(&q)&&y>0.1{base+V(122.,92.,49.)}else{base};
            (at(s*0.257*v,y*0.257,0.028+0.071*(1.-v*v)),ink)
        });
        for i in 0..8{
            let (s,c)=(i as f32*TAU/8.).sin_cos();
            self.oval(at(s*0.306,c*0.306,0.041),V(0.017,0.017,0.017),BISCUIT,0.4);
        }
        self.line([at(f*0.313,0.,-0.052),V(f*0.882,0.629,0.425),V(f*1.04,0.349,-0.01),V(f*0.766,0.27,-0.533)],0.082,0.101,LEATHER,0.07);
    }
    fn flight_jacket(&mut self){
        let t=self.r.time;
        if self.r.body.is_some(){
            self.oval(V(0.,-2.99,-0.096),V(0.82,1.08,0.491),SAGE,0.10);
            self.rod(V(0.,-2.49,0.428),V(0.,-3.54,0.442),0.025,BRASS);
        }
        self.oval(V(0.,-1.77,-0.097),V(0.88,1.006,0.554),SAGE,0.087);
        for f in [-1.,1.]{
            if self.r.body.is_none(){self.oval(V(0.837*f,-2.133,-0.061),V(0.38,0.933,0.418),V(37.,78.,88.),0.1);}
            self.line([V(0.163*f,-0.876,-0.087),V(f*1.04,-0.963,0.067),V(0.56*f,-1.27,0.49),V(0.186*f,-1.751,0.445)],0.23,0.135,LEATHER,0.12);
            self.line([V(0.233*f,-0.846,-0.041),V(f*1.13,-0.914,0.08),V(0.63*f,-1.227,0.59),V(0.226*f,-1.742,0.547)],0.12,0.057,BISCUIT,0.02);
            self.rod(V(0.594*f,-1.33,0.396),V(f*0.58,-2.497,0.393),0.074,LEATHER);
            self.oval(V(0.584*f,-1.604,0.467),V(0.086,0.062,0.025),BRASS,0.63);
        }
        for j in 0..3{
            let u=j as f32;
            self.oval(V(0.,-0.779-u*0.122,0.),V(0.641+0.061*u,0.181,0.534+0.044*u),V(201.-21.*u,44.,41.),0.094);
        }
        self.oval(V(-0.209,-1.017,0.583),V(0.191,0.153,0.151),V(214.,48.,29.),0.128);
        let swing=self.r.follow[0];
        self.grid(12,48,0.09,|u,v|{
            let x=-0.291-0.581*v+0.194*(u-0.5)+swing*v*v+0.058*(t*3.+v*7.).sin()*v;
            let y=-1.05-0.714*v-(u-0.5)*0.143;
            (V(x,y,0.676+0.058*(v*8.+t*0.75).sin()+0.023*(u*5.).sin()),if (0.8.. 0.89).contains(&v){BRASS}else{V(197.,46.,26.)})
        });
        self.rod(V(0.,-1.233,0.492),V(0.,-2.69,0.484),0.022,BRASS);
        for (r,z,c) in [(0.148,0.498,LEATHER),(0.119,0.533,BRASS),(0.095,0.552,COAL)]{
            self.oval(V(0.22,-1.503,z),V(r,r,0.027),c,0.23);
        }
        for i in 0..4{
            let (s,c)=(i as f32*PI*0.5).sin_cos();
            self.rod(V(0.22,-1.503,0.581),V(0.22+0.084*s,-1.503+0.084*c,0.581),0.012,BRASS);
        }
    }
}
