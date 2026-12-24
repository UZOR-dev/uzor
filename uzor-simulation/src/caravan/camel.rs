use super::*;
use motion::{BIT,LANTERN,LIMBS,charm_at,hem};

pub(super) fn build(f:&mut Form,r:&Skeleton){
    let h=r.head;
    f.loft(Fur,1,24,&[
        (218.,666.,0.,0.,0.),(231.,666.,0.,65.,73.),(281.,650.,0.,112.,112.),
        (371.,649.,0.,140.,142.),(462.,649.,0.,178.,151.),(554.,651.,0.,178.,154.),
        (657.,661.,0.,149.,137.),(720.,668.,0.,124.,127.),(780.,673.,0.,89.,92.),
        (821.,672.,0.,0.,0.)],|_,p|Bind::blend(r.body,r.chest,(p.x-490.)/170.));
    // Broad base rises into a narrower S curve under the jaw.
    f.loft(Fur,0,20,&[
        (610.,666.,0.,112.,117.),(694.,679.,0.,118.,123.),(792.,681.,0.,92.,98.),
        (851.,649.,0.,80.,85.),(901.,592.,0.,67.,74.),(928.,512.,0.,59.,63.),
        (948.,450.,0.,61.,62.),(978.,387.,0.,65.,59.),(995.,354.,0.,34.,42.)],
        |u,_|Bind::chain(&[r.chest,r.neck[0],r.neck[1],r.neck[2],r.head],u));
    for i in 0..15{
        let u=i as f32/14.;
        let id=if i<7{r.neck[2]}else{r.neck[1]};
        let p=v(897.-50.*u-59.*u*u,377.+226.*u,0.);
        f.link(id,if i%3==0{Mane}else{Fur},p+v(13.,-11.,0.),p+v(-17.-(i%4) as f32*2.,33.,-2.),15.,0.);
    }
    f.volume(h,Fur,1,&[
        (908.,384.,0.,0.,0.),(930.,390.,0.,51.,52.),(969.,386.,0.,73.,70.),
        (1008.,384.,0.,68.,71.),(1042.,377.,0.,52.,58.),(1098.,374.,0.,43.,51.),
        (1139.,376.,0.,42.,53.),(1166.,383.,0.,33.,40.),(1179.,384.,0.,0.,0.)]);
    f.ell(h,Down,v(1122.,394.,0.),v(57.,26.,53.),-0.06);
    f.ell(h,Down,v(996.,427.,0.),v(58.,30.,50.),-0.14);
    for (i,s) in [1.,-1.].into_iter().enumerate(){
        let ear=r.ears[i];
        f.volume(ear,Fur,0,&[(958.,363.,42.*s,13.,13.),(939.,341.,58.*s,21.,12.),
            (927.,320.,71.*s,15.,9.),(916.,301.,82.*s,0.,0.)]);
        f.line(ear,Mane,&[(954.,357.,54.*s,2.),(941.,338.,70.*s,10.),(920.,309.,84.*s,0.)]);
        // Almond lids, canthus, brow and split lip wrap the muzzle.
        f.ell(h,Mane,v(1018.,360.,66.*s),v(25.,11.,7.),-0.16);
        f.ell(h,Ink,v(1021.,362.,71.*s),v(14.,9.,6.),-0.2);
        f.ball(h,Cream,v(1026.,359.,77.*s),v(3.,3.,1.8));
        f.line(h,Ink,&[(985.,353.,69.*s,0.),(1001.,358.,72.*s,2.4),(1020.,355.,74.*s,4.),
            (1039.,348.,61.*s,1.),(1045.,342.,55.*s,0.)]);
        f.line(h,Down,&[(999.,339.,53.*s,0.),(1021.,343.,62.*s,6.),(1044.,335.,44.*s,0.)]);
        f.ell(h,Mane,v(1139.,357.,45.*s),v(17.,8.,7.),0.32);
        f.ell(h,Ink,v(1141.,357.,49.*s),v(14.,4.8,4.),0.33);
        f.line(h,Ink,&[(1080.,392.,44.*s,0.),(1094.,389.,49.*s,2.),
            (1127.,395.,54.*s,2.3),(1154.,396.,47.*s,2.3),(1175.,393.,19.*s,1.4),(1178.,392.,0.,1.7)]);
        f.line(h,Leather,&[(935.,359.,56.*s,7.),(956.,390.,75.*s,9.),(1002.,406.,79.*s,8.5),
            (1051.,412.,84.*s,9.),(1070.,362.,61.*s,8.),(1083.,338.,41.*s,8.),(1089.,331.,0.,8.)]);
        f.line(h,Leather,&[(1052.,411.,84.*s,8.),(1054.,423.,45.*s,8.),(1058.,427.,0.,8.)]);
        for j in 0..6{
            let u=j as f32/5.;
            f.ball(h,Brass,v(956.+76.*u,391.+19.*u.sqrt(),(82.+9.*u)*s),V::splat(4.));
        }
        let bit=BIT*v(1.,1.,s);
        f.ball(h,Brass,bit,v(18.,19.,12.));
        f.ball(h,Jade,bit+v(0.,0.,12.*s),V::splat(8.));
        f.line(h,Brass,&[(1051.,411.,86.*s,4.),(1040.,426.,81.*s,3.),(1015.,442.,65.*s,2.)]);
    }
    let rein:Vec<_>=r.reins.iter().map(|&id|{let p=r.joints[id].pivot;(p.x,p.y,p.z,5.3,5.3)}).collect();
    f.loft(Leather,0,8,&rein,|u,_|Bind::chain(&r.reins,u));
    f.loft(Brass,0,6,&rein.iter().map(|&(x,y,z,_,_)|(x,y,z+4.8,1.7,1.7)).collect::<Vec<_>>(),|u,_|Bind::chain(&r.reins,u));
    // The saddle, girths and hanging jewellery occupy separate depth layers.
    for i in 0..5{
        let a=charm_at(i);
        let id=r.charm[i];
        if i>0 {f.link(r.neck[0],Leather,charm_at(i-1),a,6.,6.)}
        f.link(id,Brass,a,a+V::Y*27.,3.,3.);
        f.gem(id,a+V::Y*31.,if i==2{22.}else{16.},if i==2{Jade}else{Gilt});
    }
    f.line(r.neck[0],Leather,&[(709.,583.,49.,8.),(715.,626.,121.,7.),(740.,685.,130.,6.),(764.,715.,115.,6.)]);
    f.line(r.neck[1],Leather,&[(917.,633.,87.,6.),(924.,618.,72.,6.),(913.,546.,44.,5.),(888.,511.,0.,4.)]);
    legs(f,r);
    f.loft(Fur,0,12,&[(251.,620.,6.,14.,20.),(217.,659.,14.,14.,13.),(203.,750.,20.,11.,10.),
        (174.,805.,26.,10.,10.),(151.,881.,42.,6.,6.)],|u,_|Bind::chain(&r.tail,u*0.84));
    for j in 0..7{
        let u=j as f32-3.;
        f.loft(if j%3==0 {Sole}else{Mane},0,8,&[(183.,783.,21.,5.,4.),
            (162.+u*4.,843.,29.+u*4.,14.,11.),(137.+u*5.,892.,40.+u*2.,9.,10.),
            (145.+u*7.,950.-u.abs()*11.,50.+u*4.,0.,0.)],|u,_|Bind::chain(&r.tail[3..],u));
    }
    blanket(f,r);
}

