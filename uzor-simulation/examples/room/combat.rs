//! Fixed step combat, progression and tools. All distances are metres.
use glam::{Vec2, Vec3};
use std::cell::RefCell;
use super::{arena::{Acrobat, Layout, LEFT, RIGHT, PORTAL, HOOK}, motor::Motion};

pub const LOADOUT:[[u32;2];13]=[[0,4],[4,3],[1,0],[2,4],[3,1],[4,2],[4,1],[3,2],[1,4],[2,0],[0,3],[3,4],[12,14]];
pub const SHADES:[u32;13]=[0x459590,0xe1dfb6,0xe75776,0xe77931,0xb56fe7,0x4981e6,0xdaaa43,0x4fcfcf,0x91be53,0xab4242,0xe1b4c3,0x596687,0x272842];
const MAX_BULLETS:usize=264;
const MAX_ENEMIES:usize=72;
const ARMS:usize=16;
const SLOTS:usize=179;
const CURRENT:usize=SLOTS+8;
#[path="progress.rs"] mod progress;
use progress::*;
const STYLE:usize=246;
// Keep all v11 offsets stable. New weapon drops use IDs 16..=26.
pub fn drop_gun(kind:u32)->Option<u32>{
    match kind{2..=6=>Some(kind-2),16..=26=>Some(kind-11),_=>None}
}
fn grade(w:usize)->usize{if w<5{72+w}else{80+w-5}}
fn rank(i:usize)->usize{if i<40{16+i}else{91+i-40}}
pub fn melee(w:usize)->bool{matches!(w,4|14|15)}
// Base damage, seconds between attacks, muzzle velocity, pellet count, spread and penetration.
const WEAPONS:[(f32,f32,f32,usize,f32,i32);ARMS]=[
    (26.,0.24,47.,1,0.,0),(11.,0.085,41.,1,0.,0),(75.,0.83,22.,1,0.,0),
    (40.,0.39,30.,1,0.,1),(70.,0.39,0.,1,0.,0),(64.,0.49,62.,1,0.,2),
    (18.,0.57,42.,7,0.086,0),(9.,0.13,54.,3,0.048,0),(31.,0.51,30.,1,0.,0),
    (39.,0.44,53.,1,0.,0),(78.,0.57,35.,1,0.,3),(49.,0.61,23.,1,0.,0),
    (21.,0.29,35.,3,0.14,0),(110.,0.66,22.,1,0.,4),(85.,0.55,0.,1,0.,0),
    (137.,0.88,0.,1,0.,0)
];
const HEAD:u32=1;
const SLASH:u32=2;
const REFLECT:u32=4;
const SHATTER:u32=8;
const SLIDE:u32=16;
const AIR:u32=32;
const RUN:u32=64;
const LINK:u32=128;
const BLAST:u32=256;
const SWAP:u32=512;
const SUICIDE:u32=1024;
#[derive(Clone,Default)]
pub struct Style{
    total:u32,streak:u32,peak:u32,ttl:f32,last:u32,points:u32,
    motion:u32,swap:f32,last_model:Option<usize>,pub shatters:u32,
}
impl Style{
    fn age(&mut self,dt:f32){
        self.ttl=(self.ttl-dt).max(0.);
        self.swap=(self.swap-dt).max(0.);
        if self.ttl==0.&&self.streak!=0{self.lose_tempo()}
    }
    fn kill(&mut self,tags:u32){
        if tags&SUICIDE!=0{return}
        self.streak+=1;
        self.peak=self.peak.max(self.streak);
        self.ttl=3.2;
        self.last=tags|self.motion;
        self.points=40+5*(self.streak-1).min(12)+25*self.last.count_ones();
        if self.last&(REFLECT|SHATTER)!=0{self.points+=40}
        self.total+=self.points;
    }
}
#[derive(Clone)]
// 0 fighter, 1..3 hands, 3..8 wallets and XP, 8..12 stats, 12..16 draft and seed,
// 16..56 weapon ranks, 56..64 perks, 64..72 relics, 72..77 guns, 77..80 offers.
// 80..91 additional grades, 91..179 mods, 179..187 belts, 187..189 selection, 189 version.
pub struct Gear(pub [u32;GEAR_WORDS]);
impl Default for Gear{
    fn default()->Self{let mut p=Self([0;GEAR_WORDS]);p.0[2]=4;p.belts();p}
}
impl Gear{
    fn belts(&mut self){
        self.0[SLOTS..CURRENT].copy_from_slice(&[0,6,8,2,4,9,10,14]);
        self.0[CURRENT..190].copy_from_slice(&[0,0,1]);
        for hand in 0..2{let weapon=self.0[1+hand];self.equip(hand,weapon);}
    }
    fn equip(&mut self,hand:usize,weapon:u32){
        let start=SLOTS+hand*4;
        let old=self.0[CURRENT+hand] as usize;
        if let Some(i)=self.0[start..start+4].iter().position(|&w|w==weapon){
            self.0.swap(start+old,start+i);
        }else{self.0[start+old]=weapon}
        self.0[1+hand]=weapon;
    }
    fn select(&mut self,slot:usize){
        let hand=slot/4;
        self.0[CURRENT+hand]=(slot%4) as u32;
        self.0[1+hand]=self.0[SLOTS+slot];
    }
    fn hero(&self,id:u32)->f32{if self.0[0]==id{1.}else{0.}}
    pub fn vitality(&self)->f32{100.+self.0[8] as f32*12.+self.hero(1)*32.}
    fn bonus(&self,i:usize)->f32{self.0[56+i].min(10) as f32}
    fn relic(&self,i:usize)->f32{self.0[64+i] as f32}
    fn price(&self,i:usize)->u32{4+2*u32::from(i%8>1)+3*self.0[rank(i)]}
    fn perk(&self,w:usize,i:usize)->f32{self.0[rank(w*8+i)] as f32}
    fn buy(&mut self,i:usize)->bool{
        if i>=ARMS*8||self.0[rank(i)]>=Self::limit(i){return false}
        let price=self.price(i);
        if self.0[3]<price{return false}
        self.0[3]-=price;self.0[rank(i)]+=1;true
    }
    fn limit(i:usize)->u32{[20,18,8,8,3,10,10,7][i%8]}
    // Store all paid offers. Closing, reloading or changing rooms cannot reroll them.
    fn draw(&mut self,mut seed:u32)->bool{
        if self.0[4]==0||self.offer().0!=0{return false}
        let mut pool=[0u32;8];
        let mut count=0;
        for i in 0..8{
            if self.0[56+i]<10{pool[count]=i as u32;count+=1;}
        }
        if count<4{return false}
        self.0[4]-=1;self.0[12]+=1;self.0[13]=1;
        for (i,slot) in PAID.into_iter().enumerate(){
            seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let j=((seed>>8)as usize)%(count-i);
            self.0[slot]=pool[j];
            pool.swap(j,count-1-i);
        }
        true
    }
    fn redeem(&mut self,i:usize)->bool{
        if i>=4||self.offer().0!=4{return false}
        let index=56+self.0[PAID[i]] as usize;
        self.0[index]+=1;self.0[13]=0;self.0[77..80].fill(0);self.0[FOURTH]=0;true
    }
}
fn rarity(roll:u32)->u32{
    match roll%100{0..=29=>1,30..=53=>2,54..=71=>3,72..=84=>4,85..=92=>5,93..=97=>6,_=>7}
}
#[derive(Clone)]
pub struct Enemy{
    pub id:u32,pub kind:usize,pub p:Vec3,pub hp:f32,pub start:f32,pub radius:f32,pub boss:bool,
    pub chill:f32,pub fuse:f32,pub wait:f32,pub burn:f32,pub flash:f32,pub facing:f32,pub burst:f32,finish:u32,
}
impl Enemy{
    pub fn heavy(&self)->bool{self.radius>0.71}
    pub fn center(&self)->Vec3{self.p+Vec3::Y*self.radius*1.52}
}
#[derive(Clone)]
pub struct Shot{
    pub p:Vec3,pub v:Vec3,pub hostile:bool,pub life:f32,pub power:f32,pub arm:usize,
    tags:u32,pierce:i32,ricochet:i32,pub fire:f32,pub blast:f32,previous:u32,
}
#[derive(Clone)]
pub struct Drop{pub p:Vec3,pub kind:u32,pub value:u32,pub id:u32}
#[derive(Clone,Copy)]
pub struct Gate{pub p:Vec3,pub normal:Vec3}
#[derive(Clone,Copy)]
pub enum Cable{Anchor(Vec3),Target(u32),Pickup(u32)}
#[derive(Clone)]
pub struct Spark{pub p:Vec3,pub t:f32,pub col:u32,pub size:f32}
#[derive(Clone)]
pub struct Battle{
    pub scene:Layout,pub gear:Gear,pub style:Style,pub motion:Acrobat,pub level:usize,pub boss:u32,pub fall:f32,
    pub enemies:Vec<Enemy>,pub shots:Vec<Shot>,pub drops:Vec<Drop>,pub sparks:Vec<Spark>,
    pub hp:f32,pub age:f32,pub hit:f32,pub hurt:f32,pub shield:f32,pub won:bool,
    pub gates:[Option<Gate>;2],pub next:usize,pub cable:Option<Cable>,pub line:Option<Vec3>,
    pub firing:[f32;2],pub delay:[f32;2],pub kills:u32,pub parries:u32,pub taken:u32,pub fired:u32,
    pub events:u32,pub message:u32,pub msg_time:f32,pub revision:u32,pub warps:u32,
    pub hook_time:f32,pub spawns:u32,seed:u32,serial:u32,
    pub critical:u32,pub headshots:u32,pub blasts:u32,pub loot:u32,pub rarity:u32,
    portal_timer:f32,previous:u32,spawn:f32,guard:f32,travel:[f32;2],elapsed_ticks:u32,
}
impl Battle{
    pub fn new(level:usize,gear:Gear)->Self{
        Self{scene:Layout::new(level),style:Style::default(),boss:0,fall:0.,hp:gear.vitality(),level,gear,motion:Acrobat::default(),
            enemies:vec![],shots:vec![],drops:vec![],sparks:vec![],age:0.,hit:0.,hurt:0.,shield:1.,won:false,
            gates:[None,None],next:0,cable:None,line:None,firing:[0.;2],delay:[0.;2],
            kills:0,parries:0,taken:0,fired:0,events:0,message:0,msg_time:0.,revision:0,warps:0,
            critical:0,headshots:0,blasts:0,loot:0,rarity:0,
            hook_time:0.,spawns:0,seed:0x491285+level as u32*193,serial:1,
            portal_timer:0.,previous:0,spawn:0.01,guard:0.,travel:[0.;2],elapsed_ticks:0}
    }
    fn random(&mut self)->u32{
        self.seed=self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        self.seed>>8
    }
    fn serial(&mut self)->u32{self.serial+=1;self.serial}
    fn notice(&mut self,id:u32){self.message=id;self.msg_time=1.3}
    pub fn change(&mut self,cmd:u32,v:u32,hall:bool){
        let hp=self.gear.vitality();
        let ok=match cmd{
            30 if !hall&&self.gear.unlocked(v)=>{
                self.gear.0[0]=v;
                for (hand,weapon) in LOADOUT[v as usize].into_iter().enumerate(){self.gear.equip(hand,weapon)}
                true
            },
            31 if v<32=>{
                let (hand,w)=if v<10{(v/5,v%5)}else{((v-10)/11,5+(v-10)%11)};
                self.gear.equip(hand as usize,w);true
            },
            35 if v<8=>{
                self.gear.select(v as usize);
                self.firing[v as usize/4]=0.;true
            },
            36 if v<2=>{
                let i=(self.gear.0[CURRENT+1]+if v==0{3}else{1})%4;
                self.gear.select(4+i as usize);self.firing[1]=0.;true
            },
            37 if hall&&self.boss==0=>{
                self.boss=1;
                self.notice(10);true
            },
            32=>self.claim(v as usize),
            33 if !hall=>self.gear.buy(v as usize),
            34 if !hall&&v==0=>{
                let seed=self.seed^self.gear.0[12].wrapping_mul(104729)^self.gear.0[15];
                self.gear.draw(seed)
            },
            34 if !hall&&(1..=4).contains(&v)=>self.gear.redeem(v as usize-1),
            _=>false,
        };
        if ok{
            self.revision+=1;
            self.hp=if hall{self.hp+(self.gear.vitality()-hp)}else{self.gear.vitality()};
        }
    }
    fn spawn_at(&mut self,kind:usize,x:f32,z:f32){
        let kind=kind%20;
        let id=self.serial();
        let size=match kind{3|7|11|18=>0.82,0|4|8|12|14=>0.41,_=>0.54};
        let hp=(if size>0.71{62.}else if kind==12{17.}else{24.})*(1.+self.level as f32*0.06+self.age*0.0016);
        let y=self.scene.floor(x,z);
        self.enemies.push(Enemy{id,kind,p:Vec3::new(x,y,z),hp,start:hp,radius:size,boss:false,
            chill:0.,fuse:0.,wait:0.9+(id%6)as f32*0.23,burn:0.,flash:0.,facing:0.,burst:0.,finish:0})
    }
    fn summon(&mut self,p:Vec3,dir:Vec3){
        let x=(p.x+dir.x*10.).clamp(2.-self.scene.w,self.scene.w-2.);
        let z=(p.z+dir.z*10.).clamp(2.-self.scene.end,0.);
        let z=if (p.z-z).abs()+(p.x-x).abs()<6.{
            p.z+if p.z< -self.scene.end*0.5{11.}else{-11.}
        }else{z};
        self.spawn_at(19,x,z);
        let boss=self.enemies.last_mut().unwrap();
        boss.boss=true;boss.radius=1.38;
        boss.hp=740.+self.level as f32*185.;boss.start=boss.hp;
        self.boss=2;
    }
    fn spawn_group(&mut self,player:Vec3){
        let wave=((self.age*6./self.limit() as f32) as usize).min(5);
        let n=(if self.spawns==0{10}else{5})+self.level/2+wave;
        let cap=(30+self.level*5+wave*5).min(MAX_ENEMIES);
        for i in 0..n{
            if self.enemies.len()>=cap{break}
            let k=self.spawns as usize;
            // Each full cycle has twelve close attackers, one fuse and seven shooters.
            let kind=[0,13,1,2,14,4,12,15,3,5,16,6,7,17,8,18,9,10,19,11][(k+self.level*3)%20];
            let angle=(self.random()%628)as f32*0.01+i as f32*2.4;
            let x=(player.x+angle.sin()*11.).clamp(1.-self.scene.w,self.scene.w-1.);
            let z=(player.z+angle.cos()*11.).clamp(1.-self.scene.end,1.3);
            let (x,z)=if k==0{(0.,-9.)}else if k<4{([-5.,-4.8,5.6,-7.3][i],-12.-i as f32*2.7)}
                else if (Vec2::new(x,z)-Vec2::new(player.x,player.z)).length()<7.{(-x*0.65,-self.scene.end-z)}
                else{(x,z)};
            self.spawn_at(kind,x,z);
            self.spawns+=1;
        }
        self.spawn=(3.9-self.level as f32*0.22-wave as f32*0.34).max(1.48);
    }
    fn spark(&mut self,p:Vec3,col:u32,size:f32){
        if self.sparks.len()<48{self.sparks.push(Spark{p,col,size,t:0.22})}
    }
    fn reward(&mut self,amount:u32,gold:u32){
        self.credit(amount,gold,4);
    }
    fn credit(&mut self,amount:u32,gold:u32,quarters:u32){
        let was=self.gear.0[7];self.gear.add(amount,gold,quarters);
        self.taken+=amount;self.revision+=1;self.events|=8;
        if self.gear.0[7]>was{self.events|=1024;self.notice(4)}else if gold>0{self.notice(5)}
    }
    fn wound(&mut self,n:f32){
        if self.shield>0.{return}
        self.style.lose_tempo();
        self.hp-=n*(1.-self.gear.hero(6)*0.18-0.045*self.gear.bonus(1));self.shield=0.36;
        self.hurt=0.45;self.events|=4;

    }
    fn mark(&mut self,origin:Vec3,dir:Vec3,portal:bool){
        let wall=self.scene.ray(origin,dir,64.);
        if portal{
            if let Some((point,n))=wall{
                if let Some(p)=self.scene.socket(point,n){
                    if self.gates.iter().flatten().any(|g|g.p.distance(p)<1.9){self.notice(3);return}
                    self.gates[self.next]=Some(Gate{p,normal:n});
                    self.next^=1;self.notice(if self.next==1{1}else{2});self.events|=16;return
                }
            }
            self.notice(3);return
        }
        self.cable=None;
        let range=48.+self.gear.bonus(4)*1.6;
        let mut nearest=wall.map_or(range,|(p,_)|p.distance(origin)).min(range);
        if let Some((p,n))=wall{
            if p.distance(origin)<=range{self.cable=Some(Cable::Anchor(p+n*0.12))}
        }
        for e in &self.enemies{
            let d=e.center()-origin;let t=d.dot(dir);
            if t>0.&&t<nearest&&(d-dir*t).length()<e.radius*1.34{
                nearest=t;self.cable=Some(Cable::Target(e.id));
            }
        }
        for d in &self.drops{
            let v=d.p-origin;let t=v.dot(dir);
            if t>0.&&t<nearest&&(v-dir*t).length()<0.45{nearest=t;self.cable=Some(Cable::Pickup(d.id))}
        }
        if self.cable.is_some()&&self.gear.count(7,1){self.revision+=1}
        self.hook_time=1.35+self.gear.hero(7)*0.65+self.gear.bonus(4)*0.12;self.events|=16;
    }
    fn pull(&mut self,origin:Vec3,dt:f32)->Vec3{
        self.line=None;
        if self.hook_time<=0.{self.cable=None}
        let mut light=false;
        let p=match self.cable{
            Some(Cable::Anchor(p))=>p,
            Some(Cable::Target(id))=>{
                let Some(e)=self.enemies.iter_mut().find(|e|e.id==id)else{return Vec3::ZERO};
                light=!e.heavy();
                if light{let step=(origin-e.center()).clamp_length_max(23.*dt);
                    e.p+=step;e.p.y=e.p.y.max(self.scene.floor(e.p.x,e.p.z));}
                e.center()
            },
            Some(Cable::Pickup(id))=>{
                let Some(d)=self.drops.iter_mut().find(|d|d.id==id)else{return Vec3::ZERO};
                light=true;d.p+=(origin-d.p).clamp_length_max(26.*dt);d.p
            },
            None=>return Vec3::ZERO,
        };
        self.hook_time-=dt;
        let delta=p-origin;self.line=Some(p);
        if delta.length()<1.25{self.cable=None;return Vec3::ZERO}
        if light{Vec3::ZERO}else{delta.normalize_or_zero()*(64.+self.gear.ability(2)*6.)+Vec3::Y*15.}
    }
    fn teleport(&mut self,pos:&mut Vec3,m:&mut Motion,yaw:&mut f32){
        if self.portal_timer>0.{return}
        if let [Some(a),Some(b)]=self.gates{
            for (from,to) in [(a,b),(b,a)]{
                if (*pos+Vec3::Y*1.15).distance(from.p)>1.24{continue}
                let dest=to.p+to.normal*1.33;
                *pos=Vec3::new(dest.x,self.scene.floor(dest.x,dest.z)+0.06,dest.z);
                *yaw=to.normal.x.atan2(-to.normal.z);
                m.velocity=Vec2::new(to.normal.x,-0.)*m.velocity.length().max(7.);
                m.vy=m.vy.max(1.3);m.grounded=false;m.height=pos.y;
                self.portal_timer=0.55-0.032*self.gear.bonus(7);self.warps+=1;self.events|=16;
                self.shield=self.shield.max(0.25*self.gear.ability(3));
                self.cable=None;return
            }
        }
    }
    fn fire(&mut self,hand:usize,origin:Vec3,dir:Vec3){
        if self.delay[hand]>0.{return}
        let gear=&self.gear;
        let arm=gear.0[1+hand] as usize;
        let (base,interval,speed,pellets,spread,pierce)=WEAPONS[arm];
        let bonus=gear.hero(match arm{0|5=>0,1|6|7=>2,2|13=>3,4|12|14|15=>5,_=>4});
        let rate=1.+0.10*gear.perk(arm,1)+0.20*bonus;
        // Switching a slot does not reset either hand's recovery.
        self.delay[hand]=(interval/rate.min(4.)).max(if melee(arm){0.41}else{0.});
        self.firing[hand]=if melee(arm){0.25}else{0.11};
        let damage=base*(1.+0.19*gear.perk(arm,0)+bonus*0.16+gear.0[grade(arm)] as f32*0.08);
        let fire=if arm==11||gear.perk(arm,5)>0.{(if arm==11{3.}else{1.})+gear.perk(arm,5)*0.45}else{0.};
        let blast=gear.perk(arm,6);
        if arm==10&&self.hp<=3.{self.firing[hand]=0.;self.notice(9);return}
        if arm==10{self.hp-=3.}
        if self.style.last_model.is_some_and(|last|last!=arm){self.style.swap=0.85}
        self.style.last_model=Some(arm);
        let tags=self.style.motion|if self.style.swap>0.{SWAP}else{0};
        self.events|=1;self.fired+=1;
        if melee(arm){
            self.guard=0.34+gear.hero(11)*0.11+0.009*gear.perk(arm,3).min(12.)+gear.bonus(2)*0.018;
            let reach=(if arm==15{3.7}else{3.1})+gear.perk(arm,7)*0.33;
            let limit=(if arm==4{2}else{9})+gear.perk(arm,2)as usize;
            let arc=(if arm==14{-0.24}else{0.45})-(gear.perk(arm,4)*0.14).min(0.8);
            let mut count=0;
            let mut ice=Vec::new();
            for e in &mut self.enemies{
                let delta=e.center()-origin;
                if e.hp>0.&&delta.length()<reach+e.radius&&delta.normalize_or_zero().dot(dir)>arc{
                    e.finish=tags|SLASH;
                    if e.chill>0.{
                        ice.push(e.center());e.chill=0.;e.finish|=SHATTER;
                    }
                    e.hp-=damage;e.flash=0.13;e.burn=fire;e.burst=blast;self.hit=0.17;count+=1;
                    if count>=limit{break}
                }
            }
            for at in ice{self.shatter(at,damage)}
            if arm==15{self.explode(origin+dir*2.2,3.8,damage*0.55)}
            return;
        }
        let count=pellets+(gear.perk(arm,4)as usize).min(3);
        for n in 0..count{
            if self.shots.len()>=MAX_BULLETS{break}
            let right=Vec3::new(-dir.z,0.,dir.x).normalize_or_zero();
            let speed=speed*(1.+0.09*gear.perk(arm,7)).min(1.7);
            let side=n as f32-(count-1)as f32*0.5;
            let lift=if arm==13{0.12}else if arm==6{0.042*((n%3) as f32-1.)}else{0.};
            let v=(dir+right*side*spread.max(0.035)+Vec3::Y*lift).normalize_or_zero()*speed;
            let splash=match arm{2=>3.8,11=>2.8,_=>0.};
            self.shots.push(Shot{p:origin,v,hostile:false,life:2.,power:damage,arm,fire,blast:splash+blast*0.42,previous:0,
                tags,pierce:gear.perk(arm,2)as i32+pierce,ricochet:gear.perk(arm,3)as i32+if arm==12{3}else{0}});
        }
    }
    fn enemies_tick(&mut self,dt:f32,player:Vec3){
        let aim=player+Vec3::Y*0.98;
        let mut harm=0f32;
        let mut explosions=Vec::new();
        // Keep a crowd from collapsing to a single collider at a doorway.
        if (self.age*120.).round() as u32%4==0{
        for i in 1..self.enemies.len(){
            let (prior,rest)=self.enemies.split_at_mut(i);
            let a=&mut rest[0];
            for b in prior{
                let mut d=a.p-b.p;
                if d.y.abs()>1.4{continue}
                d.y=0.;
                let r=(a.radius+b.radius)*0.92;
                let sq=d.length_squared();
                if sq<r*r{
                    let push=if sq<0.00001{Vec3::X*0.015}else{d*((r/sq.sqrt()-1.)*(dt*15.))};
                    a.p+=push;b.p-=push;
                }
            }
        }
        }
        for e in &mut self.enemies{
            e.flash=(e.flash-dt).max(0.);e.wait-=dt;
            if e.burn>0.{e.burn-=dt;e.hp-=14.*dt}
            if e.hp<=0.{continue}
            e.chill=(e.chill-dt).max(0.);
            let center=e.center();
            let delta=aim-center;
            // Distant enemies still approach, with navigation amortised over eight ticks.
            let dt=if delta.length_squared()>42.*42.{
                if (self.age*120.).round()as u32%8!=e.id%8{continue}
                dt*8.
            }else{dt};
            let dist=delta.length();
            let flat=Vec3::new(delta.x,0.,delta.z).normalize_or_zero();
            e.facing=flat.x.atan2(-flat.z);
            let id=e.kind;
            if id==12&&(dist<3.8||e.fuse>0.){
                e.fuse+=dt;
                if e.fuse>1.12{
                    if dist<4.6{harm=harm.max(39.)}
                    explosions.push(center);e.hp=0.;e.finish=SUICIDE;
                }
                continue
            }
            let ranged=id>12;
            let t=self.age*1.7+e.id as f32;
            let side=Vec3::new(flat.z,0.,-flat.x);
            let stride=if ranged{((dist-9.)*0.33).clamp(-1.,1.)}else if dist<1.16{0.}else{1.};
            let speed=(1.68+(id%4) as f32*0.42+self.level as f32*0.18+self.age*0.005)*if e.chill>0.{0.48}else if id==12{1.45}else{1.};
            let wish=flat*stride+side*t.sin()*if ranged{0.79}else{0.28};
            let mut candidate=e.p+wish*(dt*speed);
            // Crowd pressure must not drive a melee unit through the player's
            // eye. Leave space for the weapon and let the player slip past.
            let gap=e.radius+0.69;
            let separation=Vec3::new(candidate.x-player.x,0.,candidate.z-player.z);
            if delta.y.abs()<1.35&&separation.length_squared()<gap*gap{
                let away=if separation.length_squared()<0.00001{Vec3::Z}else{separation.normalize()};
                candidate+=away*gap-separation;
            }
            let d=&self.scene;
            let mut at=candidate;
            let climb=d.floor(at.x,at.z)>e.p.y+0.44;
            if climb{
                // Cling to the vertical face until the feet clear its lip.
                at=e.p;e.p.y+=dt*if e.heavy(){2.25}else{4.5};
            }
            e.p.x=at.x.clamp(0.6-d.w,d.w-0.6);e.p.z=at.z.clamp(0.6-d.end,2.4);
            let hover=if id==14||id==17{1.3+0.65*t.sin()}else{0.};
            let ground=d.floor(e.p.x,e.p.z)+hover;
            if !climb{e.p.y=(e.p.y+(ground-e.p.y).clamp(-dt*5.2,dt*4.)).max(ground)}
            if e.wait>0.||climb{continue}
            if ranged&&dist<37.{
                let count=[1,3,5,2,6,3,10][id-13];
                for i in 0..count{
                    if self.shots.len()>=MAX_BULLETS-48{break}
                    let angle=if id==19{i as f32*std::f32::consts::TAU/10.}
                        else{(i as f32-(count-1) as f32*0.5)*0.125};
                    let heading=glam::Quat::from_rotation_y(angle)*delta.normalize_or_zero();
                    self.shots.push(Shot{p:center,v:heading*(6.4+((id+1)%4) as f32*0.82+self.level as f32*0.34),hostile:true,
                        arm:0,tags:0,life:5.,power:6.+self.level as f32,fire:0.,blast:0.,pierce:0,ricochet:0,previous:0});
                }
                e.wait=if e.boss{1.05}else{(2.65+(id%4)as f32*0.19-self.level as f32*0.13-self.age*0.003).max(0.86)};
            }else if !ranged&&dist<1.43+e.radius{
                harm=harm.max(if e.heavy(){13.}else{7.});
                e.wait=1.14;
            }
        }
        for pos in explosions{self.spark(pos,0xff653e,3.8)}
        if harm>0.{self.wound(harm)}
    }
    fn projectiles(&mut self,dt:f32,pos:Vec3,aim:Vec3,height:f32){
        let mut harm=0f32;
        let mut fired=vec![];
        let mut headbursts=Vec::new();
        let mut fields=Vec::new();
        let mut heal=0.;
        for shot in &mut self.shots{
            let last=shot.p;
            shot.life-=dt;
            if shot.arm==13{shot.v.y-=12.*dt}
            shot.p+=shot.v*dt;
            if !self.scene.inside(shot.p){
                if shot.ricochet>0{
                    shot.ricochet-=1;
                    let flip=if shot.p.x.abs()>=self.scene.w{Vec3::X}
                        else if shot.p.z<= -self.scene.end||shot.p.z>=3.{Vec3::Z}
                        else if shot.p.y>=super::arena::HEIGHT||last.y-self.scene.floor(last.x,last.z)<0.36{Vec3::Y}
                        else if self.scene.floor(shot.p.x,last.z)>shot.p.y{Vec3::X}else{Vec3::Z};
                    shot.v-=2.*flip*flip.dot(shot.v);shot.p=last;
                }else{shot.life=0.;}
            }else if shot.hostile{
                let near=Vec3::new(pos.x,shot.p.y.clamp(pos.y+0.26,pos.y+height-0.12),pos.z);
                let d=shot.p.distance(near);
                if self.guard>0.&&d<2.6{
                    shot.hostile=false;shot.tags=REFLECT|self.style.motion;shot.power=93.+12.*self.gear.relic(2);shot.v=aim*34.;shot.life=2.;
                    self.parries+=1;
                    if self.gear.count(11,1){self.revision+=1}
                    heal+=2.*self.gear.ability(1);
                    self.events|=32;self.hit=0.21;
                }else if d<0.44{harm=harm.max(shot.power*(1.-self.gear.relic(7)*0.057));shot.life=0.;}
            }else{
                for e in &mut self.enemies{
                    if e.id==shot.previous||e.hp<=0.{continue}
                    let q=Vec3::new(e.p.x,shot.p.y.clamp(e.p.y+0.27,e.p.y+e.radius*2.52),e.p.z);
                    if q.distance(shot.p)<e.radius+0.13{
                        let head=shot.p.y>e.p.y+1.91*e.radius;
                        e.finish=shot.tags|if head{HEAD}else{0};
                        if shot.arm==10{heal+=5.}
                        if shot.arm==9{fields.push((shot.arm,e.center(),e.id,shot.power))}
                        if e.chill>0.&&matches!(shot.arm,2|5|11|13){
                            e.finish|=SHATTER;e.chill=0.;
                            fields.push((4,e.center(),e.id,shot.power));
                        }
                        self.seed=self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let crit=(self.seed>>8)%100<12+5*self.gear.0[56];
                        let hit=shot.power*if head{1.5}else{1.}*if crit{1.8}else{1.};
                        if head{self.headshots+=1;self.events|=64;}
                        if crit{
                            self.critical+=1;self.events|=128;
                            e.chill=e.chill.max(self.gear.relic(1)*0.38);
                        }
                        if crit&&head&&self.gear.relic(0)>0.{
                            headbursts.push((shot.p,e.id,hit*0.5,1.9+0.38*self.gear.relic(0)));
                        }
                        e.hp-=hit;if e.hp>0.{e.finish&=!HEAD}
                        e.flash=0.13;e.burn=e.burn.max(shot.fire);
                        if shot.arm==2{e.burn=e.burn.max(self.gear.relic(5)*0.48);}
                        e.burst=e.burst.max(shot.blast);shot.previous=e.id;
                        self.hit=0.16;self.events|=2;
                        if shot.pierce<=0{shot.life=0.}else{shot.pierce-=1}
                        break
                    }
                }
            }
            if shot.life<=0.{
                if shot.blast>0.{fired.push((last,shot.blast,shot.power))}
                if matches!(shot.arm,8|11){fields.push((shot.arm,last,0,shot.power))}
            }
        }
        self.shots.retain(|b|b.life>0.);
        for (center,victim,damage,radius) in headbursts{
            self.blasts+=1;self.events|=256;self.spark(center,0xffcf58,radius);
            for e in &mut self.enemies{
                if e.id!=victim&&e.center().distance(center)<=radius{e.hp-=damage;e.flash=0.16;}
            }
        }
        if heal>0.{self.hp=(self.hp+heal).min(self.gear.vitality())}
        for (arm,at,id,damage) in fields{
            match arm{
                4=>self.shatter(at,damage),
                8|11=>{
                    let frost=arm==8;
                    let radius=if frost{5.5}else{3.25};
                    for e in &mut self.enemies{
                        if e.center().distance_squared(at)<radius*radius{
                            if frost{e.chill=2.8}else{e.burn=e.burn.max(2.6)}
                        }
                    }
                    self.spark(at,if frost{0x69daff}else{0xff5d24},radius)
                },
                _=>{
                    let mut from=at;
                    let mut visited=[id;5];
                    for j in 1..5{
                        let target=self.enemies.iter_mut().filter(|e|e.hp>0.&&!visited[..j].contains(&e.id))
                            .map(|e|(e.center().distance_squared(from),e)).filter(|(d,_)|*d<25.)
                            .min_by(|a,b|a.0.total_cmp(&b.0));
                        let Some((_,e))=target else{break};
                        e.hp-=damage*0.74;e.flash=0.14;e.finish=LINK;visited[j]=e.id;
                        let end=e.center();
                        self.spark(from.lerp(end,0.5),0x8977ff,0.41);from=end;
                    }
                }
            }
        }
        for (impact,r,damage) in fired{self.explode(impact,r.max(1.5),damage*0.85)}
        if harm>0.{self.wound(harm)}
    }
    fn shatter(&mut self,at:Vec3,damage:f32){
        self.style.shatters+=1;
        self.spark(at,0x68edff,3.6);
        for e in &mut self.enemies{
            if e.hp>0.&&e.center().distance_squared(at)<3.6*3.6{
                e.hp-=damage*0.66;e.finish|=SHATTER;e.flash=0.14;
            }
        }
    }
    fn explode(&mut self,center:Vec3,r:f32,damage:f32){
        self.spark(center,0xffbc53,r);
        for e in &mut self.enemies{
            let factor=(1.-e.center().distance(center)/r).max(0.);
            e.hp-=factor*damage;
            if factor>0.{e.flash=0.16;e.finish|=BLAST}
        }
    }
    // Loot classes: 0 soul, 1 gold, 2..7 and 16..27 weapons, 7..15 relics, 15 sealed cache.
    fn drop_at(&mut self,p:Vec3,kind:u32,value:u32){
        // A finite wave bounds spawn count. Keep distant pickups exactly where they fell.
        let id=self.serial();self.drops.push(Drop{p,id,kind,value});
    }
    fn caches(&mut self){
        self.seed^=self.gear.0[15].wrapping_mul(7919);
        self.gear.0[15]=self.random()%16000000+1;
        self.revision+=1;
        for i in 0..3{
            let sign=if (self.random()&1)==0{1.}else{-1.};
            let x=(self.scene.w-1.)*sign*(0.32+(self.random()%63)as f32*0.01);
            let z= -self.scene.end*(0.16+i as f32*0.29+(self.random()%11)as f32*0.01);
            let reward=(7+self.random()%8)*10+rarity(self.random());
            self.drop_at(Vec3::new(x,self.scene.floor(x,z)+0.42,z),15,reward);
        }
    }
    fn harvest(&mut self,pos:Vec3,dt:f32){
        let mut i=0;
        while i<self.enemies.len(){
            if self.enemies[i].hp>0.{i+=1;continue}
            let e=self.enemies.swap_remove(i);
            self.kills+=1;
            let old_rank=self.style.rank();
            self.style.kill(e.finish);
            if self.style.rank()>old_rank{self.events|=512}
            if e.finish&SUICIDE==0{
                for (id,tag) in [(1,0),(3,BLAST),(4,HEAD),(5,SLASH),(9,AIR)]{
                    if (tag==0||e.finish&tag!=0)&&self.gear.count(id,1){self.revision+=1}
                }
            }
            self.spark(e.center(),0xff5d77,0.91);
            if e.burst>0.{self.explode(e.center(),2.4+e.burst*0.5,35.+e.burst*4.)}
            self.hp=(self.hp+2.5*self.gear.hero(9)+self.gear.bonus(5)).min(self.gear.vitality());
            if e.burn>0.&&self.gear.relic(4)>0.{self.explode(e.center(),2.8,14.*self.gear.relic(4))}
            let p=e.p+Vec3::Y*0.42;
            let extra=u32::from(self.random()%100<self.gear.0[70]*7);
            self.drop_at(p,0,extra+if e.heavy(){3}else{1});
            if self.random()%100<6+4*self.gear.hero(10)as u32+self.gear.0[62]{
                self.drop_at(p+Vec3::X*0.45,1,1);
            }
            let roll=self.random()%100;
            if e.boss{self.boss=3;self.notice(11);self.drop_at(p+Vec3::Z,1,1)}
            if e.boss||roll<22{
                let kind=if e.boss||roll<10{
                    let w=self.random()%ARMS as u32;
                    if w<5{2+w}else{11+w}
                }else{7+self.random()%8};
                let tier=rarity(self.random());
                self.drop_at(p-Vec3::X*0.46,kind,tier);
            }
        }
        let radius=2.3+0.72*self.gear.0[10] as f32+2.*self.gear.hero(8);
        let center=pos+Vec3::Y*0.87;
        let (mut xp,mut gold)=(0,0);
        let mut found=None;
        let pending=self.gear.0[ITEM]!=0;
        self.drops.retain_mut(|d|{
            if center.distance_squared(d.p)>((radius+4.)*(radius+4.)).max(256.){return true}
            if d.kind>=2&&(pending||found.is_some()){return true}
            if d.kind==15{
                if center.distance(d.p)>1.65{return true}
                found=Some((d.value/10,d.value%10));return false
            }
            d.p.y=(d.p.y-dt*3.).max(self.scene.floor(d.p.x,d.p.z)+0.42);
            if center.distance(d.p)<radius{d.p+=(center-d.p).clamp_length_max(12.*dt)}
            if center.distance(d.p)<0.88{
                match d.kind{0=>xp+=d.value,1=>gold+=d.value,k=>found=Some((k,d.value))}
                false
            }else{true}
        });
        if xp+gold>0{
            self.gear.count(8,xp);self.gear.count(10,gold);
            self.credit(xp,gold,self.style.quarters());
            self.hp=(self.hp+xp as f32*self.gear.relic(3)*0.45).min(self.gear.vitality());
        }
        if let Some((kind,tier))=found{
            let seed=self.random()%16_000_000;
            self.gear.offer_item(kind,tier,seed);
            self.events|=1024;self.revision+=1;
        }
    }
    pub fn tick(&mut self,m:&mut Motion,p:&mut Vec3,yaw:&mut f32,dt:f32,keys:u32,wish:Vec2,eye:Vec3,aim:Vec3){
        if self.age==0.{self.caches()}
        self.elapsed_ticks+=1;
        self.age=self.elapsed_ticks as f32/120.;
        self.style.age(dt);
        for v in [&mut self.hurt,&mut self.hit,&mut self.shield,&mut self.guard,&mut self.portal_timer,&mut self.msg_time]{
            *v=(*v-dt).max(0.)
        }
        for hand in 0..2{
            self.delay[hand]=(self.delay[hand]-dt).max(0.);
            self.firing[hand]=(self.firing[hand]-dt).max(0.);
        }
        self.sparks.retain_mut(|s|{s.t-=dt;s.t>0.});
        let edge=keys&!self.previous;self.previous=keys;
        let shoulder=*p+Vec3::Y*(1.46-m.crouch*0.78);
        if edge&PORTAL!=0{self.mark(eye,aim,true)}
        if edge&HOOK!=0{self.mark(eye,aim,false)}
        let pull=if keys&HOOK!=0{self.pull(shoulder,dt)}else{self.line=None;self.cable=None;Vec3::ZERO};
        self.motion.ninja=self.gear.0[0]==12;
        let from=*p;
        self.motion.advance(&self.scene,m,p,dt,keys,wish,pull,1.+self.gear.hero(2)*0.1+self.gear.0[9] as f32*0.032);
        self.distance(*p-from,m.wall!=0.);
        if m.flags&64!=0{self.shield=self.shield.max(0.08*self.gear.ability(0))}
        if m.flags&1!=0{
            // The landing impulse is in metres per second. Normal jumps are safe.
            let fraction=((m.impact.y-13.)*0.013).clamp(0.,0.12);
            self.fall=fraction*self.gear.vitality();
            if self.fall>0.{self.wound(self.fall)}
        }
        if self.boss==1{self.summon(*p,aim)}
        self.style.motion=if m.wall!=0.||m.dash>0.||self.motion.surfing{RUN}
            else if m.slide>0.&&m.velocity.length()>3.5{SLIDE}
            else if !m.grounded&&m.velocity.length()>3.{AIR}else{0};
        if edge&128!=0&&m.flags&32!=0{m.vy+=0.12*self.gear.bonus(3)}
        self.teleport(p,m,yaw);
        self.spawn-=dt;
        if self.spawn<=0.&&self.age<(self.limit() as f32){self.spawn_group(*p)}
        let mut ray=aim;
        if keys&(LEFT|RIGHT)!=0&&eye.distance(shoulder)>0.42{
            let mut distance=self.scene.ray(eye,aim,55.).map_or(55.,|(q,_)|q.distance(eye));
            for e in &self.enemies{
                let delta=e.center()-eye;
                let t=delta.dot(aim);
                if t>0.&&t<distance&&(delta-aim*t).length()<e.radius*1.4{distance=t}
            }
            ray=(eye+aim*distance-shoulder).normalize_or_zero();
        }
        for (hand,bit) in [LEFT,RIGHT].into_iter().enumerate(){
            if keys&bit!=0{self.fire(hand,shoulder,ray)}
        }
        self.enemies_tick(dt,*p);
        self.projectiles(dt,*p,ray,1.78-m.crouch*0.78);
        self.harvest(*p,dt);
        if self.elapsed_ticks>=self.limit()*120&&self.hp>0.&&!self.won{
            self.won=true;
            self.enemies.retain(|e|e.boss);
            self.shots.retain(|s|!s.hostile);
            self.gear.count(6,1);
            self.reward(8,1);self.notice(6)
        }
        self.hp=(self.hp+self.gear.0[11] as f32*0.34*dt).min(self.gear.vitality());
    }
}

