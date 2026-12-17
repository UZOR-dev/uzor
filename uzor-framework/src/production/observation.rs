//! Compact, stateless observations of a composited RGBA frame. Measurements
//! are in display space so desktop captures and decoded footage are comparable.
use std::collections::VecDeque;

/// Width of the row-major tile map.
pub const COLS:usize=24;
/// Height of the row-major tile map.
pub const ROWS:usize=14;
const N:usize=COLS*ROWS;

/// An aligned region in tile coordinates, with inclusive start and exclusive end.
#[derive(Clone,Debug)]
pub struct Region{
    /// Left, top, right, bottom.
    pub bounds:[usize;4],
    /// Count of active tiles in this connected component.
    pub tiles:usize,
    /// Sum of colour and detail differences in this region.
    pub mass:u32,
    /// Index of the tile with the highest difference.
    pub peak:usize,
}

/// Four bytes per tile, mean RGB and average local edge contrast.
pub struct Grid(pub [[u8;4];N]);

impl Grid {
    /// Summarize the displayed, tightly packed RGBA bitmap. Alpha is already
    /// composited. Pairs straddling a tile boundary count toward its first tile.
    pub fn from_rgba(rgba:&[u8],w:usize,h:usize)->Option<Self>{
        if w<COLS||h<ROWS||w.checked_mul(h)?.checked_mul(4)?!=rgba.len(){return None;}
        let mut out=[[0;4];N];
        let luma=|p:usize|(54*rgba[p] as i32+183*rgba[p+1] as i32+19*rgba[p+2] as i32)>>8;
        for (i,tile) in out.iter_mut().enumerate(){
            let (x,y)=(i%COLS,i/COLS);
            let mut sum=[0u64;4];
            let mut n=0;
            for row in y*h/ROWS..(y+1)*h/ROWS {
                for col in x*w/COLS..(x+1)*w/COLS{
                    let p=(row*w+col)*4;
                    n+=1;
                    for k in 0..3{sum[k]+=rgba[p+k] as u64;}
                    let v=luma(p);
                    if row+1<h{sum[3]+=v.abs_diff(luma(p+w*4)) as u64;}
                    if col+1<w{sum[3]+=v.abs_diff(luma(p+4)) as u64;}
                }
            }
            sum[3]/=2;
            *tile=sum.map(|v|((v+n/2)/n) as u8);
        }
        Some(Self(out))
    }

    /// Compare RGB and edge energy at a fixed scale. Isoluminant changes count.
    pub fn difference(&self,other:&Self)->[u8;N]{
        std::array::from_fn(|i|{
            let (a,b)=(self.0[i],other.0[i]);
            let rgb=(0..3).map(|k|a[k].abs_diff(b[k]) as u16).sum::<u16>()/3;
            rgb.saturating_add(2*a[3].abs_diff(b[3]) as u16).min(255) as u8
        })
    }

    /// Four-connected components, strongest first. Adjacency never wraps rows.
    pub fn regions(map:&[u8;N],threshold:u8)->Vec<Region>{
        let mut pending=map.map(|v|v>=threshold.max(1));
        let mut result=Vec::new();
        for seed in 0..N{
            if !pending[seed]{continue;}
            let mut r=Region{bounds:[COLS,ROWS,0,0],tiles:0,mass:0,peak:seed};
            let mut queue=VecDeque::from([seed]);
            pending[seed]=false;
            while let Some(i)=queue.pop_front(){
                let (x,y)=(i%COLS,i/COLS);
                let b=&mut r.bounds;
                b[0]=b[0].min(x);b[1]=b[1].min(y);b[2]=b[2].max(x+1);b[3]=b[3].max(y+1);
                r.tiles+=1;
                r.mass+=map[i] as u32;
                if map[i]>map[r.peak]{r.peak=i;}
                for j in [i.wrapping_sub(COLS),i.wrapping_sub(1),i+1,i+COLS]{
                    if j<N && (j%COLS).abs_diff(x)<=1 && pending[j]{
                        pending[j]=false;
                        queue.push_back(j);
                    }
                }
            }
            result.push(r);
        }
        result.sort_by_key(|r|std::cmp::Reverse(r.mass));
        result
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn keeps_chroma_changes_and_does_not_wrap_rows(){
        assert!(Grid::from_rgba(&[],COLS,ROWS).is_none());
        let a=Grid::from_rgba(&[0;N*4],COLS,ROWS).unwrap();
        let mut b=Grid(a.0);
        b.0[COLS-1]=[60,0,0,0];
        b.0[COLS]=[0,90,0,0];
        b.0[COLS+1]=[0,60,0,0];
        let map=b.difference(&a);
        let r=Grid::regions(&map,20);
        assert_eq!(r.len(),2);
        assert_eq!((r[0].bounds,r[0].tiles,r[0].mass,r[0].peak),([0,1,2,2],2,50,COLS));
        assert!(Grid::regions(&a.difference(&a),0).is_empty());
    }
}
