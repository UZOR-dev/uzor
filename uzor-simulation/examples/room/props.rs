//! Loose room objects. Gravity and contacts use the same metre scale as the avatar.
use glam::Vec3;
use super::ITEMS;

pub const COUNT:usize=13+27*4;
pub fn shelf(i:usize)->Option<(Vec3,Vec3,u32)>{
    if !(13..COUNT).contains(&i){return None;}
    let (row,n)=((i-13)/27,(i-13)%27);
    if row==2&&(5..15).contains(&n)||row==1&&(14..24).contains(&n){return None;}
    let h=0.28+((n*3+row)%5)as f32*0.034;
    let color=[0xd5a85b,0x56968d,0xc86254,0x544979,0xe2c194,0x49405b,0xae4a3e][(n+row*2)%7];
    Some((Vec3::new(-4.13,[0.16,0.78,1.33,2.02][row]+h/2.,-1.73+n as f32*0.146),
        Vec3::new(0.451,h,0.121),color))
}
pub fn portable(id:usize)->bool{OBJECTS.contains(&id)||shelf(id).is_some()}
pub const OBJECTS:[usize;5]=[1,2,5,9,10];
#[derive(Clone,Copy,Default)]
pub struct Body{
    pub pos:Vec3,
    pub velocity:Vec3,
    pub yaw:f32,
    pub spin:f32,
    pub moved:bool,
    pub asleep:bool,
}
#[derive(Clone)]
pub struct Props{
    pub items:[Body;COUNT],
    pub punch:f32,
    pub held:Option<usize>,
    pub cleaner:f32,
    pub rear:bool,
}
impl Default for Props{
    fn default()->Self{
        Self{items:std::array::from_fn(|i|Body{
            pos:ITEMS.get(i).map(|p|Vec3::from_array(*p)).or_else(||shelf(i).map(|a|a.0)).unwrap_or_default(),
            ..Body::default()
        }),punch:0.,held:None,cleaner:0.,rear:false}
    }
}
pub fn support(x:f32,z:f32)->f32{
    if (0.79..=2.61).contains(&x)&&(-0.15..=1.09).contains(&z){0.601}
    else if (-2.52..=0.76).contains(&x)&&z< -2.18{0.894}
    else if x< -3.76&&(-1.91..=2.38).contains(&z){1.334}
    else if x>0.8&&x<3.12&&z< -2.51{1.323}
    else if (-2.86..=-0.2).contains(&x)&&z>2.63{0.85}
    else{0.044}
}
impl Props{
    pub fn take(&mut self,i:usize,x:f32,z:f32)->bool{
        if self.held.is_some()||!portable(i){return false;}
        let b=&mut self.items[i];
        if (b.pos.x-x).hypot(b.pos.z-z)>2.58{return false;}
        self.held=Some(i);b.moved=true;b.asleep=false;
        true
    }
    pub fn release(&mut self,origin:Vec3,dir:Vec3,thrown:bool){
        if let Some(i)=self.held.take(){
            let b=&mut self.items[i];
            b.pos=origin+dir*0.52;
            b.velocity=if thrown{dir*6.2+Vec3::Y*1.72}else{dir*0.64};
            b.spin=if thrown{7.3}else{0.};
        }
    }
    pub fn tick(&mut self,dt:f32){
        self.cleaner=(self.cleaner-dt).max(0.);
        self.punch=if self.punch<=dt+f32::EPSILON{0.}else{self.punch-dt};
        for (i,b) in self.items.iter_mut().enumerate(){
            if !b.moved||b.asleep||self.held==Some(i){continue;}
            let radius=match i{2=>0.318,9=>0.293,10=>0.134,5=>0.045,13.. =>0.067,_=>0.037};
            b.velocity.y-=16.4*dt;b.pos+=b.velocity*dt;
            b.yaw+=b.spin*dt;
            for (p,v,limit) in [(&mut b.pos.x,&mut b.velocity.x,4.23),(&mut b.pos.z,&mut b.velocity.z,3.28)]{
                if p.abs()>limit{*v*= -0.46;*p=p.clamp(-limit,limit);}
            }
            if b.pos.y>3.18{b.pos.y=3.18;b.velocity.y= -b.velocity.y.abs()*0.32;}
            let floor=support(b.pos.x,b.pos.z)+radius;
            if b.pos.y<=floor{
                b.pos.y=floor;
                b.velocity.y=if b.velocity.y< -1.6{-b.velocity.y*0.3}else{0.};
                b.velocity*=0.86;b.spin*=0.82;
                if b.velocity.length()<0.075{b.asleep=true;b.velocity=Vec3::ZERO;}
            }
        }
    }
}
#[cfg(test)]
mod tests{
    #[test]
    fn tossed_book_settles_and_the_previous_room_is_clean(){
        let mut r=super::super::Room::default();
        r.action(18,1);
        assert_eq!(r.props.held,Some(1));
        r.action(19,1);
        for _ in 0..400{r.advance(1./120.,0,0.,0.);}
        assert!(r.props.items[1].asleep);
        assert!(r.props.items[1].pos.y>=0.08);
        r.enter(1);r.action(16,0);
        assert!(!r.props.items[1].moved&&r.props.cleaner>0.);
    }
}
