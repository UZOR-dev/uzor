use super::*;

// Paper, sky, sun, distant rocks, middle rocks, ocean, ink, light.
const PRINTS: [[&str;8];3]=[
    ["#f6edd6","#fbcb94","#f35432","#e39169","#65828a","#23546a","#102d40","#ffebbc"],
    ["#efe8d5","#483c71","#f4bb66","#a56988","#74557e","#34385f","#151d39","#ffe4a0"],
    ["#f3edda","#b7d8c8","#f1823f","#7cb4ab","#4c928c","#17655f","#103c42","#fff2ba"],
];
const NAMES:[&str;5]=["Надпись","Маяк","Скалы","Солнце","Чайки"];
const FG:&str="#f3f2f1";
const MUTED:&str="#a6a8b5";

// A small linocut. The light and sea use the print's current inks.
fn mark(d:&mut Desk,x:f64,y:f64,p:[&str;8]) {
    d.c.save();
    d.c.translate(x,y);
    d.dot(p[2],16.,16.,16.);
    // The lower two cuts turn the sun into a shore, without a bitmap mask.
    let bg="#17181d";
    d.path(bg,&[(-1.,17.),(11.,17.),(18.,20.),(27.,17.),(34.,17.),
        (34.,20.),(27.,20.),(18.,23.),(11.,20.),(-1.,20.)],0.);
    d.path(bg,&[(-1.,23.),(11.,23.),(18.,26.),(27.,23.),(34.,23.),
        (34.,26.),(27.,26.),(18.,29.),(11.,26.),(-1.,26.)],0.);
    d.path(p[0],&[(10.,9.),(14.,9.),(16.,19.),(8.,18.)],0.);
    d.path(p[0],&[(8.,8.),(12.,4.),(16.,8.)],0.);
    d.rect(bg,11.,11.,2.,3.,0.);
    d.c.restore();
}
fn eye(d:&mut Desk,x:f64,y:f64,shown:bool) {
    let c=if shown {FG} else {MUTED};
    d.c.set_stroke_color(c);
    d.c.set_stroke_width(1.4);
    d.c.begin_path();
    d.c.move_to(x-9.,y);
    d.c.bezier_curve_to(x-3.,y-8.,x+3.,y-8.,x+9.,y);
    d.c.bezier_curve_to(x+3.,y+8.,x-3.,y+8.,x-9.,y);
    d.c.stroke();
    if shown { d.dot(c,x,y,2.7); }
    else { d.path(c,&[(x-8.,y-8.),(x+8.,y+8.)],1.6); }
}
fn preview(d:&mut Desk,i:usize,x:f64,y:f64,p:[&str;8]) {
    d.rect("#48484f",x,y,34.,32.,5.);
    match i {
        0=>d.mid("Т",x+17.,y+17.,-23,p[0]),
        1=>{d.path(p[0],&[(x+14.,y+9.),(x+20.,y+9.),(x+23.,y+26.),(x+11.,y+26.)],0.);
            d.rect(p[2],x+13.,y+15.,8.,5.,0.);
            d.rect(p[2],x+12.,y+5.,10.,4.,1.);}
        2=>d.path(p[0],&[(x+3.,y+24.),(x+12.,y+10.),(x+18.,y+18.),(x+23.,y+12.),(x+31.,y+24.)],0.),
        3=>d.dot(p[2],x+17.,y+16.,10.),
        _=>gull(d,x+17.,y+16.,0.76,p[0]),
    }
}
fn gull(d:&mut Desk,x:f64,y:f64,s:f64,ink:&str) {
    let pt=[(-16.,-4.),(-6.,-3.),(0.,0.),(5.,-6.),(15.,-9.),(7.,-4.),(1.,4.),(-7.,-1.)];
    d.path(ink,&pt.map(|(u,v)|(x+u*s,y+v*s)),0.);
}

