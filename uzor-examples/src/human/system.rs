//! Simulated controls. No host radio, power, audio or network state is changed.
use super::*;
pub(super) const QUICK:[&str;6]=["wifi","cellular","airplane","saver","quiet","bluetooth"];
pub(super) const LABEL:[&str;6]=["Wi-Fi","Сеть","Авиа","Экономия","Тишина","Bluetooth"];
pub(super) const THEMES:[&str;3]=["light","dark","uzor"];
pub(super) const THEME_LABEL:[&str;3]=["Светлая","Тёмная","Узор"];
const WHITE:&str="#ffffff";

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub(super) enum Panel{Weather,Status,Tray}
impl Panel{
    pub fn key(self)->&'static str{match self{Self::Weather=>"weather",Self::Status=>"status",Self::Tray=>"tray"}}
}

/// System-owned surfaces inherit these roles. Application documents keep their own colors.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Palette{
    pub base:&'static str,pub bar:&'static str,pub card:&'static str,pub control:&'static str,
    pub hover:&'static str,pub rule:&'static str,pub ink:&'static str,pub sub:&'static str,
    pub accent:&'static str,pub action:&'static str,pub dim:&'static str,pub dark:bool,
}
impl Default for Palette{fn default()->Self{Self::for_theme(0)}}
impl Palette{
    pub fn for_theme(theme:usize)->Self{
        match theme{
            1=>Self{base:"#202025",bar:"#18181c",card:"#2c2c32",control:"#36363e",hover:"#464650",
                rule:"#50505b",ink:"#faf9ff",sub:"#c6c5cf",accent:"#8acaff",action:"#26689d",dim:"#a6a6b0",dark:true},
            2=>Self{base:"#fff1df",bar:"#f5e5ce",card:"#fffbf3",control:"#f9e9d3",hover:"#ecd8bb",
                rule:"#dec9ab",ink:"#392516",sub:"#72553e",accent:"#91442c",action:"#97462b",dim:"#856752",dark:false},
            _=>Self{base:"#edf3fb",bar:"#e4eefb",card:"#fcfdff",control:"#f1f5fb",hover:"#dce8f7",
                rule:"#cbd8e8",ink:"#172333",sub:"#4d5e75",accent:"#095da9",action:"#0867bb",dim:"#627187",dark:false},
        }
    }
}

pub(super) struct System{
    pub panel:Option<Panel>,pub hour:usize,
    pub clock:u64, pub shade:f64, pub goal:f64, pub brightness:f64,
    pub flags:[bool;6], pub theme:usize, pub menu:bool,
    pub resume:(usize,bool), pub recent:(usize,bool),
    start:u64, from:f64, pull:Option<(f64,f64)>, radios:[bool;2],
}
impl Default for System{
    fn default()->Self{
        Self{clock:0,shade:0.,goal:0.,brightness:1.,flags:[true,true,false,false,false,true],
            theme:0,menu:false,panel:None,hour:0,resume:(0,false),recent:(0,false),
            start:0,from:0.,pull:None,radios:[true,true]}
    }
}
impl System{
    pub fn palette(&self)->Palette{Palette::for_theme(self.theme)}
    pub fn covered(&self)->bool{self.menu||self.panel.is_some()}
    pub fn toggle_panel(&mut self,p:Panel){self.panel=if self.panel==Some(p){None}else{Some(p)};}
    pub fn close(&mut self){
        self.panel=None;
        self.pull=None;self.goal=0.;self.from=0.;self.shade=0.;self.menu=false;
    }
    pub fn toggle(&mut self,i:usize){
        if i==2{
            if !self.flags[2]{
                self.radios=[self.flags[0],self.flags[1]];
                self.flags[0]=false;self.flags[1]=false;
            }else{
                self.flags[0]=self.radios[0];self.flags[1]=self.radios[1];
            }
        }else if i<2&&self.flags[2]{self.flags[2]=false;}
        self.flags[i]=!self.flags[i];
    }
    pub fn enabled(&self,i:usize)->bool{self.flags[i]}
    pub fn slide(&mut self,open:bool){
        self.goal=if open{1.}else{0.};
        self.start=self.clock;self.from=self.shade;self.pull=None;
    }
    pub fn advance(&mut self,now:u64)->bool{
        self.clock=now;
        if self.pull.is_some()||self.shade==self.goal{return false;}
        let t=(now.saturating_sub(self.start) as f64/360.).min(1.);
        self.shade=if t>=1.{self.goal}else{self.goal+(self.from-self.goal)*(1.-t).powi(3)};
        self.shade!=self.goal
    }
    pub fn begin(&mut self,y:f64){self.pull=Some((y,self.shade));}
    pub fn pull(&mut self,y:f64,h:f64){
        if let Some((origin,base))=self.pull{
            self.shade=(base+(y-origin)/(h*0.42).clamp(100.,355.)).clamp(0.,1.);
        }
    }
    pub fn cancel(&mut self){if self.pull.is_some(){self.slide(self.goal>0.);}}
    pub fn set_brightness(&mut self,r:Rect,p:(f64,f64)){
        self.brightness=if r.height>r.width{(r.bottom()-p.1)/r.height}else{(p.0-r.x)/r.width}.clamp(0.,1.);
    }
}

