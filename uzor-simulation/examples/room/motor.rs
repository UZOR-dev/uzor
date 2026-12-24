//! Arcade locomotion in metres. Platforms and beams are the common
//! collision and rendering input. Forward travel is negative world Z.
use glam::Vec2;

pub const WALK:f32=3.45;
pub const RUN:f32=6.9;
pub const SLIDE_ENTRY:f32=5.75;
pub const END_ZONE:f32=1.1;

#[derive(Clone,Copy)]
pub struct Pad{pub a:f32,pub b:f32,pub x:f32,pub half:f32}
const fn p(a:f32,b:f32,x:f32,half:f32)->Pad{Pad{a,b,x,half}}
pub struct Route{
    pub pads:&'static[Pad],
    pub bars:&'static[f32],
    pub gaps:&'static[usize],
}
impl Route{
    pub fn end(&self)->f32{self.pads.last().unwrap().b}
    pub fn furniture(&self,d:f32)->bool{
        self.pads.windows(2).enumerate().any(|(i,p)|d>p[0].b&&d<p[1].a&&!self.gaps.contains(&i))
    }
    fn surface(&self,d:f32)->f32{
        if self.furniture(d){return 0.52;}
        if self.pads.iter().any(|pad| d>=pad.a-0.09&&d<=pad.b+0.09){0.}else{-12.}
    }
    fn low(&self,d:f32)->bool{self.bars.iter().any(|n|(n-d).abs()<0.78)}
}
pub const ROUTES:[Route;6]=[
    Route{
        pads:&[p(-3.00,9.00,0.,3.55),p(11.00,28.00,0.,3.55),p(30.20,42.00,0.,3.55),p(47.55,58.00,0.,3.55),p(59.94,70.00,0.,3.55)],
        bars:&[20.00],gaps:&[2],
    },
    Route{
        pads:&[p(-3.00,10.00,0.,3.55),p(12.40,25.00,0.,3.55),p(31.00,45.00,0.,3.55),p(47.50,58.00,0.,3.55),p(60.00,70.00,0.,3.55),p(75.78,87.00,0.,3.55)],
        bars:&[18.00,39.00,66.55],gaps:&[1,4],
    },
    Route{
        pads:&[p(-3.00,10.00,0.,3.55),p(12.10,19.00,0.,3.55),p(21.20,32.00,0.,3.55),p(37.85,52.00,0.,3.55),p(54.44,66.00,0.,3.55),p(71.94,84.00,0.,3.55),p(86.50,98.00,0.,3.55)],
        bars:&[6.62,28.46,46.00,62.50,91.40],gaps:&[2,4],
    },
    Route{
        pads:&[p(-3.00,11.00,0.,3.55),p(13.55,25.00,0.,3.55),p(30.90,53.00,0.,3.55),p(62.05,76.00,0.,3.55),p(78.31,89.00,0.,3.55),p(95.00,104.00,0.,3.55),p(106.24,117.00,0.,3.55)],
        bars:&[7.60,21.60,70.00,85.40,110.60],gaps:&[1,2,4],
    },
    Route{
        pads:&[p(-3.00,10.00,0.,3.55),p(12.22,19.00,0.,3.55),p(21.32,31.00,0.,3.55),p(37.01,59.00,0.,3.55),p(68.12,82.00,0.,3.55),p(87.96,110.00,0.,3.55),p(119.27,131.00,0.,3.55),p(133.46,144.00,0.,3.55)],
        bars:&[6.44,27.56,78.54,127.50,140.50],gaps:&[2,3,4,5],
    },
    Route{
        pads:&[p(-3.00,11.00,0.,3.55),p(16.90,27.00,0.,3.55),p(29.30,36.00,0.,3.55),p(38.17,60.00,0.,3.55),p(69.36,81.00,0.,3.55),p(87.09,98.00,0.,3.55),p(100.50,111.00,0.,3.55),p(117.04,140.00,0.,3.55),p(149.41,161.00,0.,3.55),p(167.12,180.00,0.,3.55)],
        bars:&[7.60,23.50,77.70,94.77,107.55,157.50,174.50],gaps:&[0,3,4,6,7,8],
    },
];

#[derive(Default,Clone)]
pub struct Motion{
    pub velocity:Vec2,
    pub height:f32,
    pub crouch:f32,
    pub vy:f32,
    pub slide:f32,
    pub dash:f32,
    pub chain:u32,
    pub grounded:bool,
    pub impact:glam::Vec3,
    pub wall:f32,
    pub kicks:u32,
    latched:f32,
    jump_was_down:bool,
    detached:bool,
    pub flags:u32,
    since_land:f32,
    ctrl:bool,
    slide_buffer:f32,
    grace:f32,
    airborne:bool,
    jump_wait:f32,
}

