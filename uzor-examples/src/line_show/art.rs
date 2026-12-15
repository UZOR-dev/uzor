//! An original rail poster. The train moves only when the current record changes.
use super::*;
use uzor::ui::widgets::universal::train::Train;

fn fir(d:&mut Desk,x:f64,y:f64,h:f64,color:&str) {
    d.path(color,&[(x,y-h),(x-h*0.135,y-h*0.49),(x-h*0.07,y-h*0.53),
        (x-h*0.21,y-h*0.21),(x-h*0.12,y-h*0.28),(x-h*0.26,y),
        (x+h*0.24,y),(x+h*0.11,y-h*0.3),(x+h*0.185,y-h*0.23),
        (x+h*0.06,y-h*0.54),(x+h*0.12,y-h*0.49)],0.);
}

fn stars(d:&mut Desk) {
    for j in 0..87 {
        let x=(415*j+97*j*j+329)%1193;
        let y=73+(197*j+19*j*j+21)%171;
        if x>710 || y<103 {
            d.dot("#a9c5c6",x as f64,y as f64,if j%5==1 {1.15} else {0.62});
        }
    }
    for (x,y) in [(741.,145.),(1130.,120.),(860.,190.)] {
        d.path(LIGHT,&[(x-5.,y),(x+5.,y)],1.2);
        d.path(LIGHT,&[(x,y-5.),(x,y+5.)],1.2);
    }
}