thread_local!{static OUTPUT:RefCell<[f32;OUTPUT_WORDS]>=const{RefCell::new([0.;OUTPUT_WORDS])};}
#[no_mangle]
pub extern "C" fn room_battle()->*const f32{
    super::ROOM.with(|slot|OUTPUT.with(|data|{
        let r=slot.borrow();
        let b=&r.battle;
        let mut a=data.borrow_mut();
        for (i,n) in b.gear.0.iter().enumerate(){a[output_index(i)]=*n as f32}
        a[56..86].copy_from_slice(&[b.hp,b.gear.vitality(),b.age,b.kills as f32,b.enemies.len() as f32,
            b.shots.len() as f32,b.drops.len() as f32,b.taken as f32,b.fired as f32,b.parries as f32,
            b.firing[0],b.firing[1],b.hurt,b.hit,b.events as f32,b.revision as f32,
            if b.msg_time>0.{b.message as f32}else{0.},b.warps as f32,b.next as f32,
            b.gates.iter().flatten().count() as f32,b.line.is_some() as u8 as f32,
            b.motion.surfing as u8 as f32,b.motion.air_used as u8 as f32,b.won as u8 as f32,
            r.passage,r.gate as f32,b.scene.w,b.scene.end,b.spawns as f32,b.motion.run]);
        a[86..91].copy_from_slice(&[b.headshots as f32,b.critical as f32,b.blasts as f32,b.loot as f32,b.rarity as f32]);
        for i in 0..8{a[91+i]=Gear::limit(i) as f32;}
        for i in 0..8{a[99+i]=b.gear.price(i) as f32;}
        let s=&b.style;
        let boss=b.enemies.iter().find(|e|e.boss);
        b.write_progress(&mut a[..]);
        a[STYLE..261].copy_from_slice(&[s.total as f32,s.streak as f32,s.peak as f32,s.ttl,
            s.last as f32,s.points as f32,s.rank() as f32,s.shatters as f32,b.delay[0],b.delay[1],b.boss as f32,
            boss.map_or(0.,|e|e.hp/e.start),b.fall,b.motion.climb as u8 as f32,b.guard]);
        a.as_ptr()
    }))
}
#[no_mangle]
pub extern "C" fn room_load_gear(){
    super::ROOM.with(|slot|OUTPUT.with(|data|{
        let mut r=slot.borrow_mut();
        if r.hall{return}
        let a=data.borrow();
        let mut g=Gear::default();
        for (i,field) in g.0.iter_mut().enumerate(){
            if i>=80&&a[STYLE-1]!=1.{continue}
            let n=a[output_index(i)] as u32;
            *field=n.min(match i{
                0=>12,1|2=>15,3|4|14=>1000000,5=>120_000,6|7|12=>5000,8..=11=>60,13=>1,15=>16000000,
                16..=55=>Gear::limit(i-16),56..=63=>10,91..=178=>Gear::limit(i-91+40),179..=186=>15,187|188=>3,189=>1,190.. =>field_limit(i),_=>7
            });
        }
        if a[STYLE-1]!=1.{g.belts()}
        g.normalize();
        for hand in 0..2{g.select(hand*4+g.0[CURRENT+hand] as usize)}
        g.0[7]=g.0[7].min(g.0[6]);g.0[5]=g.0[5].min(g.next_xp()-1);
        r.battle.hp=g.vitality();r.battle.gear=g;
    }))
}

