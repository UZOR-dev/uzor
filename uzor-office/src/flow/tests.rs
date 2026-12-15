use super::{ease::blend, edges::span, pick::pick, projection::project};

fn close(a:f64,b:f64) {
    assert!((a-b).abs() <= 1e-9, "{a} vs {b}");
}
#[test]
fn horizontal_inverse_uses_screen_space() {
    for i in 0..=4096 {
        let t=i as f64/4096.;
        let x=t*(1.29+t*(-0.87+0.58*t));
        let want=t*t*(3.-2.*t);
        assert!((blend(x).unwrap()-want).abs()<=1e-12);
    }
    for x in [0.,0.5,1.] { assert_eq!(blend(x),Some(x)); }
}
#[test]
fn invalid_inputs_have_no_target() {
    for x in [f64::NAN,f64::INFINITY,f64::NEG_INFINITY,-1.,1.001] {
        assert_eq!(blend(x),None);
        assert_eq!(span([0.,1.,0.,1.],x),None);
        assert_eq!(pick(&[[0.,1.,0.,1.]],x,0.5),None);
    }
    for x in [f64::NAN,f64::INFINITY,f64::NEG_INFINITY,-1_000_001.,1_000_001.] {
        assert_eq!(span([x,1.,2.,3.],0.5),None);
        assert_eq!(pick(&[[0.,1.,0.,1.]],0.5,x),None);
    }
}
#[test]
fn boundaries_and_interpolation() {
    let v=[-999999.9,1000000.,0.00001,0.00005];
    assert_eq!(span(v,0.),Some([v[0],v[1]]));
    assert_eq!(span(v,1.),Some([v[2],v[3]]));
    assert_eq!(span([-1.,1.,3.,5.],0.5),Some([1.,3.]));
    assert_eq!(span([1.,0.,2.,3.],0.25),None);
    assert_eq!(span([0.,1.,3.,2.],0.75),None);
}
#[test]
fn shared_edges_and_overlapping_bands() {
    let b=[[0.,10.,10.,20.],[10.,20.,20.,30.],[1.,0.,1.,2.],[8.,11.,12.,16.]];
    assert_eq!(pick(&b,0.,0.),Some(0));
    assert_eq!(pick(&b,0.,10.),Some(3));
    assert_eq!(pick(&b[..2],0.,10.),Some(1));
    assert_eq!(pick(&b,0.5,10.),Some(3));
    assert_eq!(pick(&b,1.,30.),None);
    assert_eq!(pick(&b,1.,25.),Some(1));
    assert_eq!(pick(&[[0.;4]],0.,0.),None);
}
#[test]
fn projection_has_no_lost_rows_or_gaps() {
    let rows=project(&[3,0,1,0],100.,10.,20.).unwrap();
    assert_eq!(rows,vec![[0.,75.,1.5,18.5],[75.,75.,30.,30.],[75.,100.,41.5,58.5],[100.,100.,70.,70.]]);
    for v in rows.windows(2) {assert_eq!(v[0][1],v[1][0]);}
    assert_eq!(pick(&rows,0.,75.),Some(2));
    assert_eq!(pick(&rows,1.,30.),None);
}
#[test]
fn maximum_inputs_do_not_overflow() {
    let v=vec![u32::MAX;100000];
    let rows=project(&v,25000.,-1.,9.).unwrap();
    assert_eq!(rows.len(),100000);
    assert_eq!(rows[99999][1],25000.);
    assert_eq!(rows[0][0],0.);
    for (i,b) in rows.iter().enumerate() {
        close(b[0],0.25*i as f64);
        close(b[1],0.25*(i+1) as f64);
        close(b[2],i as f64*9.-1.125);
        close(b[3],i as f64*9.-0.875);
    }
}
#[test]
fn invalid_projects_are_rejected() {
    for (values,h,f,s) in [
        (vec![0,0],1.,0.,1.),(vec![],1.,0.,1.),(vec![1],0.,0.,1.),
        (vec![1],1.,0.,0.),(vec![1],1.,0.,-1.),(vec![1],1.,f64::NAN,1.),
        (vec![1],1.,1e6,1.),(vec![1;100001],1.,0.,0.5),(vec![1],f64::INFINITY,0.,1.),
        (vec![1,0],1.,0.,f64::NAN),(vec![1],1.,0.,1e6+1.),(vec![0,1],1.,-1e6,2e6),
    ] {assert!(project(&values,h,f,s).is_none());}
}
#[test]
fn paint_and_input_agree_away_from_axis_endpoints() {
    let rows=project(&[36,26,18,12,8],194.,-29.,63.).unwrap();
    for i in 0..=100 {
        let t=i as f64/100.;
        let x=t*(1.29+t*(-0.87+0.58*t));
        let k=t*t*(3.-2.*t);
        for (j,[a,b,c,d]) in rows.iter().copied().enumerate(){
            let y=0.5*((a+b)*(1.-k)+(c+d)*k);
            assert_eq!(pick(&rows,x,y),Some(j));
        }
    }
}

// Added after one lead challenged the arithmetic of constant edges.
// Keep the original eight gates distinct from this exploratory regression.
#[test]
fn flat_seams_are_invariant_under_horizontal_motion() {
    assert_eq!(span([0.,3.,0.,3.],0.002),Some([0.,3.]));
    for i in 0..=1000 {
        let x=i as f64/1000.;
        assert_eq!(pick(&[[0.,3.,0.,3.]],x,3.),None,"lower edge at x={x}");
        assert_eq!(pick(&[[3.,8.,3.,8.]],x,3.),Some(0),"upper edge at x={x}");
    }
}

#[test]
fn rounded_width_cannot_exceed_the_cap() {
    // At a large offset both edges can round outwards. A very small pitch
    // exercises the same error at an ordinary origin.
    for (first,stride) in [(786432.,1.), (1.,2.0_f64.powi(-51)), (1.,0.1), (-153.3,1.)] {
        let row=project(&[1],1.,first,stride).unwrap()[0];
        assert!(row[2]<=first && first<=row[3]);
        assert!(row[3]-row[2]<=stride*0.85,"{row:?} at pitch {stride}");
    }
}
