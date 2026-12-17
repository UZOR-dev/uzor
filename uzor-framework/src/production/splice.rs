//! Unit-independent non-destructive edits for audio samples and video frames.
//! All intervals are half-open. The caller supplies immutable source maps.

/// The clipboard can belong to a different revision of the project.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Edit {
    /// Leave a gap, preserving the original duration.
    Lift,
    /// Close the gap by shifting subsequent material left.
    Ripple,
    /// Replace the destination without shifting following material.
    Overwrite,
    /// Make room at the destination, preserving the entire tail.
    Insert,
    /// Reorder a part of this timeline by rotating the intervening range.
    Move,
}

/// One interval in the output, addressing the previous state or the clipboard.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Piece {
    /// Selects the clipboard when true.
    pub external:bool,
    /// First source position.
    pub first:u32,
    /// Exclusive source boundary.
    pub end:u32,
    /// First output position.
    pub at:u32,
}
impl Piece {
    /// Map a source clip to (destination start, destination end, source offset).
    pub fn intersect(&self,start:u32,end:u32)->Option<(u32,u32,u32)>{
        let l=self.first.max(start);
        let r=self.end.min(end);
        if r<=l{return None;}
        Some((self.at.checked_add(l-self.first)?,self.at.checked_add(r-self.first)?,l-start))
    }
}
/// Construct a monotone set of nonoverlapping output spans. `source` is the
/// length of the material at copy time, possibly longer than the current edit.
pub fn plan(edit:Edit,total:u32,source:u32,[a,b]:[u32;2],dst:u32)->Result<Vec<Piece>,&'static str>{
    use Edit::*;
    if a>=b||b>source||dst>total{return Err("range outside timeline");}
    if matches!(edit,Lift|Ripple|Move)&&b>total{return Err("range outside source");}
    let len=b-a;
    let base=|first,end,at|Piece{external:false,first,end,at};
    let part=Piece{external:matches!(edit,Overwrite|Insert),first:a,end:b,at:dst};
    let mut pieces=match edit{
        Lift=>vec![base(0,a,0),base(b,total,b)],
        Ripple=>vec![base(0,a,0),base(b,total,a)],
        Insert|Overwrite|Move=>{
            let after=dst.checked_add(len).ok_or("edit overflow")?;
            match edit{
                Insert=>{
                    total.checked_add(len).ok_or("insert overflow")?;
                    vec![base(0,dst,0),part,base(dst,total,after)]
                }
                Overwrite=>vec![base(0,dst,0),part,base(after,total,after)],
                Move if after>total=>return Err("move exceeds timeline"),
                Move if dst<a=>vec![base(0,dst,0),part,base(dst,a,after),base(b,total,b)],
                Move if dst>a=>vec![base(0,a,0),base(b,after,a),part,base(after,total,after)],
                _=>return Err("already at this position"),
            }
        }
    };
    pieces.retain(|p|p.first<p.end);
    Ok(pieces)
}

/// Logical end of one lane. Inserting in a shorter lane must not keep
/// growing the longest one by the same amount after a ripple cut.
pub fn extent(edit:Edit,end:u32,[a,b]:[u32;2],dst:u32)->Result<u32,&'static str>{
    use Edit::*;
    let len=b.checked_sub(a).filter(|n|*n!=0).ok_or("empty edit")?;
    match edit{
        Lift=>Ok(end),
        Ripple=>Ok(end-end.min(b).saturating_sub(a)),
        Insert=>end.max(dst).checked_add(len).ok_or("lane overflow"),
        Overwrite=>Ok(end.max(dst.checked_add(len).ok_or("lane overflow")?)),
        Move=>Ok((end-end.min(b).saturating_sub(a)).max(dst).checked_add(len).ok_or("lane overflow")?),
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_insert_after_ripple_uses_the_old_source_extent(){
        let src=b"ABCDEFGH";
        let cut=plan(Edit::Ripple,8,8,[3,7],3).unwrap();
        let short:Vec<u8>=cut.iter().flat_map(|p|src[p.first as usize..p.end as usize].iter().copied()).collect();
        assert_eq!(&short,b"ABCH");
        let mut out=[0;8];
        for p in plan(Edit::Insert,4,8,[3,7],3).unwrap(){
            let bytes=if p.external{&src[..]}else{&short[..]};
            out[p.at as usize..(p.at+p.end-p.first) as usize].copy_from_slice(&bytes[p.first as usize..p.end as usize]);
        }
        assert_eq!(&out,src);
        assert_eq!(extent(Edit::Ripple,8,[3,7],3),Ok(4));
        assert_eq!(extent(Edit::Insert,4,[3,7],3),Ok(8));
        assert!(plan(Edit::Insert,u32::MAX,1,[0,1],1).is_err());
    }
}
