//! Echo, the original pit-radio host. Local coordinates are relative to the
//! bridge of the nose. Shoulders, hair, gaze and mouth have separate phases.
use super::{Canvas,Studio};
use std::f64::consts::TAU;

const LINE:&str="#160f2e";
const HAIR:&str="#61dbcf";
const ICE:&str="#b9fff0";
const TEAL:&str="#286182";
const DEEP:&str="#202146";
const SUN:&str="#ffe849";
const SKIN:&str="#ffe1ce";
const ROSE:&str="#ed9388";
const PINK:&str="#ff4764";
const WHITE:&str="#fffaf0";

fn shape(d:&mut Canvas<'_>,c:&str,a:(f64,f64),curves:&[[f64;6]],stroke:f64){
    d.c.begin_path();
    d.c.move_to(a.0,a.1);
    for &[b,g,h,i,x,y] in curves{d.c.bezier_curve_to(b,g,h,i,x,y);}
    d.c.close_path();d.c.set_fill_color(c);d.c.fill();
    if stroke>0.{d.c.set_stroke_color(LINE);d.c.set_stroke_width(stroke);d.c.stroke();}
}
fn oval(d:&mut Canvas<'_>,c:&str,x:f64,y:f64,w:f64,h:f64,a:f64){
    d.c.begin_path();d.c.ellipse(x,y,w,h,a,0.,TAU);d.c.set_fill_color(c);d.c.fill();
}
fn arc(d:&mut Canvas<'_>,c:&str,w:f64,x:f64,y:f64,q:[f64;6]){
    d.c.begin_path();d.c.move_to(x,y);
    d.c.bezier_curve_to(q[0],q[1],q[2],q[3],q[4],q[5]);
    d.c.set_stroke_color(c);d.c.set_stroke_width(w);d.c.stroke();
}
fn eye(d:&mut Canvas<'_>,look:f64,open:f64,lift:f64,t:f64){
    arc(d,LINE,3.8,13.,-23.-lift,[27.,-32.-lift,41.,-36.-lift,56.,-32.]);
    if open<0.17{
        arc(d,LINE,5.,12.,6.,[26.,-3.,45.,-4.,60.,3.]);return;
    }
    d.c.save();
    d.c.translate(0.,6.);d.c.scale(1.,open);
    shape(d,WHITE,(12.,3.),&[[18.,-18.,42.,-22.,58.,-10.],[52.,12.,22.,17.,12.,3.]],0.);
    let x=34.+look*4.6;
    oval(d,LINE,x,-2.,12.8,14.,0.);
    oval(d,"#a33d68",x,-2.,10.8,12.6,0.);
    oval(d,"#ff7548",x,2.,10.,8.,0.);
    oval(d,"#ffce52",x,5.,7.7,4.6,0.);
    oval(d,LINE,x,-4.,6.,10.,0.);
    arc(d,"#fff4c2",1.3,x-5.,6.,[x-2.,8.,x+3.,8.,x+6.,5.]);
    d.dot(WHITE,x-4.,-7.+t.sin(),3.6);d.dot(WHITE,x+6.,2.,1.7);
    shape(d,LINE,(10.,4.),&[[16.,-15.,34.,-23.,55.,-15.],[59.,-13.,62.,-15.,66.,-17.],
        [66.,-12.,62.,-8.,58.,-6.],[44.,-15.,23.,-14.,10.,4.]],0.);
    d.path(LINE,&[(52.,-11.),(60.,-21.),(58.,-10.),(66.,-9.),(56.,-3.)],0.);
    arc(d,LINE,1.3,25.,11.,[36.,14.,48.,11.,52.,6.]);
    d.c.restore();
    for j in 0..3{let x=40.+4.4*j as f64;d.path("#e78f83",&[(x,21.),(x-2.,25.)],1.2);}
}

