//! Pixel evidence independent of the recipe. A thin seam is a local extremum
//! against both neighbours, repeated along a substantial part of one axis.
use super::{bundle::Image,json,Value};

pub(super) fn analyze(image:&Image)->Value{
    let Image(data,w,h)=image;
    let (w,h)=(*w as usize,*h as usize);
    let gray=data.chunks_exact(4).map(|p|{
        let lum=(p[0] as u32*54+p[1] as u32*183+p[2] as u32*19)>>8;
        ((lum*p[3] as u32)/255) as i16
    }).collect::<Vec<_>>();
    let mut left=vec![0u32;w];let mut right=vec![0u32;w];
    let mut x_count=vec![0;w];let mut y_count=vec![0;h];
    let mut edges=[0u32;192];
    let thin=|v:i16,a:i16,b:i16|(v-a.max(b)>=9||a.min(b)-v>=9)&&(a-b).abs()<=18;
    for y in 1..h.saturating_sub(1){
        for x in 1..w.saturating_sub(1){
            let i=y*w+x;let v=gray[i];
            let u=gray[i-1];
            if y>=5&&y+5<h&&(v-u).abs()>60&&v.max(u)>=160{
                // Require a continuous step instead of counting vertical glyphs.
                let sign=(v-u).signum();
                if (i-5*w..=i+5*w).step_by(w).all(|j|(gray[j]-gray[j-1])*sign>60){
                    if sign>0{left[x]+=1}else{right[x]+=1}
                }
            }
            if thin(v,gray[i-1],gray[i+1]){x_count[x]+=1;}
            if thin(v,gray[i-w],gray[i+w]){y_count[y]+=1;}
            if (v-gray[i-1]).abs().max((v-gray[i-w]).abs())>=28{edges[(y*12/h)*16+x*16/w]+=1;}
        }
    }
    let lines=|hist:&[usize],n:usize|{
        let mut peaks=hist.iter().enumerate().filter(|(_,count)|**count>=n.div_ceil(3)).collect::<Vec<_>>();
        peaks.sort_by_key(|(i,c)|(std::cmp::Reverse(**c),*i));
        peaks.into_iter().take(24).map(|(i,c)|json!({"position":i,"coverage":*c as f64/n as f64})).collect::<Vec<_>>()
    };
    let peak=|counts:&[u32]|counts.iter().enumerate().max_by_key(|(_,n)|**n)
        .filter(|(_,n)|**n>=20).map(|(i,_)|i);
    // Only return a candidate when both edges bound a sustained light region.
    let light_rect=peak(&left).zip(peak(&right)).and_then(|(a,b)|{
        if b<a+32{return None}
        // A horizontal rule, caption or a dark storyboard row may split a
        // single sheet. Join sustained runs across narrow gaps. Isolated
        // glyph rows outside the sheet must not extend its bounds.
        let mut best=(0,0);
        let mut segment=None;
        let mut from=0;
        let mut end=0;
        for y in 0..=h{
            let lit=y<h&&gray[y*w+a..y*w+b].iter().filter(|v|**v>=160).count()*2>=b-a;
            if lit{segment.get_or_insert(y);continue}
            if let Some(start)=segment.take(){
                if y-start<3{continue}
                if end==0||start-end>12{from=start;}
                end=y;
                if end-from>best.1{best=(from,end-from);}
            }
        }
        (best.1>=30).then_some([a,best.0,b-a,best.1])
    });
    json!({"light_rect":light_rect,"size":[w,h],"x":lines(&x_count,h),"y":lines(&y_count,w),
        "edge_density":edges.iter().sum::<u32>() as f64/(w*h) as f64,
        "grid":edges.map(|v|v as f64*192./(w*h) as f64).as_slice()})
}

/// Compare the spatial distribution of strong edges, not text identity or style.
/// The normalized difference sums to zero. A blank side supplies no evidence.
pub(super) fn compare(reference:&Value,image:&Value)->Value{
    let norm=|v:&Value|{
        let values=v["grid"].as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<_>>>()?;
        let sum=values.iter().sum::<f64>();
        if sum<=0.||values.len()!=192{return None}
        Some(values.into_iter().map(|n|n/sum).collect::<Vec<_>>())
    };
    let (Some(a),Some(b))=(norm(reference),norm(image))else{return Value::Null};
    let delta=b.iter().zip(&a).map(|(x,y)|x-y).collect::<Vec<_>>();
    json!({"cols":16,"rows":12,"distance":delta.iter().map(|x|x.abs()).sum::<f64>()*0.5,"delta":delta})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn distinguishes_a_hairline_from_a_color_boundary(){
        let mut pixels=Vec::new();
        for _ in 0..36{for x in 0..48{
            let l=if x==18{70}else if x<30{40}else{140};
            pixels.extend_from_slice(&[l,l,l,255]);
        }}
        let r=analyze(&Image(pixels,48,36));
        assert_eq!(compare(&r,&r)["distance"],0.);
        assert!(compare(&r,&json!({"grid":vec![0;192]})).is_null());
        let mut sheet=vec![];
        for y in 0..90{for x in 0..84{
            let l=if (10..74).contains(&x)&&(7..82).contains(&y)&&!(21..28).contains(&y)&&y!=65{225}else{34};
            sheet.extend_from_slice(&[l,l,l,255]);
        }}
        assert_eq!(analyze(&Image(sheet,84,90))["light_rect"],json!([10,7,64,75]));
        assert_eq!(r["x"].as_array().unwrap().len(),1);assert_eq!(r["x"][0]["position"],18);
        assert!(r["y"].as_array().unwrap().is_empty());
    }
}