fn landscape(d:&mut Desk, train:f64, load:f64, extra:f64) {
    d.c.begin_path();
    d.c.rect(-extra,0.,1200.+extra*2.,445.);
    d.c.fill_linear_gradient(&[(0.,NAVY),(0.28,"#22445e"),(0.52,"#608599"),
        (0.74,"#efa376"),(1.,"#fbd08d")],0.,0.,0.,485.);
    stars(d);
    // The disk and the foreground are cut by the same ridge line.
    d.dot("#ffcd84",948.,257.,121.);
    for &(x,y,w) in &[(777.,247.,129.),(716.,254.,98.),(983.,280.,194.),(1023.,288.,168.)] {
        d.path("#efb181",&[(x,y),(x+w*0.8,y-2.),(x+w,y),(x+w*0.2,y+2.)],0.);
    }
    // Continue the ridge lines into wide windows without scaling the train or sun.
    let edge=extra.max(260.);
    d.path("#919797",&[(-edge,233.),(-135.,255.),(-62.,339.),(0.,390.),(0.,346.),(124.,317.),(160.,323.),(271.,294.),(351.,332.),
        (516.,302.),(565.,312.),(639.,273.),(670.,294.),(751.,244.),(782.,250.),(837.,190.),
        (885.,248.),(915.,251.),(994.,306.),(1071.,245.),(1111.,261.),(1200.,223.),(1260.,180.),(1320.,232.),(1200.+edge,162.),(1200.+edge,453.),(-edge,453.)],0.);
    d.path("#efa87e",&[(837.,190.),(885.,248.),(915.,251.),(994.,306.),(898.,269.),(889.,279.),(856.,247.),(870.,272.),(825.,232.)],0.);
    d.path("#f8dea9",&[(782.,250.),(837.,190.),(866.,225.),(842.,211.),(849.,228.),(831.,214.),(805.,245.),(814.,224.)],0.);
    d.path("#56768b",&[(-edge,224.),(-162.,251.),(-137.,238.),(-76.,286.),(0.,323.),(123.,296.),(179.,314.),(239.,309.),(302.,341.),(395.,338.),
        (461.,317.),(520.,334.),(678.,296.),(766.,341.),(815.,309.),(877.,343.),(940.,331.),
        (1037.,283.),(1054.,292.),(1116.,259.),(1200.,229.),(1278.,199.),(1367.,251.),(1200.+edge,200.),(1200.+edge,482.),(-edge,482.)],0.);
    d.path("#395c74",&[(-edge,268.),(-157.,306.),(-44.,246.),(0.,269.),(64.,305.),(191.,355.),(270.,355.),(370.,381.),
        (515.,347.),(570.,352.),(662.,381.),(782.,359.),(843.,378.),
        (1012.,333.),(1100.,308.),(1200.,286.),(1295.,290.),(1398.,238.),(1200.+edge,259.),(1200.+edge,467.),(-edge,467.)],0.);
    d.path("#28495d",&[(-edge,279.),(-130.,295.),(0.,333.),(107.,367.),(240.,384.),(287.,388.),(461.,416.),
        (614.,394.),(789.,411.),(935.,377.),(1083.,357.),(1200.,323.),(1298.,284.),(1200.+edge,317.),(1200.+edge,495.),(-edge,495.)],0.);
    d.rect("#496f79",0.,444.,1200.,126.,0.);
    for j in 0..115 {
        let x=((j*151+86)%1197) as f64;
        let y=(j*59%88) as f64+447.;
        let w=(j*47%70) as f64+3.;
        d.path(if j%4==0 {"#e6a379"} else {"#88a6a4"},&[(x,y),(x+w,y)],1.);
    }
    for i in 0..191 {
        let x=i as f64*6.4;
        let y=461.-(x-620.).abs()*0.13+5.*(x/42.).sin();
        fir(d,x,y,10.+(i*53%28) as f64,"#183c50");
    }
    d.path("#183c50",&[(0.,374.),(180.,402.),(381.,426.),(618.,456.),(860.,421.),(1003.,406.),
        (1200.,365.),(1200.,552.),(903.,468.),(690.,457.),(812.,466.),(499.,475.),(277.,465.),(0.,514.)],0.);
    // Masonry viaduct. Each arch is an opening onto the reservoir.
    for j in 0..10 {
        let x=-56.+j as f64*142.;
        d.c.set_fill_color("#122d3d");
        d.c.begin_path();
        d.c.move_to(x,429.);
        d.c.line_to(x+143.,429.);
        d.c.line_to(x+143.,559.);
        d.c.line_to(x+130.,559.);
        d.c.line_to(x+130.,521.);
        d.c.bezier_curve_to(x+130.,442.,x+12.,442.,x+12.,521.);
        d.c.line_to(x+12.,559.);d.c.line_to(x,559.);d.c.close_path();d.c.fill();
        d.rect("#365869",x+5.,456.,5.,90.,0.);
    }
    d.rect(NAVY,-edge,426.,1200.+2.*edge,11.,0.);
    d.rect("#72919a",-edge,439.,1200.+2.*edge,2.,0.);
    Train::default().paint(d.c, train, 426., 1., load);
    if extra>0. {
        let n=(extra/11.).ceil().min(280.) as i32;
        for i in 0..=n {
            let u=i as f64*11.;
            let h=92.+(i*47%86) as f64;
            fir(d,-u,444.,h,NAVY);
            fir(d,1200.+u,436.,h*0.91,NAVY);
        }
    }
    for side in 0..2 {
        for j in 0..42 {
            let u=j as f64*10.;
            let x=if side==0 {u-23.} else {1226.-u};
            let y=528.+u*0.12;
            let h=(1.-u/460.)*(74.+(j*47%110) as f64);
            fir(d,x,y,h,NAVY);
        }
    }
    d.path(NAVY,&[(-edge,330.),(-135.,367.),(0.,407.),(0.,479.),(182.,513.),(285.,517.),(487.,546.),(731.,547.),(916.,519.),
        (1037.,506.),(1200.,466.),(1200.,413.),(1376.,359.),(1200.+edge,318.),(1200.+edge,586.),(-edge,586.)],0.);
}

