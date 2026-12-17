//! Frame-accurate picture editing. The host chooses media, fonts and storage.
//! Source points are inclusive. Timeline intervals are half-open.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// A fixed-rate input with straight-alpha RGBA frames.
#[derive(Clone,Debug,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Native width in pixels.
    pub width: u32,
    /// Native height in pixels.
    pub height: u32,
    /// Number of available source frames.
    pub frames: u32,
}

/// A cut, overlay or typographic insert in a fixed output coordinate system.
#[derive(Clone,Debug,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    /// Stable identity independent of source and track.
    pub id: String,
    /// Larger numbers appear in front. File order breaks ties.
    pub track: u8,
    /// First display frame and exclusive end.
    pub span: [u32;2],
    /// Local offset and original length after a lossless split. Both picture
    /// timing and transform keys retain their original interpolation domain.
    pub slice: Option<[u32;2]>,
    /// Logical name of a local media source.
    pub source: Option<String>,
    /// First and last source frames. Equal points freeze, descending points reverse.
    #[serde(default)]
    pub range: [u32;2],
    /// A source rectangle in pixels, independent of placement.
    pub crop: Option<[u32;4]>,
    /// Single-line title, mutually exclusive with source.
    pub text: Option<String>,
    /// Title ink or media keyline.
    pub ink: Option<String>,
    /// Title weight.
    #[serde(default)]
    pub bold: bool,
    /// Title anchor. Defaults to centre.
    pub align: Option<String>,
    /// Rounded matte radius in composition pixels.
    #[serde(default)]
    pub radius: f64,
    /// Local frame, centre x, centre y, width (font size for titles), opacity.
    pub keys: Vec<[f64;5]>,
}

/// Resolved position at one display frame.
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Pose {
    /// Decoded source index. Titles use zero.
    pub source_frame:u32,
    /// Horizontal anchor.
    pub x:f64,
    /// Vertical centre.
    pub y:f64,
    /// Width or font size.
    pub size:f64,
    /// Overall opacity.
    pub alpha:f64,
}

impl Clip {
    /// Evaluate directly at any frame without accumulating time or rounding errors.
    pub fn at(&self, frame:u32) -> Option<Pose> {
        let [start,end]=self.span;
        if !(start..end).contains(&frame) || self.keys.is_empty(){return None;}
        let [offset,length]=self.slice.unwrap_or([0,end-start]);
        let local=(frame-start).checked_add(offset)?;
        if local>=length{return None;}
        let ticks=length.saturating_sub(1).max(1) as u64;
        let [a,b]=self.range;
        let source_frame=((a as u64*(ticks-local as u64)+b as u64*local as u64+ticks/2)/ticks) as u32;
        let i=self.keys.partition_point(|k|k[0]<=local as f64);
        let from=self.keys[i.saturating_sub(1)];
        let to=self.keys[i.min(self.keys.len()-1)];
        let t=if to[0]>from[0]{(local as f64-from[0])/(to[0]-from[0])}else{0.};
        let smooth=t*t*(3.-2.*t);
        let value=|j:usize|from[j]+(to[j]-from[j])*smooth;
        Some(Pose{source_frame,x:value(1),y:value(2),size:value(3),alpha:value(4)})
    }
}

/// A declarative timeline. File names are never supplied by a key or a title.
#[derive(Clone,Debug,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Film {
    /// Named source inventory.
    pub sources:BTreeMap<String,Source>,
    /// Picture and title layers in authoring order.
    pub clips:Vec<Clip>,
    /// Opaque background ink.
    pub paper:String,
    /// Optional second ink for a moving radial wash.
    pub glow:Option<String>,
    /// Optional ink for a fine moving contour.
    pub lines:Option<String>,
}

