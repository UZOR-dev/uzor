//! A mobile sound system. Two operators, a suspended bed and a cargo strap.
//! All positions are evaluated in vehicle space, including the moving ground.
use super::*;

const ORANGE:Color=[238,78,32];
const BONE:Color=[240,223,174];
const MINT:Color=[66,183,155];
const INK:Color=[22,29,44];
const SKY:Color=[107,195,232];

fn driver(w:&mut Art,p:V,side:f32,t:Motion){
    let paint=if side>0.{MINT}else{YELLOW};
    let voice=t.hits[3];
    let lean=(TAU*t.beat*0.5+side*0.39).sin();
    let head=p+V(0.055*lean,0.36+0.058*lean+0.084*voice,0.);
    w.ellipsoid(p-Y*0.14,V(0.31,0.38,0.225),paint,11);
    w.rod(p+Y*0.13,head,0.105,IRON,1);
    // Headphones lock to the skull through the entire suspension travel.
    w.ellipsoid(head,V(0.286,0.26,0.252),BONE,8);
    w.ellipsoid(head+Z*0.15,V(0.272,0.175,0.158),INK,10);
    for a in [-1.,1.]{
        w.rod(head+X*(0.255*a),head+X*(0.336*a),0.126,INK,6);
        w.rod(head+X*(0.333*a),head+X*(0.358*a),0.087,paint,2);
        let eye=head+X*(a*0.094-0.032*lean)+Z*0.3;
        let h=if (t.beat+side*0.05-1.42).abs()<0.12{0.011}else{0.05};
        w.ellipsoid(eye,V(0.021,h,0.017),[113,255,203],4);
        let shoulder=p+X*(0.236*a);
        let hand=p+V(0.161*a,0.018+if side<0.{0.045*a*lean}else{0.152*voice},0.38);
        let elbow=shoulder.mix(hand,0.55)+V(0.04*a,-0.146,0.);
        w.rod(shoulder,elbow,0.066,paint,11);
        w.rod(elbow,hand,0.055,IRON,1);
        w.ball(hand,0.084,INK,6);
    }
    for i in 0..10{
        let at=|k|head+(X*(k as f32*TAU/20.).cos()+Y*(k as f32*TAU/20.).sin())*0.31;
        w.rod(at(i),at(i+1),0.032,INK,6);
    }
    if side<0.{w.ring(p+Z*0.39,V(0.,0.38,1.),0.183,0.024,INK,6);}
    else{
        let radio=p+Z*0.384+Y*(0.152*voice);
        w.block(radio,V(0.14,0.096,0.034),ORANGE,2);
        for i in -2..=2{w.block(radio+X*(i as f32*0.048)+Z*0.04,V(0.011,0.033+voice*0.03,0.005),BONE,4);}
    }
    if t.u<0.25||t.u>=0.75{w.control(if side<0.{"Pilot"}else{"MC"},head,0.24,if side<0.{1}else{3});}
}

