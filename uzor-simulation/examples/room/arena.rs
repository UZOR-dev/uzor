//! Arena coordinates and movement. Positive depth on a plan points towards -Z.
use glam::{Vec2, Vec3};
use super::motor::{Motion, RUN, WALK};

pub const LEFT:u32=512;
pub const RIGHT:u32=1024;
pub const HOOK:u32=2048;
pub const PORTAL:u32=4096;
pub const HEIGHT:f32=21.;

#[derive(Clone,Copy,Debug)]
pub struct Deck {
    pub x:f32,pub z:f32,pub w:f32,pub d:f32,pub h:f32,
    // A nonzero slope is the rise per metre along X or Z.
    pub slope:Vec2,
}
impl Deck {
    fn new(x:f32,z:f32,w:f32,d:f32,h:f32,sx:f32,sz:f32)->Self{
        Self{x,z,w,d,h,slope:Vec2::new(sx,sz)}
    }
    pub fn top(&self,x:f32,z:f32)->f32{
        let r=Vec2::new(x-self.x,z-self.z);
        (self.h+self.slope.dot(r)-self.slope.abs().dot(Vec2::new(self.w,self.d))).max(0.)
    }
    pub fn bank(&self)->bool{self.slope.x.abs()>0.99}
    fn contains(&self,x:f32,z:f32)->bool{
        (x-self.x).abs()<=self.w && (z-self.z).abs()<=self.d
    }
}
#[derive(Clone,Debug)]
pub struct Layout{
    pub w:f32,pub end:f32,pub decks:Vec<Deck>,
    cols:usize,tiles:Vec<Vec<u16>>,
}
impl Layout{
    fn config(level:usize)->(f32,f32,f32,f32){
        let (w,end,h,d)=[(13.,35.,2.8,0.),(16.,38.,3.2,2.),(14.,42.,4.,-2.),
            (19.,40.,3.8,3.),(16.,48.,4.5,-3.),(21.,52.,5.,1.)][level.min(5)];
        (w*2.,(end+3.)*2.5-3.,h,d)
    }
    pub fn bounds(level:usize)->(f32,f32){
        let (w,end,_,_)=Self::config(level);(w,end)
    }
    pub fn new(level:usize)->Self{
        let (w,end,h,offset)=Self::config(level);
        let mut decks=vec![];
        for side in [-1.,1.]{
            let z= -end*0.49+offset*side;
            let x=(w-2.7)*side;
            let d=end*0.21;
            decks.push(Deck::new(x,z,2.7,d,h,0.,0.));
            // Walkable stairs on the outside and a 45 degree surf face on the inside.
            for s in [-1.,1.] {
                decks.push(Deck::new(x,z+s*(d+3.8),2.7,3.8,h,0.,-s*h/7.6));
            }
            decks.push(Deck::new((w-5.4-h*0.5)*side,z,h*0.5,d,h,side,0.));
            let out=if side>0.{0.27}else{0.72};
            decks.push(Deck::new((w*0.46-1.)*side,-end*out,1.3,1.4,1.35,0.,0.));
            if level>=1{
                decks.push(Deck::new((w-1.6)*side,z-side*d*0.5,1.6,2.,h+2.25,0.,0.));
            }
            if level>=3{
                decks.push(Deck::new(side*3.1,-end*(if side>0.{0.76}else{0.19}),1.55,2.7,h-1.2,0.,0.));
            }
        }
        let x=if level%2==0{3.2}else{-3.2};
        decks.push(Deck::new(x,-end*0.49,1.7,2.,h+0.5,0.,0.));
        if level>=2{decks.push(Deck::new(-x,-end*0.56,1.4,1.9,h+1.8,0.,0.));}
        if level==5{decks.push(Deck::new(-x,-end*0.33,1.3,1.8,7.3,0.,0.));}
        // Alternate sight lines and approaches. Each island is solid down to
        // the lower floor. Long slopes approach from the player's side.
        let mut island=|x,z:f32,w,d,h|decks.push(Deck::new(x,-z,w,d,h,0.,0.));
        match level{
            0=>{
                island(-1.4,17.1,3.8,1.9,1.72);
                island(-3.9,21.7,1.7,1.4,2.4);
                island(1.9,26.8,2.65,1.3,1.15);
            }
            1=>{
                for (i,s) in [1.,-1.,1.].into_iter().enumerate(){
                    island(s*2.9,12.+i as f32*8.6,4.4,1.48,2.3+i as f32*0.68);
                }
                island(-7.3,29.,1.3,3.,4.7);
            }
            2=>{
                island(0.,20.,5.2,3.7,3.35);
                island(0.,20.,2.15,2.1,5.9);
                island(-1.8,30.,4.2,1.4,1.6);
                island(4.4,13.4,1.63,2.9,2.);
            }
            3=>{
                island(0.,15.,7.3,1.9,3.65);
                island(-4.,23.,1.3,4.,5.65);
                island(3.,28.,5.7,1.7,4.1);
                island(-8.1,11.9,2.,2.,1.5);
            }
            4=>{
                for i in 0..4{
                    let s=if i%2==0{1.}else{-1.};
                    island(s*2.,12.+i as f32*8.4,4.,2.,2.4+i as f32);
                    island(-s*7.5,12.+i as f32*8.4,1.4,2.6,4.8-i as f32);
                }
            }
            _=>{
                island(-3.5,14.,6.4,2.,4.5);
                island(3.,25.,6.6,3.,4.8);
                island(-2.,37.,8.,1.9,5.2);
                island(6.1,32.,1.5,3.4,2.2);
                island(-4.3,33.,1.7,2.,3.);
                island(0.,42.,2.,1.3,2.);
            }
        }
        let (x,z,h)=match level{0=>(-1.6,-15.2,1.72),1=>(3.6,-10.52,2.3),
            2=>(-2.1,-16.3,3.35),3=>(4.5,-13.1,3.65),4=>(2.9,-10.,2.4),_=>(-4.1,-12.,4.5)};
        decks.push(Deck::new(x,z+3.8,1.78,3.8,h,0.,-h/7.6));
        // Upper relay bridges and split approaches leave a through route at ground level.
        for j in 0..4{
            let z= -end*(0.39+j as f32*0.145);
            let dir=if (j+level)%2==0{1.}else{-1.};
            let x=(0.32+j as f32*0.075)*w*dir;
            let rise=4.2+j as f32*2.8+level as f32*0.39;
            decks.push(Deck::new(x,z,3.8,4.6,rise,0.,0.));
            decks.push(Deck::new(x+dir*4.9,z,1.3,3.6,rise*0.62,0.,0.));
            decks.push(Deck::new(x,z+7.6,2.,3.,rise*0.42,0.,-rise*0.42/6.));
            decks.push(Deck::new(-dir*w*0.28,z,3.4,2.1,2.2+1.6*j as f32,0.,0.));
            decks.push(Deck::new(dir*1.9,z-2.8,3.6,1.6,2.1+(j%2) as f32*0.9,0.,0.));
        }
        let cols=(w*2./8.)as usize+1;
        let mut map=Self{w,end,decks,cols,tiles:vec![Vec::new();cols*((end+3.)as usize/8+1)]};
        for (i,d) in map.decks.iter().enumerate(){
            let (left,top)=map.tile(d.x-d.w,d.z+d.d);
            let (right,bottom)=map.tile(d.x+d.w,d.z-d.d);
            for row in top..=bottom{for col in left..=right{
                map.tiles[row*cols+col].push(i as u16)
            }}
        }
        map
    }
    fn tile(&self,x:f32,z:f32)->(usize,usize){
        ((((x+self.w)/8.)as usize).min(self.cols-1),(((3.-z)/8.)as usize).min(self.tiles.len()/self.cols-1))
    }
    pub fn floor(&self,x:f32,z:f32)->f32{
        let (col,row)=self.tile(x,z);
        self.tiles[row*self.cols+col].iter().map(|&i|&self.decks[i as usize])
            .filter(|d|d.contains(x,z)).fold(0.,|y,d|y.max(d.top(x,z)))
    }
    pub fn inside(&self,p:Vec3)->bool{
        p.x.abs()<self.w && p.z<3. && p.z> -self.end && p.y>self.floor(p.x,p.z) && p.y<HEIGHT
    }
    pub fn ray(&self,eye:Vec3,dir:Vec3,range:f32)->Option<(Vec3,Vec3)>{
        let mut prev=eye;
        for i in 1..=(range/0.115) as i32{
            let p=eye+dir*(i as f32*0.115);
            if !self.inside(p){
                let n=if p.x.abs()>=self.w{-Vec3::X*p.x.signum()}
                  else if p.z<= -self.end{Vec3::Z}else if p.z>=3.{-Vec3::Z}
                  else if p.y>HEIGHT{-Vec3::Y}
                  else if p.y>=self.floor(p.x,p.z)-0.16{Vec3::Y}
                  else if self.floor(prev.x,p.z)<p.y{-Vec3::X*dir.x.signum()}
                  else{-Vec3::Z*dir.z.signum()};
                return Some((prev,n))
            }
            prev=p;
        }
        None
    }
    pub fn wall(&self,p:Vec3)->Vec3{
        for n in [Vec3::X,-Vec3::X,Vec3::Z,-Vec3::Z]{
            let q=p+n*0.43;
            if q.x.abs()>=self.w||q.z< -self.end||q.z>3.||self.floor(q.x,q.z)>p.y+0.7{return -n}
        }
        Vec3::ZERO
    }
    pub fn panels(&self)->[(f32,f32);2]{[(-self.end*0.14,0.),(-self.end*0.84,0.)]}
    pub fn socket(&self,p:Vec3,n:Vec3)->Option<Vec3>{
        if n.x.abs()<0.99||p.x.abs()<self.w-0.18{return None}
        let floor=self.floor(n.x* -self.w,p.z);
        if self.panels().iter().any(|(z,_)|(p.z-z).abs()<2.45)&&p.y>=floor&&p.y<floor+3.8{
            Some(Vec3::new(-n.x*(self.w-0.14),floor+1.26,p.z))
        }else{None}
    }
}
#[derive(Clone,Default)]
pub struct Acrobat{
    pub held:u32,pub air_used:bool,pub dash_used:bool,pub run:f32,pub surfing:bool,
    pub cooldown:f32,pub landing:f32,pub buffer:f32,pub normal:Vec3,pub ninja:bool,pub climb:bool,pub slide_buffer:f32,
}
impl Acrobat{
    pub fn advance(&mut self,layout:&Layout,m:&mut Motion,p:&mut Vec3,dt:f32,keys:u32,wish:Vec2,pull:Vec3,speed_bonus:f32){
        let dir=wish.normalize_or_zero();
        let edge=keys&!self.held;
        self.held=keys;
        m.flags=0;m.impact=Vec3::ZERO;
        self.cooldown=(self.cooldown-dt).max(0.);
        self.landing=(self.landing+dt).min(1.);
        m.dash=(m.dash-dt).max(0.);m.slide=(m.slide-dt).max(0.);
        if m.grounded{
            self.air_used=false;self.dash_used=false;self.run=0.;self.buffer=0.135;
        }else{self.buffer=(self.buffer-dt).max(0.);}
        let base=if keys&64!=0{WALK}else{RUN*speed_bonus};
        let floor=layout.floor(p.x,p.z);
        let bank=layout.decks.iter().find(|d|d.bank()&&d.contains(p.x,p.z)&&(d.top(p.x,p.z)-floor).abs()<0.05);
        self.surfing=bank.is_some() && (m.grounded||p.y<floor+0.22)&&keys&256!=0;
        let normal=layout.wall(*p+Vec3::Y*0.26);
        self.normal=normal;
        let wall=Vec2::new(normal.x,normal.z);
        let tangent=m.velocity-wall*wall.dot(m.velocity);
        let touching=normal!=Vec3::ZERO&&!m.grounded&&self.cooldown==0.;
        let against=touching&&self.run<1.45;
        self.climb=touching&&self.ninja&&dir.dot(wall)< -0.55&&keys&1!=0;
        m.wall=0.;
        if self.climb{
            m.wall=if normal.x!=0.{-normal.x}else{normal.z};
            m.vy=5.75;
        }else if against&&tangent.length()>2.2&&keys&15!=0{
            if self.run==0.{m.flags|=4096;}
            self.run+=dt;
            m.wall=if normal.x!=0.{-normal.x}else{normal.z};
            m.velocity=tangent.normalize_or_zero()*tangent.length().max(8.9);
            m.vy=m.vy.max(-0.88);
        }
        self.slide_buffer=(self.slide_buffer-dt).max(0.);
        if edge&256!=0{self.slide_buffer=0.19}
        if self.slide_buffer>0.&&m.grounded&&keys&64==0&&(dir!=Vec2::ZERO||m.velocity.length()>=2.6){
            self.slide_buffer=0.;
            let heading=if m.velocity.length()<2.6{dir}else{m.velocity.normalize_or_zero()};
            m.slide=0.78;m.flags|=16;
            m.velocity=heading*(m.velocity.length()*1.11).max(8.35);
        }else if edge&256!=0&&against&&!self.dash_used{
                self.slide_buffer=0.;
                self.dash_used=true;m.flags|=64;m.dash=0.38;
                let axis=if tangent.length()>0.5{tangent.normalize()}else{wall};
                m.velocity=axis*14.8+wall*1.35;m.vy=m.vy.max(1.7);self.cooldown=0.19;
        }
        if self.surfing{
            m.slide=m.slide.max(0.09);
            m.velocity-=bank.unwrap().slope*dt*14.;
        }
        let down=keys&256!=0||m.slide>0.;
        m.crouch+=((if down{1.}else{0.})-m.crouch)*(dt*21.).min(1.);
        if edge&128!=0&&(against||self.climb){
            m.vy=8.1;m.velocity=tangent+wall*8.6;m.kicks+=1;m.flags|=8192;
            self.cooldown=0.23;self.run=0.;m.wall=0.;self.buffer=0.;
        }else if keys&128!=0&&self.buffer>0.{
            m.chain=if self.landing<0.21{m.chain+1}else{1};
            if m.slide>0.{
                m.velocity=(m.velocity.normalize_or_zero()*0.72+dir*0.28).normalize_or_zero()*13.8;
                m.slide=0.;m.flags|=64;m.dash=0.45;
            }else if m.chain>1{
                m.velocity=(m.velocity+dir*1.06).clamp_length_max(12.4);
            }
            m.vy=7.6;m.flags|=32;m.grounded=false;self.buffer=0.;
        }else if edge&128!=0&&!self.air_used{
            self.air_used=true;m.vy=7.2;m.velocity+=dir*1.8;m.flags|=32;
        }
        if m.slide==0.&&m.dash==0.{
            if m.grounded{
                m.velocity+=(dir*base-m.velocity).clamp_length_max(dt*if dir==Vec2::ZERO{43.}else{29.});
            }else{
                let add=(base-m.velocity.dot(dir)).clamp(0.,13.*dt);
                m.velocity+=dir*add;
            }
        }else{
            m.velocity*=1.-dt*0.49;
            m.velocity+=dir*dt*3.;
        }
        if pull.length_squared()>0.{
            m.velocity+=Vec2::new(pull.x,pull.z)*dt;
            m.vy+=pull.y*dt;
            if m.vy>0.1{m.grounded=false}
        }
        m.velocity=m.velocity.clamp_length_max(20.);
        let clamp=|x:f32,z:f32|layout.floor(x,z)<=p.y+0.24;
        let x=(p.x+m.velocity.x*dt).clamp(-layout.w+0.28,layout.w-0.28);
        let z=(p.z+m.velocity.y*dt).clamp(-layout.end+0.25,2.72);
        let nx=if clamp(x,p.z){x}else{p.x};
        let nz=if clamp(nx,z){z}else{p.z};
        if nx!=x||x.abs()>=layout.w-0.28{m.impact.x= -m.velocity.x;m.velocity.x=0.;m.flags|=4;}
        if nz!=z||z>=2.72||z<= -layout.end+0.25{m.impact.z= -m.velocity.y;m.velocity.y=0.;m.flags|=4;}
        p.x=nx;p.z=nz;
        let ground=layout.floor(nx,nz);
        if m.grounded&&p.y-ground>0.2{m.grounded=false}
        if !m.grounded{
            m.vy=(m.vy-dt*if m.wall!=0.{2.4}else{20.5}).clamp(-26.,17.);
            p.y+=m.vy*dt;
            if p.y>=HEIGHT-1.86{p.y=HEIGHT-1.86;m.vy=m.vy.min(0.)}
        }
        if m.grounded||p.y<=ground{
            if !m.grounded{self.landing=0.;m.impact.y= -m.vy;m.flags|=1;}
            p.y=ground;m.vy=0.;m.grounded=true;
        }
        m.height=p.y;
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn banks_are_grounded_slides_while_wall_contacts_enable_dash_and_kick(){
        for n in 0..6{
            let map=Layout::new(n);
            let d=map.decks.iter().find(|d|d.bank()).unwrap();
            let mut a=Acrobat::default();
            let mut m=Motion::new();
            let mut p=Vec3::new(d.x,map.floor(d.x,d.z),d.z);
            a.advance(&map,&mut m,&mut p,1./120.,256,Vec2::Y,Vec3::ZERO,1.);
            assert!(a.surfing&&m.slide>0.&&m.wall==0.);
            let mut p=Vec3::new(map.w-0.31,9.,-map.end*0.52);
            m.grounded=false;m.velocity=Vec2::new(0.,-7.);
            a.advance(&map,&mut m,&mut p,1./120.,1,-Vec2::Y,Vec3::ZERO,1.);
            assert!(m.wall!=0.&&!a.surfing);
            let (mut another,mut dash,mut q)=(a.clone(),m.clone(),p);
            another.advance(&map,&mut dash,&mut q,1./120.,257,-Vec2::Y,Vec3::ZERO,1.);
            assert!(dash.dash>0.&&dash.velocity.length()>13.);
            a.advance(&map,&mut m,&mut p,1./120.,129,-Vec2::Y,Vec3::ZERO,1.);
            assert!(m.kicks==1&&m.velocity.x< -6.);
        }
    }
    #[test]
    fn first_stride_slides_and_only_the_ninja_climbs(){
        let map=Layout::new(0);
        let mut a=Acrobat::default();
        let mut m=Motion::new();
        let mut p=Vec3::ZERO;
        a.advance(&map,&mut m,&mut p,1./120.,257,-Vec2::Y,Vec3::ZERO,1.);
        assert!(m.slide>0.&&m.velocity.length()>8.);
        for ninja in [false,true]{
            let mut a=Acrobat{ninja,..Acrobat::default()};
            let mut p=Vec3::new(map.w-0.31,5.,-2.);
            let mut m=Motion::new();m.grounded=false;
            for _ in 0..90{a.advance(&map,&mut m,&mut p,1./120.,1,Vec2::X,Vec3::ZERO,1.);}
            assert_eq!(p.y>8.,ninja);
        }
    }
    #[test]
    fn spatial_index_matches_all_decks(){
        for n in 0..6{
            let map=Layout::new(n);
            for j in 0..142{for i in -42..43{
                let (x,z)=(i as f32+0.18,2.6-j as f32);
                let full=map.decks.iter().filter(|d|d.contains(x,z)).fold(0f32,|h,d|h.max(d.top(x,z)));
                assert_eq!(full,map.floor(x,z));
            }}
        }
    }
    #[test]
    fn double_jump_needs_a_second_press_and_landing_rearms_it(){
        let map=Layout::new(0);
        let mut a=Acrobat::default();
        let mut p=Vec3::ZERO;
        let mut m=Motion::new();
        for key in [128,128,0,128,0,128]{
            a.advance(&map,&mut m,&mut p,1./120.,key,Vec2::ZERO,Vec3::ZERO,1.);
        }
        assert!(a.air_used&&m.vy>5.&&m.flags&32==0);
        for _ in 0..160{a.advance(&map,&mut m,&mut p,1./120.,0,Vec2::ZERO,Vec3::ZERO,1.);}
        assert!(m.grounded&&!a.air_used);
        assert_eq!(p.y,0.);
    }
}