fn name(s:&str)->bool {
    !s.is_empty() && s.len()<=40 && s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')
}
fn color(s:&str)->bool {
    s.len()==7 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

impl Film {
    /// Check bounds and resource limits before opening any media or changing a project.
    pub fn validate(&self,total:u32)->Result<(),String>{
        if self.sources.len()>32 || self.clips.is_empty() || self.clips.len()>256
            || !color(&self.paper) || self.glow.iter().chain(&self.lines).any(|s|!color(s)){
            return Err("invalid film inventory or palette".into());
        }
        for (id,s) in &self.sources {
            if !name(id) || !(1..=4096).contains(&s.width) || !(1..=4096).contains(&s.height)
                || !(1..=216000).contains(&s.frames){return Err(format!("invalid media {id}"));}
        }
        let mut ids=BTreeSet::new();
        for c in &self.clips{
            let fail=||format!("invalid clip {}",c.id);
            let [start,end]=c.span;
            if !name(&c.id)||!ids.insert(&c.id)||start>=end||end>total||c.track>=8
                || c.keys.is_empty()||c.keys.len()>256||!(0.0..=540.).contains(&c.radius)
                || c.ink.as_ref().is_some_and(|s|!color(s)){return Err(fail());}
            let [offset,length]=c.slice.unwrap_or([0,end-start]);
            if length>216000||offset.saturating_add(end-start)>length{return Err(fail());}
            let max=match (&c.source,&c.text) {
                (Some(key),None)=>{
                    let src=self.sources.get(key).ok_or_else(fail)?;
                    if c.range.iter().any(|&p|p>=src.frames){return Err(fail());}
                    if let Some([x,y,w,h])=c.crop{
                        if w==0||h==0||x.saturating_add(w)>src.width||y.saturating_add(h)>src.height {
                            return Err(fail());
                        }
                    }
                    8192.
                }
                (None,Some(text)) if !text.is_empty() && text.len()<=512 && !text.chars().any(char::is_control)
                    && c.crop.is_none() && c.range==[0,0]
                    && matches!(c.align.as_deref(),None|Some("left"|"right"|"center"))=>320.,
                _=>return Err(fail()),
            };
            let mut last=-1.;
            for &[frame,x,y,size,alpha] in &c.keys{
                if frame.fract()!=0. || frame<=last || frame>=length as f64
                    || !(-8192.0..=8192.).contains(&x)||!(-8192.0..=8192.).contains(&y)
                    || !(1.0..=max).contains(&size)||!(0.0..=1.0).contains(&alpha){return Err(fail());}
                last=frame;
            }
        }
        Ok(())
    }
    /// Resolve visible layers back to front. Zero-opacity layers have no hit or image.
    pub fn visible(&self,frame:u32)->Vec<(&Clip,Pose)>{
        let mut clips:Vec<_>=self.clips.iter().filter_map(|c|c.at(frame).filter(|p|p.alpha>0.).map(|p|(c,p))).collect();
        clips.sort_by_key(|(c,_)|c.track);
        clips
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn clip()->Clip{
        Clip{id:"left".into(),track:0,span:[10,21],slice:None,range:[60,40],crop:None,source:Some("a".into()),
            text:None,align:None,bold:false,radius:0.,ink:None,keys:vec![[0.,0.,20.,80.,0.],[10.,50.,20.,80.,1.]]}
    }
    #[test]
    fn reverse_and_freeze_are_independent_of_seek_order(){
        let mut a=clip();
        assert_eq!(a.at(21),None);
        assert_eq!(a.at(20).unwrap().source_frame,40);
        assert_eq!(a.at(10).unwrap().source_frame,60);
        let middle=a.at(15).unwrap();
        assert_eq!((middle.x,middle.alpha,middle.source_frame),(25.,0.5,50));
        a.range=[37,37];
        assert!((10..21).all(|n|a.at(n).unwrap().source_frame==37));
    }
    #[test]
    fn simultaneous_layers_have_separate_source_clocks(){
        let mut b=clip(); b.track=1; b.id="right".into(); b.range=[10,20];
        let mut film=Film{sources:BTreeMap::from([("a".into(),Source{width:50,height:25,frames:61})]),
            clips:vec![b,clip()],paper:"#123456".into(),glow:None,lines:None};
        film.validate(21).unwrap();
        assert!(film.visible(10).is_empty());
        assert_eq!(film.visible(15).iter().map(|(_,p)|p.source_frame).collect::<Vec<_>>(),[50,15]);
        film.clips[0].range[1]=61;
        assert!(film.validate(21).is_err());
        film.clips[0].range[1]=60;
        film.clips[0].crop=Some([41,2,10,5]);
        assert!(film.validate(21).is_err());
    }
}