impl Atelier {
    fn print(&self,d:&mut Desk) {
        let [paper,sky,sun,far,mid,sea,ink,light]=PRINTS[self.data.palette];
        let on=self.data.shown;
        let dx=self.data.shift.map(|v|v as f64*12.);
        d.rect(paper,0.,0.,600.,700.,0.);
        d.c.save();
        d.c.clip_rect(20.,20.,560.,552.);
        d.rect(sky,20.,20.,560.,552.,0.);
        if on[3] { d.dot(sun,355.+dx[3],221.,135.); }
        for (x,y,w) in [(21.,115.,134.),(21.,124.,185.),(37.,130.,86.),(444.,180.,142.),(462.,187.,94.),(489.,193.,100.)] {
            d.rect(paper,x,y,w,1.8,0.);
        }
        let sky_ink=if self.data.palette==1 {light} else {ink};
        if on[4] {
            for (x,y,r) in [(117.,166.,1.3),(160.,182.,0.84),(186.,149.,0.68),(125.,195.,0.58),(446.,96.,0.64)] {
                gull(d,x+dx[4],y,r,sky_ink);
            }
        }
        if on[2] {
            d.c.save();
            d.c.translate(dx[2],0.);
            d.path(far,&[(-60.,283.),(50.,253.),(100.,276.),(154.,250.),(198.,279.),(223.,269.),
                (306.,305.),(340.,291.),(364.,295.),(448.,233.),(480.,239.),(498.,222.),
                (581.,244.),(660.,194.),(660.,363.),(-60.,363.)],0.);
            d.path(mid,&[(-60.,267.),(34.,278.),(63.,290.),(118.,281.),(139.,291.),
                (182.,316.),(225.,310.),(312.,346.),(-60.,346.)],0.);
            d.path(mid,&[(297.,347.),(368.,318.),(393.,314.),(434.,288.),(470.,287.),
                (535.,255.),(568.,256.),(658.,239.),(658.,360.)],0.);
            d.path(ink,&[(401.,349.),(450.,340.),(496.,309.),(532.,305.),(575.,282.),(655.,288.),(655.,360.)],0.);
            for j in 0..23 {
                let x=447.+j as f64*6.8;
                let y=337.-(x-447.)*0.4;
                d.path(sea,&[(x,y),(x+18.,y-8.),(x-6.,y+11.)],0.);
            }
            d.c.restore();
        }
        d.rect(sea,20.,347.,560.,225.,0.);
        let mut seed=39571u32;
        let mut rand=||{seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);seed as f64/u32::MAX as f64};
        for j in 0..440 {
            let x=rand()*560.;
            let s=rand();
            let y=348.+s*s*229.;
            let w=(0.2+rand())*(20.+s*50.);
            let refx=355.+dx[3];
            let c=if on[3] && (x+w*0.5-refx).abs()<rand()*110.+15. && j%3!=0 {
                if j%2==0 {sun} else {light}
            } else if j%5==1 {mid} else {ink};
            d.path(c,&[(x,y),(x+w*0.55,y-0.7-s*2.7),(x+w,y),(x+w*0.35,y+0.3+s*1.6)],0.);
        }
        if on[1] {
            d.c.save();
            d.c.translate(dx[1],0.);
            d.path(mid,&[(-70.,390.),(118.,374.),(165.,352.),(191.,355.),(219.,384.),
                (250.,395.),(280.,433.),(332.,449.),(-70.,449.)],0.);
            d.path(ink,&[(-70.,380.),(30.,376.),(93.,380.),(149.,358.),(184.,364.),(214.,401.),
                (251.,408.),(273.,433.),(250.,437.),(308.,447.),(332.,475.),(354.,475.),(390.,498.),
                (318.,505.),(365.,518.),(393.,540.),(434.,541.),(482.,577.),(-70.,580.)],0.);
            for i in 0..78 {
                let x=rand()*250.-44.;
                let y=418.+rand()*165.;
                let w=rand()*89.;
                d.path(if i%4==0 {mid} else {sea},&[(x,y),(x+w*0.6,y-19.),(x+w,y-21.),(x+w*0.31,y-6.)],0.);
            }
            d.path(paper,&[(138.,258.),(166.,258.),(179.,365.),(125.,365.)],0.);
            d.path(sun,&[(135.,285.),(169.,285.),(172.,310.),(132.,310.)],0.);
            d.path(sun,&[(129.,336.),(175.,336.),(179.,365.),(125.,365.)],0.);
            d.path(sea,&[(138.,258.),(148.,258.),(140.,365.),(125.,365.)],0.);
            d.rect(ink,122.,357.,60.,9.,0.);
            d.rect(ink,129.,253.,46.,7.,1.);
            d.rect(ink,138.,227.,28.,26.,0.);
            d.rect(light,143.,231.,18.,18.,0.);
            d.rect(ink,151.,231.,2.,18.,0.);
            d.path(ink,&[(132.,227.),(152.,212.),(172.,227.)],0.);
            d.rect(ink,151.,201.,2.,20.,0.);
            d.dot(ink,152.,201.,2.8);
            for x in [130.,137.,167.,174.] { d.rect(ink,x,244.,1.5,10.,0.); }
            d.rect(ink,129.,244.,46.,1.5,0.);
            for y in [269.,294.,320.] { d.rect(ink,155.,y,5.,9.,0.); }
            d.rect(ink,154.,345.,10.,14.,1.);
            d.c.restore();
        }
        d.c.restore();
        if on[0] {
            d.label("С Е В Е Р",28.+dx[0]/4.,632.,-71,ink);
            d.end("Б Е Л О Е   М О Р Е",570.,616.,14,ink);
            d.end("65° 01′ с. ш.     35° 43′ в. д.",570.,644.,13,ink);
            d.rect(ink,26.,675.,547.,1.6,0.);
        }
    }

    pub(super) fn poster(&self,d:&mut Desk,phone:bool) {
        let w=if phone {400.} else {1200.};
        let p=PRINTS[self.data.palette];
        let (x,y,z) = if phone {(56.,67.,0.48)} else {(158.,92.,0.93)};
        if !phone {
            for j in 0..28 {for i in 0..36 {
                let (u,v)=(16.+i as f64*24.,93.+j as f64*24.);
                if u<x || u>x+600.*z || v>y+700.*z {d.rect("#393b45",u,v,1.6,1.6,0.);}
            }}
            d.rect("#202126",868.,66.,332.,694.,12.);
        }
        let left=if phone {15.} else {22.};
        mark(d,left,12.,p);
        d.label("Эстамп",left+43.,29.,20,FG);
        if !phone {
            d.label(" / ",175.,29.,16,"#64656f");
            d.label("Белое море",210.,29.,15,FG);
        }
        d.history(self,w-187.,11.,true);
        d.rect("#303138",0.,56.,w,1.,0.);
        d.rect("#111115",x+5.,y+7.,600.*z,700.*z,1.);
        d.c.save();
        d.c.translate(x,y);
        d.c.scale(z,z);
        self.print(d);
        d.c.restore();
        let dx=self.data.shift.map(|v|v as f64*12.);
        for (i,(a,b,f,h)) in [(25.,583.,550.,94.),(120.+dx[1],212.,64.,150.),
            (395.,290.,170.,54.),(290.+dx[3],141.,134.,142.),(86.+dx[4],134.,117.,65.)].into_iter().enumerate() {
            if self.data.shown[i] { d.hit(Select(i),x+a*z,y+b*z,f*z,h*z); }
        }
        let l=if phone {16.} else {890.};
        let rw=if phone {368.} else {288.};
        let top=if phone {413.} else {89.};
        d.label("Слои",l,top+15.,if phone {17} else {21},FG);
        let n=self.data.shown.iter().filter(|v|**v).count();
        d.end(&format!("Видно {n} из 5"),l+rw,top+15.,13,MUTED);
        let stride=if phone {42.} else {56.};
        for (i,name) in NAMES.into_iter().enumerate() {
            let cy=top+if phone {54.} else {75.}+i as f64*stride;
            let h=stride-3.;
            let hot=d.hit(Select(i),l,cy-h/2.,rw-45.,h);
            let visible=self.data.shown[i];
            if self.selected==i || hot {
                d.rect(if self.selected==i {"#393c48"} else {"#2b2c33"},l,cy-h/2.,rw,h,7.);
            }
            preview(d,i,l+9.,cy-16.,p);
            d.label(name,l+57.,cy,15,if visible {FG} else {MUTED});
            if d.hit(Toggle(i),l+rw-44.,cy-h/2.,44.,h) {d.dot("#525461",l+rw-23.,cy,16.);}
            eye(d,l+rw-23.,cy,visible);
        }
        let py=if phone {680.} else {452.};
        d.rect("#3a3b42",l,py-16.,rw,1.,0.);
        let offset=self.data.shift[self.selected];
        d.label(&format!("{}  ·  сдвиг",NAMES[self.selected]),l,py+13.,14,MUTED);
        let ay=if phone {py+13.} else {py+62.};
        let ax=if phone {l+rw-145.} else {l};
        let aw=if phone {145.} else {rw};
        if !phone {d.rect("#18191e",ax,ay-21.,aw,42.,7.);}
        for (a,i,c) in [(Shift(-1),0,"−"),(Shift(1),1,"+")] {
            let xx=ax+(aw-40.)*i as f64;
            let hot=d.hit(a,xx,ay-19.,40.,38.);
            d.rect(if hot {"#53555e"} else {"#32343d"},xx,ay-18.,40.,36.,7.);
            d.mid(c,xx+20.,ay,20,FG);
        }
        d.mid(&format!("{} px",if self.selected==0 {offset*3} else {offset*12}),ax+aw/2.,ay,14,FG);
        let py=if phone {732.} else {585.};
        d.label("Палитра",l,py,15,MUTED);
        d.end(["Закат","Полярная ночь","Прибой"][self.data.palette],l+rw,py,14,FG);
        for (i,colors) in PRINTS.into_iter().enumerate() {
            let sw=(rw-16.)/3.;
            let sx=l+i as f64*(sw+8.);
            let active=self.data.palette==i;
            let hot=d.hit(Palette(i),sx,py+23.,sw,48.);
            d.rect(if active {FG} else if hot {MUTED} else {"#343640"},sx,py+23.,sw,48.,8.);
            d.rect("#202126",sx+2.,py+25.,sw-4.,44.,6.);
            for (j,index) in [1,2,4,5].into_iter().enumerate() {
                let bw=(sw-12.)/4.;
                d.rect(colors[index],sx+6.+j as f64*bw,py+29.,bw+0.3,36.,0.);
            }
        }
        if !phone {
            d.label("Нажмите на объект в оттиске",l,705.,14,MUTED);
            d.label("или выберите слой в списке.",l,727.,14,MUTED);
        }
    }
}