fn legs(f:&mut Form,r:&Skeleton){
    for (i,axes) in LIMBS.iter().enumerate(){
        let rear=i<2;
        let z=if i%2==0{95.}else{-95.};
        let [(hx,hy),(kx,ky),(ax,ay)]=*axes;
        let [a,b]=r.legs[i];
        let foot=r.feet[i];
        let x=|y:f32|hx+(kx-hx)*((y-hy)/(ky-hy));
        f.loft(Fur,2,14,&[
            (hx,hy-114.,z,0.,0.),(hx,hy-61.,z,61.,52.),(hx,hy,z,if rear{84.}else{63.},58.),
            (x(795.)+if rear{27.}else{-4.},795.,z,if rear{71.}else{51.},47.),
            (x(861.)+if rear {23.}else{-11.},861.,z,44.,38.),
            (x(926.)+if rear{5.}else{-5.},926.,z,28.,26.),
            (kx,ky-7.,z,30.,27.),(kx,ky+13.,z,27.,24.),
            (kx+(ax-kx)*0.43,ky+70.,z,20.,18.),(ax-3.,ay-32.,z,18.,17.),
            (ax,ay,z,22.,23.),(ax+8.,ay+24.,z,22.,22.),(ax+10.,ay+38.,z,0.,0.)],|_,p|{
                if p.y>1100. {Bind::blend(b,foot,(p.y-1100.)/56.)}
                else if p.y<740. {Bind::blend(r.body,a,(p.y-634.)/106.)}
                else {Bind::blend(a,b,(p.y-ky+35.)/70.)}
            });
        f.volume(foot,Fur,2,&[(ax,ay-12.,z,0.,0.),(ax,ay,z,20.,21.),
            (ax+13.,1176.,z,29.,30.),(ax+22.,1191.,z,42.,36.),(ax+22.,1204.,z,39.,31.),
            (ax+22.,1206.,z,35.,30.),(ax+22.,1206.,z,0.,0.)]);
        for s in [-1.,1.]{
            f.volume(foot,Sole,2,&[(ax+39.,1180.,z+14.*s,0.,0.),(ax+45.,1193.,z+16.*s,22.,17.),
                (ax+45.,1204.,z+17.*s,25.,18.),(ax+45.,1206.,z+17.*s,20.,17.),(ax+45.,1206.,z+17.*s,0.,0.)]);
        }
    }
}