impl Motion{
    pub fn new()->Self{Self{grounded:true,since_land:1.,..Self::default()}}
    fn reset_speed(&mut self){self.velocity=Vec2::ZERO;self.slide=0.;self.chain=0;}
    pub fn tick(&mut self,dt:f32,input:u32,wish:Vec2,pos:&mut Vec2,route:Option<&Route>){
        self.flags=0;self.impact=glam::Vec3::ZERO;
        let dir=wish.normalize_or_zero();
        let sprint=input&64==0;
        let space=input&128!=0;
        let ctrl=input&256!=0;
        let mut speed=self.velocity.length();
        let low=|z:f32|route.is_some_and(|r|r.low(-z));
        self.dash=(self.dash-dt).max(0.);
        self.jump_wait=(self.jump_wait-dt).max(0.);
        self.since_land+=dt;
        if self.grounded{self.grace=0.065;}else{self.grace=(self.grace-dt).max(0.);}
        // Slide entry is an edge at speed. Holding Ctrl while stationary
        // never accelerates the player into a slide.
        self.slide_buffer=(self.slide_buffer-dt).max(0.);
        if ctrl&&!self.ctrl&&speed>=SLIDE_ENTRY&&self.slide==0.{
            self.slide_buffer=0.125;
        }
        if self.slide_buffer>0.&&self.grounded&&speed>=SLIDE_ENTRY&&self.slide<=0.{
            self.slide_buffer=0.;
            self.flags|=16;
            self.slide=0.72;
            self.velocity*=1.11;
        }
        self.ctrl=ctrl;
        self.slide=(self.slide-dt).max(0.);
        let gliding=self.slide>0.;
        let down=ctrl||gliding||low(pos.y);
        self.crouch+=((if down{1.}else{0.})-self.crouch)*(dt*21.).min(1.);
        // Contact is geometric. Pilots may release the jump key while
        // coasting along either wall, then tap it to kick across the shaft.
        let side=if route.is_some(){3.41}else{4.24};
        let on_wall=!self.grounded&&!self.detached&&pos.x.abs()>side-0.13
            &&self.vy<0.&&self.height>0.015&&self.velocity.y.abs()>2.2;
        self.wall=if on_wall{pos.x.signum()}else{0.};
        if on_wall{
            if self.latched==0.{self.flags|=4096;}
            self.latched+=dt;
            self.vy=self.vy.max(-1.06);
            if space&&!self.jump_was_down&&self.latched<0.95{
                self.velocity.x= -self.wall*4.82;
                self.velocity.y=self.velocity.y.signum()*self.velocity.y.abs().max(8.87);
                self.vy=7.26;self.detached=true;
                self.wall=0.;self.grace=0.;self.jump_wait=0.18;
                self.flags|=8192;self.kicks+=1;
            }
        }else{self.latched=0.;}
        self.jump_was_down=space;
        if space&&self.grace>0.&&self.jump_wait==0.&&!low(pos.y)&&(!ctrl||gliding){
            self.chain=if self.since_land<0.124 && self.airborne{self.chain+1}else{1};
            if gliding{
                let aim=(self.velocity.normalize_or_zero()*0.74+dir*0.26).normalize_or_zero();
                self.velocity=aim*11.85;
                self.slide=0.;
                self.dash=0.43;self.flags|=64;
            }else if self.chain>1&&dir!=Vec2::ZERO{
                self.velocity=(self.velocity.normalize_or_zero()+dir*0.19).normalize_or_zero()*(speed+0.91).min(9.75);
            }
            self.vy=6.72;self.flags|=32;
            self.jump_wait=0.18;
            self.airborne=true;
            self.grace=0.;
            self.grounded=false;
        }
        speed=self.velocity.length();
        if self.grounded{
            if self.since_land>0.13{self.chain=0;}
            if gliding{
                self.velocity=(self.velocity+dir*dt*4.4).normalize_or_zero()*(speed-1.75*dt).max(0.);
            }else{
                let goal=dir*if down{2.1}else if sprint{RUN}else{WALK};
                let acceleration=if down{14.}else if goal.dot(self.velocity)<=0.{23.}else if sprint{9.5}else{16.};
                if self.since_land>0.07||speed<goal.length(){
                    self.velocity+=(goal-self.velocity).clamp_length_max(acceleration*dt);
                }
            }
        }else if dir!=Vec2::ZERO{
            let target=if sprint{RUN}else{WALK};
            let add=(target-self.velocity.dot(dir)).clamp(0.,dt*9.5);
            self.velocity=(self.velocity+dir*add).clamp_length_max(speed.max(target));
        }
        let mut next=*pos+self.velocity*dt;
        if let Some(course)=route{
            if course.furniture(-next.y)&&!course.furniture(-pos.y)&&self.height<0.507{
                self.flags|=2;self.impact.z= -self.velocity.y;
                next.y=pos.y;self.velocity.y=0.;self.slide=0.;
            }
            if next.x.abs()>3.42{
                self.flags|=4;self.impact.x= -self.velocity.x;self.velocity.x=0.;
                next.x=next.x.clamp(-3.42,3.42);
            }
            if next.y< -course.end()+0.26||next.y>2.52{
                self.flags|=4;self.impact.z= -self.velocity.y;self.velocity.y=0.;
                next.y=next.y.clamp(-course.end()+0.26,2.52);
            }
            if low(next.y) && !low(pos.y) && (self.height>0.04||!gliding){
                self.impact=glam::Vec3::new(-self.velocity.x,0.,-self.velocity.y);self.flags|=2;
                next.y=pos.y;self.reset_speed();
            }
        }else{
            if !super::free(next.x,pos.y){self.flags|=4;self.impact.x= -self.velocity.x;next.x=pos.x;self.velocity.x=0.;}
            if !super::free(next.x,next.y){self.flags|=4;self.impact.z= -self.velocity.y;next.y=pos.y;self.velocity.y=0.;}
        }
        let floor=route.map_or(0.,|r|r.surface(-next.y));
        if self.height>floor+0.003{self.grounded=false;}
        if !self.grounded{
            let old=self.height;
            self.vy-=if self.wall!=0.{2.36*dt}else{20.5*dt};
            self.height+=self.vy*dt;
            if old>=floor-0.018 && self.vy<=0. && self.height<=floor{
                self.flags|=1;self.impact.y= -self.vy;
                self.height=floor;self.vy=0.;self.grounded=true;self.detached=false;self.wall=0.;self.since_land=0.;
            }
        }
        *pos=next;
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn run(n:usize,keys:u32,m:&mut Motion,p:&mut Vec2){
        for _ in 0..n{m.tick(1./120.,keys,Vec2::NEG_Y,p,Some(&ROUTES[0]));}
    }
    #[test]
    fn slide_checks_measured_speed_and_jump_preserves_impulse(){
        let mut m=Motion::new();let mut pos=Vec2::ZERO;
        run(64,64,&mut m,&mut pos);
        run(1,256,&mut m,&mut pos);
        assert!(m.slide==0.&&m.velocity.length()<=WALK);
        run(61,0,&mut m,&mut pos);
        run(1,256,&mut m,&mut pos);
        assert!(m.slide>0.);
        run(10,256|128,&mut m,&mut pos);
        assert!(m.dash>0.&&m.height>0.&&m.velocity.length()>11.);
    }
    #[test]
    fn holding_space_links_landings(){
        let mut m=Motion::new();let mut pos=Vec2::ZERO;
        run(89,0,&mut m,&mut pos);
        run(90,128,&mut m,&mut pos);
        assert_eq!(m.chain,2);
        assert!(m.velocity.length()>RUN);
    }
    #[test]
    fn six_corridors_accept_jump_slide_dash_and_wall_kick_inputs(){
        for (i,c) in ROUTES.iter().enumerate(){
            let mut m=Motion::new();let mut pos=Vec2::ZERO;
            let mut flags=0;
            for _ in 0..6000{
                let d=-pos.y;
                let mut jump=false;
                let mut slide=c.bars.iter().any(|n|d>n-1.83&&d<n+0.95);
                let mut aim=0.;
                for (j,pair)in c.pads.windows(2).enumerate(){
                    let b=pair[0].b;let width=pair[1].a-b;
                    if width>8.{
                        if d>b-15.&&d<b+3.65{aim=if j%2==0{3.65}else{-3.65};}
                        jump|=d>b-0.64&&d<b-0.32||d>b+3.53&&d<b+3.84;
                    }else if width>4.{
                        slide|=d>b-2.67&&d<b-0.48;
                        jump|=d>b-0.86&&d<b-0.46;
                    }else{
                        jump|=d>b-1.12&&d<b-0.74;
                    }
                }
                let keys=(if jump{128}else{0})|(if slide{256}else{0});
                let intent=Vec2::new(((aim-pos.x)*0.63).clamp(-0.49,0.49),-1.);
                m.tick(1./120.,keys,intent,&mut pos,Some(c));flags|=m.flags;
                assert!(m.height> -0.5,"route {i} missed at {pos:?}");
                if d>=c.end()-END_ZONE{break;}
            }
            assert!(-pos.y>=c.end()-END_ZONE,"route {i} stopped at {pos:?}");
            assert_eq!(flags&112,112);
            if i>=3{assert_ne!(flags&8192,0);}
        }
    }
    #[test]
    fn crouch_cannot_replace_a_running_slide(){
        let mut m=Motion::new();let mut pos=Vec2::ZERO;
        for _ in 0..520{m.tick(1./120.,256,Vec2::NEG_Y,&mut pos,Some(&ROUTES[2]));}
        assert!(-pos.y<6.4);
    }
}