pub(super) fn build(w:&mut Art,t:Motion,gravity:f32,bounce:f32){
    let p=((t.u-0.32)/0.42).clamp(0.,1.);
    let height=4.*p*(1.-p)*(0.6+bounce*0.78)/(0.8+gravity*0.46);
    let impact=(t.u-0.74).max(0.);
    let bob=0.034*(t.beat*TAU).cos()-0.17*(impact*72.).sin()*(-impact*23.).exp();
    let chassis=Y*(height+bob);
    let air=t.u>=0.25&&t.u<0.75;
    let aim=chassis+V(0.,1.16,0.);
    if air{
        let yaw=0.49+p*0.86+t.turn*0.28;
        w.camera(aim+V(6.6*yaw.sin(),1.42-1.91*p,6.6*yaw.cos()),aim-Y*0.12,1.05);
    }else{
        let q=(t.u*4.).fract();
        let pan=if t.u<0.25{-0.44+0.37*q}else{0.42-0.14*q};
        let dist=if t.u<0.25{0.84+q*1.17}else{1.58-0.71*q};
        w.camera(chassis+V(pan,1.88+0.16*q,1.01+dist),chassis+V(pan,1.75,1.),1.12);
    }
    w.room(SKY);
    let road=t.u*26.;
    // Keep the horizon beyond the moving near tiles. The distant hedges
    // and cloud deck give the jump a stable reference for height.
    w.block(V(0.,-0.36,0.),V(64.,0.12,64.),[124,162,71],0);
    w.block(V(0.,-0.205,-32.),V(4.99,0.12,20.),[103,118,129],0);
    for j in -5..=5{
        let z=5.1*j as f32;
        let h=2.3+1.93*(j as f32*2.7).cos();
        w.ellipsoid(V(-23.,0.,z),V(6.5,h,6.1),[76,132,97],0);
        w.ellipsoid(V(z,0.,-24.),V(5.5,2.+0.41*h,4.),[66,137,87],0);
        if j%2==0{
            for k in -1..=1{
                let c=V(-28.,h+6.,z+1.84*k as f32);
                w.ellipsoid(c,V(2.1,if k==0{1.17}else{0.62},2.52),[225,240,240],0);
            }
        }
    }
    if air{
        for j in -5..5{
            let z=j as f32*3.1+(road%3.1);
            w.block(V(0.,-0.11,z),V(5.,0.1,1.555),[103,118,129],0);
            for s in [-1.,1.]{
                w.block(V(3.21*s,0.,z),V(0.088,0.016,0.88),BONE,8);
                w.block(V(8.*s,-0.16,z),V(3.,0.14,1.56),[104,161,67],11);
            }
        }
        let shadow=1.-height*0.15;
        w.ellipsoid(V(-0.15,0.,0.),V(1.43*shadow,0.028,2.4*shadow),[42,46,61],0);
    }
    for i in 0..20{
        let z=(i as f32*2.7+road).rem_euclid(28.)-17.;
        let x=if i%2==0{-6.2}else{7.1};
        let h=0.6+noise(i+300)*1.8;
        w.ellipsoid(V(x*1.2,-0.28,z),V(3.,h,3.),[65,149,92],0);
        w.rod(V(x,0.,z),V(x,h+1.,z),0.16,[88,75,60],7);
        w.ellipsoid(V(x,h+0.9,z),V(0.86,1.2,0.82),[66,131,75],0);
    }
    w.block(chassis+Y*0.56,V(1.04,0.17,1.94),INK,6);
    w.block(chassis+Y*0.88,V(1.08,0.22,1.89),ORANGE,2);
    w.block(chassis+V(0.,1.18,1.11),V(1.04,0.2,0.81),ORANGE,2);
    for s in [-1.,1.]{
        w.block(chassis+V(s*0.478,1.43,0.688),V(0.35,0.441,0.079),[48,65,68],11);
        w.ellipsoid(chassis+V(s*0.48,1.86,0.68),V(0.33,0.243,0.12),[48,65,68],11);
    }
    w.block(chassis+V(0.,1.69,0.322),V(1.08,0.59,0.092),MINT,2);
    w.block(chassis+V(0.,2.26,1.07),V(1.13,0.075,0.94),BONE,8);
    w.block(chassis+V(0.,1.35,1.67),V(0.97,0.055,0.16),INK,6);
    w.block(chassis+V(0.,0.63,1.96),V(1.105,0.104,0.087),BONE,1);
    for j in -3..=3{w.block(chassis+V(j as f32*0.127,0.951,1.94),V(0.046,0.13,0.017),INK,5);}
    for s in [-1.,1.]{
        driver(w,chassis+V(s*0.485,1.49,1.),s,t);
        w.rod(chassis+V(0.99*s,1.28,1.87),chassis+V(0.99*s,2.29,1.67),0.064,ORANGE,2);
        w.block(chassis+V(0.99*s,1.7,0.52),V(0.072,0.58,0.12),ORANGE,2);
        w.block(chassis+V(1.04*s,1.11,1.),V(0.046,0.23,0.67),ORANGE,2);
        w.block(chassis+V(1.086*s,1.19,0.88),V(0.012,0.04,0.127),BONE,1);
        w.rod(chassis+V(s*0.79,1.,1.92),chassis+V(s*0.79,1.,1.97),0.147,LAMP,4);
        for z in [-1.25,1.23]{
            let wheel=V(s*1.018,0.425+height*0.92,z);
            for (r,dx,col,mat) in [(0.427,0.,INK,6),(0.271,0.012,IRON,1),(0.158,0.021,BONE,8)]{
                w.rod(wheel-X*(0.15*s),wheel+X*(s*(0.164+dx)),r,col,mat);
            }
            for j in 0..5{
                let rad=road/0.425+j as f32*TAU/5.;
                w.ball(wheel+X*(0.18*s)+(Y*rad.cos()+Z*rad.sin())*0.108,0.029,DARK,1);
            }
        }
        let bin=chassis+V(0.54*s,1.76,-0.79);
        w.block(bin,V(0.49,0.72,0.89),INK,7);
        for dz in [-0.427,0.427]{
            let center=bin+V(s*0.496,-0.14,dz);
            let out=X*(0.069*s);
            w.rod(center,center+out,0.37,IRON,1);
            w.rod(center+out,center+out*1.2,0.307,INK,6);
            w.ellipsoid(center+out*1.33,V(0.045+0.079*t.hits[0],0.158,0.158),ORANGE,2);
            w.rod(center+Y*0.571,center+Y*0.571+out,0.117,MINT,10);
            if air&&s>0.{w.control("Sub",center,0.36,if dz>0.{0}else{2});}
        }
        for h in [-1.,1.]{
            let from=V(1.172*s,1.,-0.79+h*0.87)+chassis;
            let to=V(1.172*s,2.54,-0.79-h*0.87)+chassis;
            w.add(Kind::Box,(from+to)*0.5,X*0.023,(to-from)*0.5,(to-from).unit().cross(X)*0.041,YELLOW,11);
        }
    }
}
