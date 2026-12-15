//! Normalized ink, addressable snapshots and the Uzor typesetting interchange.
//! No mutable record is stored in this layer. A host resolves opaque source ids.
use serde::{Serialize,Deserialize};

#[derive(Default,Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="lowercase")]
pub enum Tool{ #[default] Pen, Arrow, Box, Line }
pub type Point=[f32;2];

#[derive(Default,Clone,Debug,Serialize,Deserialize)]
pub struct Stroke {
    pub tool:Tool,
    pub points:Vec<Point>,
}
impl Stroke {
    pub fn push(&mut self,x:f32,y:f32){
        if !x.is_finite() || !y.is_finite(){return}
        let p=[x.clamp(0.,1.),y.clamp(0.,1.)];
        if self.points.last()==Some(&p){return}
        if self.tool!=Tool::Pen && self.points.len()>1 {self.points.truncate(1)}
        if self.points.len()<16384 {self.points.push(p)}
    }
    /// Return polylines in host coordinates with constant-size arrowheads.
    pub fn paths(&self,width:f32,height:f32)->Vec<Vec<Point>>{
        let points:Vec<Point>=self.points.iter().map(|[x,y]|[x*width,y*height]).collect();
        let (Some(&[x,y]),Some(&[u,v]))=(points.first(),points.last()) else{return vec![]};
        if points.len()==1 {return vec![vec![[x,y],[x+0.5,y+0.5]]]}
        match self.tool {
            Tool::Pen|Tool::Line=>vec![points],
            Tool::Box=>vec![vec![[x,y],[u,y],[u,v],[x,v],[x,y]]],
            Tool::Arrow=>{
                let d=(v-y).atan2(u-x);
                let r=(v-y).hypot(u-x).min(14.);
                let wing=|a:f32|[u-r*(d+a).cos(),v-r*(d+a).sin()];
                vec![points,vec![wing(-0.49),[u,v],wing(0.49)]]
            }
        }
    }
}
#[derive(Default,Clone,Debug,Serialize,Deserialize)]
#[serde(default)]
pub struct Slide {
    pub title:String,
    pub caption:String,
    pub source:String,
    pub asset:String,
}
#[derive(Default,Clone,Debug,Serialize,Deserialize)]
#[serde(default)]
pub struct Deck {
    pub slides:Vec<Slide>,
}
fn literal(s:&str)->String{
    s.chars().take(240).map(|c|if c.is_control()||"[](){}|#*!:<>".contains(c){' '}else{c}).collect::<String>().trim().to_owned()
}
impl Deck {
    pub fn move_slide(&mut self,from:usize,to:usize)->bool{
        if from>=self.slides.len()||to>=self.slides.len(){return false}
        let s=self.slides.remove(from);
        self.slides.insert(to,s);
        true
    }
    /// An asset is a sibling PNG, never a caller-provided absolute path or URL.
    pub fn press(&self)->String{
        self.slides.iter().enumerate().map(|(i,s)|{
            let mut md=format!("# {} · {}\n\n",i+1,literal(&s.title));
            if s.asset.ends_with(".png") && s.asset.bytes().all(|c|c.is_ascii_alphanumeric()||b"_-.".contains(&c)) {
                md.push_str(&format!("![figure]({}){{height=338}}\n\n",s.asset))
            }
            md.push_str(&literal(&s.caption));
            md
        }).collect::<Vec<_>>().join("\n\n---\n\n")
    }
}