// Hand-drawn 24-unit glyphs. No platform symbol fonts are required.
pub(super) fn glyph(d:&mut Draw<'_>,k:usize,x:f64,y:f64,s:f64,ink:&str){
    d.c.save();d.c.translate(x,y);d.c.scale(s/24.,s/24.);
    d.c.set_stroke_color(ink);d.c.set_stroke_width(1.9);
    match k{
        0=>{
            for r in [6.,10.,14.]{
                d.c.begin_path();d.c.arc(0.,7.,r,3.98,5.45);d.c.stroke();
            }
            d.dot(ink,0.,7.,1.8);
        }
        1=>for i in 0..4{let h=5.+4.*i as f64;d.rect(ink,-10.+5.5*i as f64,8.-h,3.6,h,1.);},
        2=>d.path(ink,&[(-10.,-3.),(-8.,-5.),(0.,-2.),(7.,-9.),(10.,-9.),(10.,-6.),
            (3.,1.),(6.,9.),(4.,10.),(-1.,4.),(-6.,8.),(-9.,7.),(-7.,4.),(-5.,3.)],0.),
        3=>{
            d.c.stroke_rounded_rect(-10.,-6.,19.,12.,3.);
            d.rect(ink,10.,-2.,2.,4.,1.);
            d.path(ink,&[(1.,-5.),(-4.,1.),(0.,1.),(-1.,5.),(5.,-1.),(1.,-1.)],0.);
        }
        4=>d.path(ink,&[(-3.,-10.),(-6.,-9.),(-10.,-4.),(-10.,3.),(-6.,8.),(0.,10.),(7.,7.),(10.,2.),
            (5.,4.),(0.,3.),(-4.,-1.),(-5.,-6.)],0.),
        5=>d.path(ink,&[(-7.,-6.),(6.,5.),(0.,10.),(0.,-10.),(6.,-5.),(-7.,6.)],2.1),
        _=>{
            d.dot(ink,0.,0.,5.);
            for n in 0..8{let a=n as f64*std::f64::consts::FRAC_PI_4;
                d.path(ink,&[(a.cos()*7.,a.sin()*7.),(a.cos()*10.,a.sin()*10.)],2.);}
        }
    }
    d.c.restore();
}