fn tail(d:&mut Canvas<'_>,sway:f64){
    d.c.save();
    d.c.translate(83.,-87.);d.c.rotate(-0.2+sway*0.06);
    shape(d,TEAL,(0.,0.),&[[98.,-34.,82.,84.,73.,137.],[67.,183.,86.,226.,102.,239.],
        [71.,233.,48.,194.,41.,161.],[35.,215.,47.,250.,53.,269.],
        [-13.,225.,-9.,115.,8.,59.],[-23.,46.,-30.,16.,0.,0.]],4.);
    shape(d,HAIR,(1.,8.),&[[70.,-18.,84.,47.,62.,132.],[54.,100.,47.,65.,38.,55.],
        [39.,116.,10.,151.,34.,223.],[-4.,170.,23.,92.,17.,45.]],0.);
    arc(d,ICE,4.,27.,5.,[80.,14.,47.,146.,83.,209.]);
    d.path(LINE,&[(-17.,-4.),(12.,-17.),(19.,33.),(-9.,33.)],0.);
    d.path(SUN,&[(-6.,-9.),(4.,-13.),(12.,32.),(3.,34.)],0.);
    d.c.restore();
}

fn jacket(d:&mut Canvas<'_>,breath:f64){
    d.c.save();d.c.translate(0.,breath);
    shape(d,DEEP,(-193.,237.),&[[-170.,139.,-145.,142.,-75.,121.],[-47.,116.,-57.,96.,-59.,78.],
        [-2.,64.,42.,75.,65.,80.],[59.,119.,93.,123.,125.,139.],[174.,151.,186.,197.,204.,237.]],5.);
    d.path(ROSE,&[(-31.,51.),(29.,48.),(29.,98.),(51.,118.),(-2.,169.),(-55.,114.),(-32.,97.)],0.);
    d.path(SKIN,&[(-27.,84.),(27.,102.),(39.,117.),(0.,156.),(-33.,121.)],0.);
    d.path(LINE,&[(-30.,94.),(31.,102.),(30.,115.),(-31.,107.)],0.);
    d.path(SUN,&[(-8.,99.),(8.,101.),(6.,117.),(-10.,115.)],0.);
    for sign in [-1.,1.]{
        d.c.save();d.c.scale(sign,1.);
        d.path(LINE,&[(2.,162.),(21.,134.),(58.,87.),(81.,97.),(75.,136.),(53.,165.),(39.,232.),(1.,232.)],0.);
        d.path("#464668",&[(5.,163.),(71.,99.),(63.,136.),(30.,178.),(6.,203.)],0.);
        d.path("#d2dedc",&[(47.,185.),(93.,132.),(149.,156.),(168.,231.),(68.,231.)],0.);
        d.path(WHITE,&[(78.,178.),(99.,138.),(148.,157.),(134.,175.)],0.);
        d.path(PINK,&[(54.,176.),(86.,137.),(99.,141.),(60.,201.)],0.);
        d.path(TEAL,&[(62.,216.),(125.,147.),(140.,154.),(72.,230.)],0.);
        d.path(LINE,&[(100.,231.),(143.,169.),(154.,175.),(122.,234.)],0.);
        d.path(SUN,&[(10.,154.),(56.,111.)],3.);
        d.c.restore();
    }
    d.path(WHITE,&[(0.,164.),(0.,232.)],3.);d.rect(SUN,-5.,168.,10.,18.,2.);
    d.c.restore();
}

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,scale:f64,look:f64,answer:f64,win:f64){
    let t=s.frame as f64/s.time.fps as f64;
    let beat=s.time.beat(s.frame);
    let bump=(-beat.fract()*5.).exp();
    let sway=(t*4.1).sin();
    let tilt=(t*3.2).sin()*0.039+look*0.075+win*0.066;
    let blink=(t+0.22).rem_euclid(2.63);
    let open=(1.-(blink-1.42).abs()/0.09).clamp(0.,1.);
    let talk=(answer*(0.6+0.4*(t*27.).sin())+win*0.76).clamp(0.,1.);
    d.c.save();
    d.c.translate(x,y);d.c.scale(scale,scale);
    tail(d,sway);
    oval(d,LINE,0.,-13.,105.,119.,0.);
    jacket(d,2.4*(t*3.).sin()+2.*bump);
    d.c.translate(look*8.,4.*sway+5.*bump-win*7.);d.c.rotate(tilt);
    oval(d,LINE,0.,-32.,99.,108.,0.);
    oval(d,TEAL,0.,-34.,95.,103.,0.);
    shape(d,ROSE,(0.,88.),&[[-32.,80.,-76.,48.,-78.,14.],[-86.,-89.,-56.,-96.,0.,-101.],
        [110.,-117.,90.,40.,55.,54.],[38.,68.,19.,83.,0.,88.]],3.8);
    shape(d,SKIN,(-61.,-37.),&[[-66.,33.,-55.,61.,-1.,85.],[32.,71.,66.,48.,68.,5.],
        [51.,-65.,-12.,-80.,-61.,-37.]],0.);
    d.c.save();d.c.translate(look*9.,0.);
    for side in [-1.,1.]{
        d.c.save();d.c.scale(side,1.);
        eye(d,look*side,1.-open,win*5.+side*look*2.,t*4.);
        d.c.restore();
    }
    d.path("#cc786e",&[(0.,23.),(-3.,29.),(1.,30.)],1.4);
    d.dot(WHITE,-2.,21.,1.45);
    let h=2.+talk*13.;
    shape(d,"#8a354e",(-15.,48.),&[[-5.,51.,6.,50.,16.,46.],[11.,48.+h,-5.,54.+h,-15.,48.]],1.6);
    if h>6.{oval(d,"#ff8290",0.,51.+h*0.48,7.,h*0.29,-0.05);}
    d.c.restore();
    // Independent bangs, temples, ear cups and exposed cable.
    shape(d,HAIR,(-90.,-13.),&[[-115.,-100.,-58.,-139.,3.,-130.],[66.,-136.,110.,-82.,87.,-9.],
        [73.,-50.,22.,-32.,10.,-78.],[6.,-44.,-21.,-26.,-46.,-26.],
        [-28.,-36.,-27.,-54.,-28.,-64.],[-60.,-15.,-60.,-32.,-90.,-13.]],3.);
    shape(d,ICE,(-83.,-64.),&[[-68.,-111.,-39.,-129.,3.,-124.],[-7.,-118.,-23.,-115.,-34.,-101.],
        [-16.,-108.,14.,-111.,35.,-99.],[-12.,-100.,-33.,-69.,-62.,-60.]],0.);
    shape(d,HAIR,(-9.,-104.),&[[11.,-87.,6.,-42.,-15.,-14.+sway*2.],
        [9.,-26.,31.,-56.,31.,-86.],[44.,-64.,50.,-39.,75.,-33.]],0.);
    arc(d,TEAL,2.,-7.,-104.,[9.,-76.,-1.,-40.,-16.,-15.+sway*2.]);
    arc(d,ICE,3.,22.,-112.,[56.,-106.,46.,-66.,72.,-47.]);
    for sign in [-1.,1.]{
        d.c.save();d.c.scale(sign,1.);
        let fl=sign*sway*6.;
        shape(d,HAIR,(68.,-63.),&[[95.,-29.,67.,42.,89.+fl,93.],[72.,84.,61.,42.,62.,7.],
            [60.,-31.,75.,-37.,68.,-63.]],2.6);
        arc(d,ICE,2.4,74.,-30.,[76.,23.,67.,43.,81.+fl,79.]);
        d.path(LINE,&[(83.,-32.),(84.,-87.),(113.,-123.),(119.,-115.),(107.,-31.)],0.);
        d.path(PINK,&[(95.,-53.),(98.,-84.),(113.,-110.),(108.,-71.)],0.);
        oval(d,LINE,96.,-2.,25.,46.,0.06);
        oval(d,"#505077",101.,-1.,18.,37.,0.08);
        oval(d,SUN,104.,-2.,14.,28.,0.08);
        oval(d,LINE,105.,-2.,10.,23.,0.08);
        d.path(ICE,&[(105.,-13.),(101.,3.),(108.,-2.),(105.,11.)],2.);
        d.c.restore();
    }
    arc(d,LINE,7.,-99.,23.,[-99.,62.,-58.,62.,-35.,54.]);
    oval(d,LINE,-32.,54.,12.,6.,-0.18);d.dot(PINK,-28.,53.,3.);
    for x in [46.,56.]{
        d.path(LINE,&[(x,-71.),(x+10.,-51.)],6.);
        d.path(SUN,&[(x,-71.),(x+10.,-51.)],3.);
    }
    arc(d,LINE,6.,-11.,-120.,[-12.,-149.,17.,-153.,27.,-141.]);
    d.dot(PINK,29.,-141.,6.5);
    d.c.restore();
}
