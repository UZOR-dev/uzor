//! Profile fields appended after the legacy equipment record. The original 261
//! output words keep their offsets, including live combat and style telemetry.
use super::*;

pub(super) const FOURTH:usize=190;
const LEVEL_SEED:usize=191;
pub(super) const ITEM:usize=192;
const TIER:usize=193;
const ITEM_SEED:usize=194;
const XP_QUARTERS:usize=195;
const ABILITY:usize=196;
const GOAL:usize=200;
pub(super) const GOALS:[u32;12]=[20,250,10,12,20,1,15,100,15,8,10,75];
pub(super) const GEAR_WORDS:usize=GOAL+GOALS.len();
pub(super) const LIVE:usize=GEAR_WORDS+71;
pub(super) const OUTPUT_WORDS:usize=LIVE+10+GOALS.len();
pub(super) const PAID:[usize;4]=[77,78,79,FOURTH];
pub(super) fn output_index(i:usize)->usize{
    match i{0..=55=>i,56..=189=>i+56,_=>i+71}
}

pub(super) fn field_limit(i:usize)->u32{
    match i{
        FOURTH=>7,LEVEL_SEED|ITEM_SEED=>16_000_000,ITEM=>26,TIER=>7,XP_QUARTERS=>3,
        196..=199=>5,_=>GOALS[i-GOAL]
    }
}
fn pick(seed:&mut u32,len:usize)->usize{
    *seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed>>8) as usize%len
}
fn item_slot(k:u32)->usize{
    drop_gun(k).map_or_else(||64+(k-7)as usize,|w|grade(w as usize))
}
fn upgrade(i:u32)->(usize,u32){
    match i{0..=3=>(8+i as usize,60),4..=11=>(56+(i-4)as usize,10),_=>(ABILITY+(i-12)as usize,5)}
}
impl Gear{
    pub(super) fn normalize(&mut self){
        if !(2..=14).contains(&self.0[ITEM])&&drop_gun(self.0[ITEM]).is_none()||self.0[TIER]==0{
            self.0[ITEM..=ITEM_SEED].fill(0);
        }
        // Keep all three existing paid cards when upgrading a v11 profile.
        if self.0[13]>0{
            let mut used=[false;8];
            for index in PAID{
                let id=self.0[index] as usize;
                if used[id]||self.0[56+id]>=10{
                    let Some(next)=(0..8).find(|&j|!used[j]&&self.0[56+j]<10)else{
                        self.0[13]=0;self.0[4]+=1;break
                    };
                    self.0[index]=next as u32;
                }
                used[self.0[index] as usize]=true;
            }
        }
        if !self.unlocked(self.0[0]){self.0[0]=0}
    }
    pub(super) fn ability(&self,i:usize)->f32{self.0[ABILITY+i] as f32}
    pub(super) fn unlocked(&self,id:u32)->bool{
        id==0||(id<LOADOUT.len() as u32&&self.0[GOAL+id as usize-1]>=GOALS[id as usize-1])
    }
    pub(super) fn count(&mut self,id:usize,n:u32)->bool{
        let at=&mut self.0[GOAL+id-1];
        let before=*at;
        *at=(*at+n).min(GOALS[id-1]);
        before!=*at
    }
    // Early thresholds are 10, 19, 32, 49, 70. Soften the curve after 8
    // promotions. Spending souls in the workshop never consumes earned XP.
    pub(super) fn next_xp(&self)->u32{
        let n=self.0[6];
        10+7*n+2*n*n.min(8)
    }
    pub(super) fn add(&mut self,souls:u32,gold:u32,quarters:u32){
        self.0[3]+=souls;self.0[4]+=gold;
        let xp=souls*quarters+self.0[XP_QUARTERS];
        self.0[XP_QUARTERS]=xp%4;
        self.0[5]+=xp/4;
        if self.0[7]==0{self.0[LEVEL_SEED]=self.0[15]}
        while self.0[5]>=self.next_xp(){
            self.0[5]-=self.next_xp();
            self.0[6]+=1;self.0[7]+=1;
        }
    }
    pub(super) fn offer_item(&mut self,kind:u32,tier:u32,seed:u32){
        self.0[ITEM..=ITEM_SEED].copy_from_slice(&[kind,tier,seed]);
    }
    // A card is identified by its position, never by a client-supplied upgrade.
    // Reconstruct from the pending seed without advancing the simulation RNG.
    pub(super) fn offer(&self)->(u32,[u32;4]){
        let mut cards=[0;4];
        // Alternate loot and levels under continuous pickup. Only claiming a
        // reward changes the turn, so reopening and reloading keep the order.
        let done=self.0[6]-self.0[7];
        if self.0[ITEM]!=0&&(self.0[7]==0||(done+self.0[14])%2==0){
            let gun=drop_gun(self.0[ITEM]).is_some();
            let mut seed=self.0[ITEM_SEED];
            cards[0]=self.0[ITEM];
            let mut pool=[0;16];
            let mut len=0;
            for k in 2..=26{
                if k!=15&&drop_gun(k).is_some()==gun&&k!=cards[0]{pool[len]=k;len+=1}
            }
            for card in &mut cards[1..]{
                let j=pick(&mut seed,len);
                *card=pool[j];len-=1;pool.swap(j,len);
            }
            return (if gun{3}else{2},cards)
        }
        if self.0[7]>0{
            let mut seed=self.0[LEVEL_SEED]^done.wrapping_mul(104729);
            let mut n=0;
            // Include each available category. Fill the last slot from the full pool.
            for range in [0..4,4..12,12..16,0..16,0..16,0..16,0..16]{
                if n==4{break}
                let mut pool=[0;16];
                let mut len=0;
                for id in range{
                    let (at,cap)=upgrade(id);
                    let reserved=self.0[13]>0&&PAID.iter().any(|&i|self.0[i]+4==id);
                    if !reserved&&self.0[at]<cap&&!cards[..n].contains(&id){
                        pool[len]=id;len+=1
                    }
                }
                if len>0{cards[n]=pool[pick(&mut seed,len)];n+=1;}
            }
            // Maxed profiles can still exchange a level for supplies.
            for (i,card) in cards[n..].iter_mut().enumerate(){*card=16+i as u32}
            for i in 1..4{cards.swap(i,pick(&mut seed,i+1))}
            return (1,cards)
        }
        if self.0[13]>0{return (4,PAID.map(|i|self.0[i]))}
        (0,cards)
    }
    pub(super) fn choose(&mut self,i:usize)->bool{
        let (kind,cards)=self.offer();
        if i>=4||kind!=1{return false}
        let id=cards[i];
        match id{
            16=>self.0[3]+=20,17=>self.0[4]+=1,
            18=>self.0[3]+=12,19=>{self.0[3]+=5;self.0[4]+=1},
            _=>self.0[upgrade(id).0]+=1
        }
        self.0[7]-=1;true
    }
}
impl Style{
    pub(super) fn rank(&self)->usize{
        [3,6,9,12,16,20,25].iter().filter(|&&threshold|self.streak>=threshold).count()
    }
    pub(super) fn quarters(&self)->u32{[4,5,6,7,8,9,10,12][self.rank()]}
    pub(super) fn lose_tempo(&mut self){
        self.streak=self.streak*2/3;
        self.ttl=if self.streak>0{1.8}else{0.};
        self.last=0;self.last_model=None;self.points=0;
    }
}
impl Battle{
    pub(super) fn limit(&self)->u32{60+10*self.level.min(5) as u32}
    pub(super) fn distance(&mut self,delta:Vec3,on_wall:bool){
        let metres=Vec2::new(delta.x,delta.z).length().min(0.6);
        for (index,id) in [2,12].into_iter().enumerate(){
            if index==1&&!on_wall{continue}
            self.travel[index]+=metres;
            let n=self.travel[index] as u32;
            self.travel[index]-=n as f32;
            if n>0&&self.gear.count(id,n){self.revision+=1}
        }
    }
    pub(super) fn claim(&mut self,i:usize)->bool{
        if i>=4{return false}
        let (kind,cards)=self.gear.offer();
        if kind==1{return self.gear.choose(i)}
        if kind==4{return self.gear.redeem(i)}
        if kind==0{return false}
        let k=cards[i];
        let tier=self.gear.0[TIER];
        let slot=item_slot(k);
        let better=tier>self.gear.0[slot];
        self.gear.0[ITEM..=ITEM_SEED].fill(0);
        if better{self.gear.0[slot]=tier}else{self.reward(1,0)}
        self.gear.0[14]+=1;
        self.loot=k;self.rarity=tier;self.events|=8;
        self.notice(if better{7}else{8});
        true
    }
    pub(super) fn write_progress(&self,a:&mut [f32]){
        a[107]=self.gear.next_xp() as f32;
        let (kind,cards)=self.gear.offer();
        let mask=(0..LOADOUT.len() as u32).filter(|&id|self.gear.unlocked(id)).fold(0u32,|m,id|m|(1<<id));
        a[LIVE..LIVE+6].copy_from_slice(&[self.limit() as f32,(self.limit() as f32-self.age).max(0.),
            self.style.quarters() as f32*0.25,self.style.rank() as f32,mask as f32,kind as f32]);
        a[LIVE+6..LIVE+10].copy_from_slice(&cards.map(|id|id as f32));
        a[LIVE+10..].copy_from_slice(&GOALS.map(|g|g as f32));
    }
}