// Queried only by DevControl. The live renderer never allocates this packet.
// Each row has class, variant, xyz, size or rank, life and a class-specific marker.
thread_local!{static POPULATION:RefCell<Vec<f32>>=const{RefCell::new(Vec::new())};}
#[no_mangle]
pub extern "C" fn room_population()->*const f32{
    super::ROOM.with(|slot|POPULATION.with(|data|{
        let r=slot.borrow();
        let b=&r.battle;
        let mut rows=data.borrow_mut();rows.clear();
        rows.push((b.enemies.len()+b.drops.len()+b.shots.len()) as f32);
        for e in &b.enemies{
            let p=e.center();
            rows.extend([0.,e.kind as f32,p.x,p.y,p.z,e.radius,e.hp,e.fuse]);
        }
        for d in &b.drops{
            rows.extend([1.,d.kind as f32,d.p.x,d.p.y,d.p.z,if d.kind==15{0.}else{d.value as f32},0.,0.]);
        }
        for s in &b.shots{
            rows.extend([2.,s.arm as f32,s.p.x,s.p.y,s.p.z,s.power,s.life,s.hostile as u8 as f32]);
        }
        rows.as_ptr()
    }))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn only_a_manual_attack_fires_and_a_parry_can_kill(){
        let mut b=Battle::new(0,Gear::default());
        let mut m=Motion::new();
        let mut p=Vec3::ZERO;
        let mut yaw=0.;
        let eye=Vec3::Y*1.1;
        b.tick(&mut m,&mut p,&mut yaw,1./120.,0,Vec2::ZERO,eye,-Vec3::Z);
        assert_eq!(b.fired,0);
        b.spawn_at(1,0.,-4.);
        b.fire(0,eye-Vec3::Z*2.,Vec3::Z);
        b.shots[0].hostile=true;
        b.fire(1,eye,-Vec3::Z);
        for _ in 0..15{b.projectiles(1./120.,p,-Vec3::Z,1.8);}
        b.harvest(p,0.);
        assert_eq!((b.parries,b.kills),(1,1));
        assert_eq!(b.hp,100.);
        assert!(!b.drops.is_empty());
    }
    #[test]
    fn levels_offer_four_upgrades_and_gold_buys_a_single_persistent_draft(){
        let mut b=Battle::new(0,Gear::default());
        b.reward(12,2);
        b.change(32,5,true);assert_eq!(b.gear.0[7],1);
        let (kind,cards)=b.gear.offer();
        assert_eq!(kind,1);
        assert!(cards.iter().any(|&v|v<4)&&cards.iter().any(|&v|(4..12).contains(&v))&&cards.iter().any(|&v|v>=12));
        let stat=cards.iter().position(|&id|id<4).unwrap();
        b.change(32,stat as u32,true);b.change(32,0,true);
        assert_eq!(b.gear.0[7],0);
        assert_eq!(b.gear.0[8+cards[stat]as usize],1);
        b.change(33,0,true);b.change(34,0,true);
        assert_eq!(&b.gear.0[3..7],&[12,2,2,1]);
        assert_eq!(b.gear.0[16..SLOTS].iter().sum::<u32>(),0);
        b.change(33,0,false);
        assert_eq!(&b.gear.0[3..7],&[8,2,2,1]);
        assert_eq!(b.gear.0[16],1);
        b.change(34,0,false);
        let offer=b.gear.0;
        let cards=PAID.map(|i|offer[i]);
        for i in 0..4{assert!(!cards[..i].contains(&cards[i]))}
        let mut next=Battle::new(1,b.gear.clone());
        next.change(34,0,false);assert_eq!(next.gear.0,offer);
        next.change(34,4,false);next.change(34,3,false);
        assert_eq!(next.gear.0[4],1);
        assert_eq!(next.gear.0[56+offer[FOURTH] as usize],1);
        assert_eq!(next.gear.0[56..64].iter().sum::<u32>(),1);
    }
    #[test]
    fn caches_and_weapon_drops_keep_the_best_tier(){
        let mut b=Battle::new(0,Gear::default());
        b.caches();
        assert_eq!(b.drops.len(),3);
        let pos=b.drops[0].p;
        b.harvest(pos,0.);
        assert_eq!(b.gear.offer().0,2);
        b.change(32,0,true);
        assert!(b.gear.0[64..72].iter().sum::<u32>()>0);
        b.drop_at(pos,4,6);b.drop_at(pos,4,1);b.harvest(pos,0.);
        assert_eq!(b.gear.0[74],0);
        assert_eq!(b.gear.offer().0,3);
        assert!(b.drops.iter().any(|d|d.kind==4&&d.value==1));
        b.change(32,0,true);
        b.harvest(pos,0.);b.change(32,0,true);
        assert_eq!(b.gear.0[74],6);
        assert_eq!(b.gear.0[3],1);
    }
    #[test]
    fn critical_headshot_relic_splashes_half_to_other_enemies(){
        let mut b=Battle::new(0,Gear::default());
        b.gear.0[64]=1;
        b.spawn_at(1,0.,-2.);b.spawn_at(3,1.,-2.);
        b.seed=(0u32..100).find(|s|(s.wrapping_mul(1664525).wrapping_add(1013904223)>>8)%100<12).unwrap();
        b.fire(0,Vec3::Y*1.22,-Vec3::Z);
        let power=b.shots[0].power;
        for _ in 0..7{b.projectiles(1./120.,Vec3::ZERO,-Vec3::Z,1.8);}
        assert_eq!((b.headshots,b.critical,b.blasts),(1,1,1));
        assert!((b.enemies[1].start-b.enemies[1].hp-power*1.5*1.8*0.5).abs()<0.001);
    }
    #[test]
    fn belts_keep_independent_grades_mods_and_trigger_recovery(){
        let mut b=Battle::new(0,Gear::default());
        b.gear.0[3]=ARMS as u32*10;
        let eye=Vec3::Y;
        for w in 0..ARMS{
            let k=if w<5{w+2}else{w+11};
            b.drop_at(eye,k as u32,6);b.harvest(Vec3::ZERO,0.);b.change(32,0,true);
            assert_eq!(b.gear.0[grade(w)],6);
            b.change(33,w as u32*8,false);
            assert_eq!(b.gear.perk(w,0),1.);
            b.change(31,(if w<5{w}else{w+5})as u32,false);
            assert_eq!(b.gear.0[1],w as u32);
            b.delay[0]=0.;b.fire(0,eye,-Vec3::Z);
            let delay=b.delay[0];
            b.change(35,1,true);b.fire(0,eye,-Vec3::Z);
            assert_eq!(b.delay[0],delay);
            b.change(35,0,true);
        }
        assert_eq!(b.fired,16);
        assert_eq!(b.gear.0[2],4);
        b.change(36,0,true);assert_eq!(b.gear.0[2],14);
        b.change(36,1,true);assert_eq!(b.gear.0[2],4);
        assert_eq!(b.gear.0[1],15);
        assert_eq!(b.gear.0[56..72].iter().sum::<u32>(),0);
    }
    #[test]
    fn frost_then_blade_shatters_the_group_and_loses_tempo_in_stages(){
        let mut b=Battle::new(0,Gear::default());
        b.spawn_at(1,0.,-2.);
        b.spawn_at(3,1.,-2.);
        let eye=Vec3::Y;
        b.enemies[0].hp=70.;
        b.change(35,2,true);
        b.fire(0,eye,-Vec3::Z);
        for _ in 0..9{b.projectiles(1./120.,Vec3::ZERO,-Vec3::Z,1.8);}
        assert!(b.enemies.iter().all(|e|e.chill>0.));
        b.style.motion=SLIDE;
        b.fire(1,eye,-Vec3::Z);
        b.harvest(Vec3::ZERO,0.);
        assert!(b.style.shatters>0&&b.style.total>40&&b.style.last&SLIDE!=0);
        let before=b.style.total;
        for _ in 0..12{b.spawn_at(0,0.,-12.);b.enemies.last_mut().unwrap().hp=0.;}
        b.harvest(Vec3::ZERO,0.);
        assert!(b.style.total>before+750&&b.gear.0[3]==0);
        let streak=b.style.streak;
        b.style.age(3.21);assert_eq!(b.style.streak,streak*2/3);
        assert!(b.style.peak>=12);
    }
    #[test]
    fn charging_blood_magic_requires_life_and_hitting_a_target_returns_it(){
        let mut b=Battle::new(0,Gear::default());
        b.change(35,6,true);assert_eq!(b.gear.0[2],10);
        b.hp=3.;b.fire(1,Vec3::Y,-Vec3::Z);assert_eq!(b.fired,0);
        b.spawn_at(1,0.,-2.);b.hp=30.;b.delay[1]=0.;
        b.fire(1,Vec3::Y,-Vec3::Z);assert_eq!(b.hp,27.);
        for _ in 0..10{b.projectiles(1./120.,Vec3::ZERO,-Vec3::Z,1.8);}
        assert_eq!(b.hp,32.);
    }
    #[test]
    fn final_arena_fills_its_crowd_budget_without_stealing_player_shots(){
        let mut b=Battle::new(5,Gear::default());b.age=155.;
        for _ in 0..15{b.spawn_group(Vec3::ZERO)}
        assert_eq!(b.enemies.len(),MAX_ENEMIES);
        for _ in 0..1000{b.enemies_tick(1./120.,Vec3::ZERO)}
        assert!(b.shots.len()<=MAX_BULLETS-48);
        let n=b.shots.len();
        b.fire(0,Vec3::Y,-Vec3::Z);
        assert_eq!(b.shots.len(),n+1);
    }
    #[test]
    fn voluntary_boss_pays_a_weapon_and_far_drops_survive_a_round_trip(){
        let mut b=Battle::new(1,Gear::default());
        b.change(37,0,false);assert_eq!(b.boss,0);
        b.change(37,0,true);assert_eq!(b.boss,1);
        b.summon(Vec3::ZERO,-Vec3::Z);
        b.enemies[0].hp=0.;b.harvest(Vec3::ZERO,0.);
        let at=b.drops.iter().find(|d|drop_gun(d.kind).is_some()).unwrap().p;
        for i in 0..700{b.drop_at(Vec3::Z*(-60.-i as f32*0.01),0,1)}
        b.harvest(Vec3::Z*(-40.),1./120.);
        assert!(b.drops.iter().any(|d|d.p==at));
        b.change(37,0,true);assert_eq!(b.boss,3);
        b.harvest(at,0.);assert_eq!(b.gear.offer().0,3);b.change(32,0,true);assert_eq!(b.gear.0[14],1);
    }
    #[test]
    fn melee_parries_late_and_a_hard_landing_is_capped(){
        for arm in [4,14,15]{
            let mut b=Battle::new(0,Gear::default());
            b.gear.0[1]=arm;
            b.fire(0,Vec3::Y,-Vec3::Z);
            assert!(b.guard>=0.33);
            let mut p=Vec3::new(0.,0.08,0.);
            let mut m=Motion::new();m.grounded=false;m.vy= -25.;
            b.shield=0.;let mut yaw=0.;
            b.tick(&mut m,&mut p,&mut yaw,1./120.,0,Vec2::ZERO,Vec3::Y,-Vec3::Z);
            assert!(b.hp>=88.&&b.hp<90.);
        }
    }
    #[test]
    fn survival_needs_no_cleanup_and_pays_once_on_the_exact_tick(){
        for level in 0..6{
            let mut b=Battle::new(level,Gear::default());
            b.elapsed_ticks=(60+level as u32*10)*120-2;
            b.age=1.;b.spawn=0.4;
            b.spawn_at(3,0.,-5.);
            let mut m=Motion::new();
            let mut pos=Vec3::ZERO;
            let mut yaw=0.;
            for i in 0..10{
                b.tick(&mut m,&mut pos,&mut yaw,1./120.,0,Vec2::ZERO,Vec3::Y,-Vec3::Z);
                assert_eq!(b.won,i>0);
            }
            assert!(b.enemies.is_empty()&&b.gear.unlocked(6));
            assert_eq!(&b.gear.0[3..5],&[8,1]);
        }
    }
    #[test]
    fn only_collected_souls_scale_with_style_and_fractional_xp_survives(){
        let mut b=Battle::new(0,Gear::default());
        for _ in 0..25{b.style.kill(AIR)}
        assert_eq!((b.style.rank(),b.style.quarters()),(7,12));
        b.drop_at(Vec3::Y,0,1);b.drop_at(Vec3::Y,1,1);
        b.harvest(Vec3::ZERO,0.);
        assert_eq!(&b.gear.0[3..6],&[1,1,3]);
        b.wound(1.);assert_eq!(b.style.streak,25);
        b.shield=0.;b.wound(1.);assert_eq!(b.style.streak,16);
        b.reward(1,0);assert_eq!(b.gear.0[5],4);
        b.style.streak=3;
        for _ in 0..4{b.drop_at(Vec3::Y,0,1);b.harvest(Vec3::ZERO,0.)}
        assert_eq!(&b.gear.0[3..8],&[6,1,9,0,0]);
    }
    #[test]
    fn achievements_gate_direct_commands_and_profile_load(){
        let mut b=Battle::new(0,Gear::default());
        for id in 1..13{b.change(30,id,false);assert_eq!(b.gear.0[0],0)}
        b.gear.0[0]=12;b.gear.normalize();assert_eq!(b.gear.0[0],0);
        for _ in 0..12{b.spawn_at(0,0.,-6.);let e=b.enemies.last_mut().unwrap();e.hp=0.;e.finish=HEAD;}
        b.harvest(Vec3::ZERO,0.);
        assert!(b.gear.unlocked(4)&&!b.gear.unlocked(1));
        for _ in 0..500{b.distance(Vec3::Z*0.5,false)}
        assert!(b.gear.unlocked(2)&&!b.gear.unlocked(12));
        for _ in 0..150{b.distance(Vec3::X*0.5,true)}
        b.change(30,12,false);assert_eq!(b.gear.0[0],12);
    }
    #[test]
    fn xp_curve_slows_bursts_without_locking_the_workshop(){
        let mut b=Battle::new(0,Gear::default());
        for cost in [10,19,32,49,70]{
            assert_eq!(b.gear.next_xp(),cost);
            let level=b.gear.0[6];
            b.reward(cost-1,0);
            assert_eq!(b.gear.0[6],level);
            b.reward(1,0);
            assert_eq!(b.gear.0[6],level+1);
        }
        let mut batch=Battle::new(0,Gear::default());
        batch.credit(45,0,12);
        assert_eq!(&batch.gear.0[3..8],&[45,0,25,4,4]);
        let cards=batch.gear.offer();
        batch.change(33,0,false);
        assert_eq!(batch.gear.offer(),cards);
        assert_eq!(&batch.gear.0[3..8],&[41,0,25,4,4]);
        assert_eq!(batch.gear.perk(0,0),1.);
        let mut out=[0.;OUTPUT_WORDS];
        batch.write_progress(&mut out);
        assert_eq!(out[107],70.);
    }
    #[test]
    fn constant_loot_does_not_starve_level_choices(){
        let mut b=Battle::new(0,Gear::default());
        b.reward(61,0);
        for expected in [3,1,2,1,2,1,2]{
            if b.gear.0[ITEM]==0{
                b.gear.offer_item(if expected==3{2}else{7},6,40);
            }
            assert_eq!(b.gear.offer().0,expected);
            assert_eq!(Battle::new(1,b.gear.clone()).gear.offer(),b.gear.offer());
            b.change(32,0,true);
        }
        assert_eq!(b.gear.offer().0,0);
    }
    #[test]
    fn deferred_cards_survive_migration_and_every_simultaneous_reward(){
        let mut b=Battle::new(0,Gear::default());
        b.gear.0[13]=1;b.gear.0[77..80].copy_from_slice(&[0,2,7]);
        b.gear.normalize();assert_eq!(b.gear.offer(),(4,[0,2,7,1]));
        b.drop_at(Vec3::Y,0,29);b.drop_at(Vec3::Y,7,6);
        b.harvest(Vec3::ZERO,0.);
        assert_eq!(b.gear.offer().0,2);
        assert_eq!(b.gear.0[7],2);
        b.change(32,0,true);assert_eq!(b.gear.0[64],6);
        for _ in 0..2{
            let cards=b.gear.offer();
            assert_eq!(cards.0,1);
            b.caches();assert_eq!(b.gear.offer(),cards);
            for i in 0..4{assert!(!cards.1[..i].contains(&cards.1[i]))}
            b.change(32,1,true);
        }
        assert_eq!(b.gear.offer(),(4,[0,2,7,1]));
        b.change(32,3,true);assert_eq!(b.gear.0[57],1);
        assert_eq!(b.gear.offer().0,0);
    }
    #[test]
    fn crowd_pressure_leaves_room_for_the_first_person_camera(){
        let mut b=Battle::new(0,Gear::default());
        for kind in [0,1,3]{b.spawn_at(kind,0.,0.);}
        for _ in 0..120{b.enemies_tick(1./120.,Vec3::ZERO)}
        for e in b.enemies{assert!(e.p.length()>=e.radius+0.68)}
    }
    #[test]
    fn mass_decides_which_end_of_a_tether_moves(){
        for kind in [0,3]{
            let mut b=Battle::new(0,Gear::default());
            b.spawn_at(kind,0.,-4.);
            let eye=Vec3::Y*1.1;
            let dir=(b.enemies[0].center()-eye).normalize();
            b.mark(eye,dir,false);
            let pull=b.pull(eye,1./120.);
            assert_eq!(pull.z<0.,kind==3);
            assert_eq!(b.enemies[0].p.z> -4.,kind==0);
        }
    }
    #[test]
    fn portals_only_link_panels_and_have_a_cooldown(){
        let mut b=Battle::new(0,Gear::default());
        b.mark(Vec3::Y,-Vec3::Y,true);
        assert!(b.gates[0].is_none());
        let w=b.scene.w;
        for (i,(z,_)) in b.scene.panels().into_iter().enumerate(){
            let d=if i==0{1.}else{-1.};
            let p=Vec3::new((w-0.8)*d,1.2+b.scene.floor(w*d,z),z);
            b.mark(p,Vec3::X*d,true);
        }
        let mut p=b.gates[0].unwrap().p-Vec3::Y;
        let mut m=Motion::new();
        let mut yaw=0.;
        b.teleport(&mut p,&mut m,&mut yaw);
        assert!(p.x<0.&&m.velocity.x>0.);
        p=b.gates[1].unwrap().p-Vec3::Y;
        b.teleport(&mut p,&mut m,&mut yaw);
        assert_eq!(b.warps,1);
    }
}