impl Show {
    pub(super) fn route(&self,d:&mut Desk,phone:bool,margin:f64) {
        let row=self.row;
        let pos=self.trip.position()+1.;
        let x=if phone {500.+(pos-1.)*76.} else {315.+(pos-1.)*149.};
        d.c.save();
        if phone {
            d.c.translate(-269.,93.);
            d.c.scale(0.74,0.74);
        }
        landscape(d,x,self.n(row,3) as f64/360.,if phone {0.} else {margin});
        d.c.restore();
        let (scale,dx,dy)=if phone {(0.74,-269.,93.)}else{(1.,0.,0.)};
        let front=x*scale+dx;
        let left=((x-489.)*scale+dx).max(-margin);
        d.hit(Action::Travel,left,dy+380.*scale,front-left,49.*scale);
        let m=if phone {20.} else {60.};
        let title=&self.deck.slides[0].title;
        if phone {
            d.rect(NAVY,-margin,0.,400.+margin*2.,97.,0.);
            d.label(title,m,171.,-46,LIGHT);
            d.label("Шесть перегонов до маяка",m,218.,17,LIGHT);
        } else {
            d.label("ПРИГОРОДНЫЙ ПОЕЗД     /     № 07",m,123.,14,"#d4e5e3");
            d.label(title,m-4.,195.,-91,LIGHT);
            d.label("Шесть перегонов до маяка",m,268.,23,LIGHT);
        }
        let y=if phone {551.} else {599.};
        let start=if phone {37.} else {90.};
        let gap=if phone {65.} else {203.};
        d.rect("#3a5b67",start,y-1.,5.*gap,2.,0.);
        if pos>1. {d.rect("#ff8961",start,y-1.,(pos-1.)*gap,2.,0.);}
        for (i,name) in STATIONS.iter().enumerate() {
            let u=start+i as f64*gap;
            let a=Station(i+1);
            let over=d.hit(a,u-gap.min(115.)/2.,y-23.,gap.min(115.),72.);
            if i+1==row || over {d.dot(if over {"#d36e49"} else {"#ff8961"},u,y,11.);}
            d.dot("#f9edd3",u,y,5.);
            d.mid(name,u,y+33.,if phone {12} else {16},if row==i+1 {LIGHT} else {"#b4c9cf"});
        }
        d.dot("#ff895f",start+(pos-1.)*gap,y,5.);
        let y=if phone {638.} else {693.};
        d.label(&format!("После станции «{}»",STATIONS[row-1]),m,y,if phone {17} else {19},"#b8cbd1");
        d.label(&format!("{} из 360 мест занято",self.n(row,3)),m,y+39.,if phone {-26} else {-32},LIGHT);
        if self.still {return;}
        let y=if phone {725.} else {685.};
        let (x,w)=if phone {(20.,135.)} else {(655.,174.)};
        let over=d.hit(Action::Travel,x,y,w,54.);
        d.rect(if over {"#355967"} else {"#203f50"},x,y,w,54.,27.);
        let tx=x+if phone {27.} else {37.};
        let ty=y+27.;
        let running=self.playing();
        if running {
            for dx in [-6.,2.] {d.rect(LIGHT,tx+dx,ty-7.,4.,14.,1.);}
        } else {
            d.path(LIGHT,&[(tx-4.,ty-8.),(tx+8.,ty),(tx-4.,ty+8.)],0.);
        }
        let label=if running {"Пауза"} else if row==6 {"Сначала"} else {"В путь"};
        d.mid(label,x+w/2.+12.,ty,if phone {15} else {17},LIGHT);
        let (x,w)=if phone {(167.,213.)} else {(851.,289.)};
        let over=d.hit(Action::Page(1),x,y,w,54.);
        d.rect(if over {"#ffaf84"} else {"#ff885f"},x,y,w,54.,27.);
        d.label(if phone {"К расчётам"} else {"Открыть расчёты"},x+25.,y+27.,17,NAVY);
        arrow(d,x+w-33.,y+27.,1.,NAVY);
    }
}

pub(super) fn arrow(d:&mut Desk,x:f64,y:f64,dir:f64,ink:&str) {
    d.path(ink,&[(x-dir*10.,y),(x+dir*9.,y)],1.8);
    d.path(ink,&[(x+dir*2.,y-7.),(x+dir*9.,y),(x+dir*2.,y+7.)],1.8);
}