impl Human{
    pub(super) fn quick_settings(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let sys=&self.sys;
        let f=sys.shade;
        if f<=0.{return;}
        let ios=self.recipe.os==3;
        let small=h<465.;
        let height=if small{h}else if ios{438.}else if self.recipe.device==5{367.}else{395.};
        let width=(w-12.).min(if small{680.}else{458.});
        let x=(w-width)/2.;
        let y=-(height+8.)*(1.-f);
        d.c.set_fill_color_alpha("#080e1c",0.48*f);
        d.c.fill_rect(0.,0.,w,h);
        let p=sys.palette();
        let panel=p.base;
        let fg=p.ink;
        let on=if sys.theme==2{p.action}else if ios{"#176ccd"}else if self.recipe.device==5{"#305fcb"}else{"#296b58"};
        let off=if p.dark{p.control}else{p.card};
        d.rect(panel,x,y-34.,width,height+34.,30.);
        let u=x+15.;
        let width=width-30.;
        let header=if small{32.}else{59.};
        d.label(if ios{"Пункт управления"}else{"Пт, 18 декабря"},u+3.,y+header*0.52,if small{15}else{19},fg);
        d.end(if sys.flags[2]{"Авиа"}else if sys.flags[0]{"Uzor Wi-Fi"}else if sys.flags[1]{"5G"}else{"Нет сети"},
            u+width-2.,y+header*0.52,13,fg);
        let body=y+header;
        let footer=y+height-78.;
        let tall=ios&&!small;
        let n=if small{3}else{2};
        let row=(footer-body-if tall{12.}else{62.})/(6/n) as f64;
        let cell=(width-if tall{76.}else{0.})/n as f64;
        for i in 0..6{
            let left=u+(i%n) as f64*cell;
            let top=body+(i/n) as f64*row;
            let active=sys.enabled(i);
            let col=if active{WHITE}else{fg};
            let rr=Rect::new(left,top,cell-6.,row-6.);
            let hot=d.hit(A::Quick(i),rr.x,rr.y,rr.width,rr.height);
            let fill=if active{if ios&&i==1{"#189660"}else if i==2{"#e78320"}else{on}}else{off};
            let radius=if ios||self.recipe.device==5{16.}else{rr.height/2.};
            d.rect(fill,rr.x,rr.y,rr.width,rr.height,radius);
            if hot{d.c.set_stroke_color("#a0b8d7");d.c.set_stroke_width(1.5);d.c.stroke_rounded_rect(rr.x,rr.y,rr.width,rr.height,radius);}
            if tall{
                glyph(d,i,rr.center_x(),rr.center_y()-9.,25.,col);
                d.mid(LABEL[i],rr.center_x(),rr.center_y()+16.,12,col);
            }else{
                glyph(d,i,left+21.,rr.center_y(),20.,col);
                d.label(LABEL[i],left+41.,rr.center_y(),14,col);
            }
        }
        let slider=if tall{Rect::new(u+width-64.,body,60.,3.*row-6.)}
            else{Rect::new(u,footer-55.,width,39.)};
        let (sx,sy,sw,sh)=(slider.x,slider.y,slider.width,slider.height);
        d.hit(A::Frame(7),sx,sy,sw,sh);
        d.rect(if tall{"#0d1934"}else{"#8799b655"},sx,sy,sw,sh,sw.min(sh)/2.);
        d.c.save();
        d.c.begin_path();d.c.rounded_rect(sx,sy,sw,sh,sw.min(sh)/2.);d.c.clip();
        if tall{d.rect("#fff7db",sx,sy+sh*(1.-sys.brightness),sw,sh,0.);}
        else{d.rect("#f9d689",sx,sy,sw*sys.brightness,sh,0.);}
        d.c.restore();
        glyph(d,6,if tall{slider.center_x()}else{sx+23.},if tall{slider.bottom()-29.}else{slider.center_y()},25.,
            if sys.brightness>0.15{"#273355"}else{fg});
        for (i,t) in THEME_LABEL.iter().enumerate(){
            let width=width/3.;
            let left=u+i as f64*width;
            d.hit(A::Theme(i),left,footer,width-3.,38.);
            d.rect(if i==sys.theme{on}else{off},left,footer,width-3.,38.,13.);
            d.mid(t,left+width/2.,footer+19.,14,if i==sys.theme{WHITE}else{fg});
        }
        d.rect(fg,w/2.-24.,footer+56.,48.,4.,2.);
        if f>=1.{
            d.hit(A::Frame(2),0.,footer+40.,w,h-footer-40.);
        }else{d.hits.clear();}
    }

}