fn blanket(f:&mut Form,r:&Skeleton){
    let id=r.seat;
    f.ball(id,Leather,v(507.,509.,0.),v(218.,51.,157.));
    let panel=|u:f32,w:f32|{
        let p=hem(u);
        let top=471.+33.*(u*PI*2.).cos();
        v(p.x+12.*(u-0.5)*(1.-w),top+(p.y-top)*w,p.z-23.*(1.-w).powi(5)+6.*(PI*w).sin())
    };
    for side in [1.,-1.] {
        let pm=|u,w,bias|{let p=panel(u,w);v(p.x,p.y,side*(p.z+bias))};
        for (start,end,color) in [(0.,1.,Carpet),(0.14,0.17,Gilt),(0.20,0.225,Jade),(0.62,0.73,Jade),
            (0.73,0.76,Cream),(0.92,0.96,Brass),(0.985,1.01,Cream)]{
            f.grid(22,9,color,false,|_,_,u,w|{
                (pm(u,start+(end-start)*w,if color==Carpet{0.}else{3.}),V::Z*side,id.into())
            })
        }
        for i in 0..6{
            let a=(0.5+i as f32)/6.;
            for (off,s,c) in [(5.,1.,Brass),(7.,0.74,Jade),(9.,0.35,Cream)]{
                f.grid(6,6,c,false,|_,_,u,w|{
                    (pm(a+(u+w-1.)*0.076*s,0.426+(u-w)*0.156*s,off),V::Z*side,id.into())
                })
            }
        }
        for u in [0.05,0.84]{
            let p=pm(u,0.4,16.);
            f.line(id,Leather,&[(p.x+50.,477.,0.,19.),(p.x+20.,484.,side*137.,17.),
                (p.x+4.,523.,side*193.,16.),(p.x-13.,680.,side*202.,15.),
                (p.x-26.,750.,side*167.,15.),(p.x-23.,812.,side*100.,15.),(p.x,813.,0.,14.)]);
            for y in [559.,668.]{
                let b=v(p.x-10.+(620.-y)*0.108,y,side*217.);
                f.loop_xy(id,Brass,b,16.,17.,3.7);
                f.ball(id,Gilt,b+V::Y*36.,V::splat(3.5))
            }
        }
        for (i,&j) in r.fringe.iter().enumerate(){
            let mut p=hem(i as f32/17.);p.z*=side;
            let long=i==0||i==17||i==1;
            f.link(j,Brass,p,p+V::Y*14.,3.,3.);
            let len=if long {57.}else{32.};
            f.link(j,if long{Carpet}else{Gilt},p+V::Y*12.,p+V::Y*len,4.,if long{13.}else{7.});
            f.ball(j,Gilt,p+V::Y*11.,V::splat(6.))
        }
    }
    // Rolled bed and two lashings.
    f.volume(id,Down,0,&[(309.,483.,-154.,0.,0.),(309.,483.,-149.,50.,50.),
        (309.,483.,128.,52.,51.),(309.,483.,154.,47.,47.),(309.,483.,155.,0.,0.)]);
    for z in [-107.,100.]{
        f.loop_xy(id,Carpet,v(309.,483.,z),52.,52.,9.);
    }
    let scroll:Vec<_>=(0..26).map(|i|{
        let rad=42.-i as f32*1.35;
        let (s,c)=(i as f32*0.62).sin_cos();
        (309.+rad*c,483.+rad*s,156.,3.5,3.5)
    }).collect();
    f.loft(Leather,0,6,&scroll,|_,_|id.into());
    let j=r.lamp;
    f.link(id,Leather,LANTERN,LANTERN+v(27.,-45.,-44.),12.,12.);
    f.loop_xy(j,Brass,LANTERN+V::Y*15.,13.,16.,3.);
    let p=LANTERN+V::Y*85.;
    f.ball(j,Flame,p,v(24.,38.,24.));
    for s in [-1.,1.]{
        f.link(j,Brass,p+V::Y*(s*26.),p+V::Y*(s*40.),32.,19.);
        f.link(j,Leather,p+V::Y*(s*39.),p+V::Y*(s*45.),20.,20.);
    }
    for i in 0..6{
        let (s,c)=(TAU*i as f32/6.).sin_cos();
        let d=v(s,0.,c)*27.;
        f.link(j,Brass,p+d-30.*V::Y,p+d+30.*V::Y,2.,2.);
    }
}
