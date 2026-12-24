//! Original desktop, launcher, system tray and phone styling in Uzor primitives.
use super::*;
use super::paint::clear;
use super::system::glyph;
use uzor_framework::widgets::simulator::Layout;

const WHITE:&str="#ffffff";
const INK:&str="#172333";

#[cfg(not(target_arch="wasm32"))]
pub(super) struct Wallpaper{
    os:usize,theme:usize,image:uzor_export::RgbaImage,
}

// Stacked folds with a bright edge. Gradients are anchored to the virtual display.
fn folds(d:&mut Draw<'_>,w:f64,h:f64,os:usize,theme:usize){
    let palette=match os {
        _ if theme==1=>["#0c0c18","#42122b","#d62249","#491043","#ff8590","#130d20","#fff1fe","#8d1440"],
        _ if theme==2=>["#fbd596","#c9613e","#ec7b38","#a03b3d","#884333","#461935","#ffdda9","#b45235"],
        0=>["#d2f3ff","#559ef5","#20b5fc","#063cba","#1d6bdb","#02196a","#9fdfff","#0895eb"],
        2=>["#330d36","#c02f63","#ed6f36","#882056","#bd2a58","#43154a","#fb9b52","#8c235a"],
        _=>["#123958","#4f8e98","#8acabd","#326579","#e7a477","#813e54","#f6dca3","#44988d"],
    };
    art::wash(d,Rect::new(0.,0.,w,h),0.,palette[0],palette[1]);
    for k in 0..10{
        let i=k as f64;
        d.c.begin_path();d.c.move_to(0.,h);
        for n in 0..=125{
            let u=n as f64/125.;
            let v=if os==2{
                0.18+i*0.075+0.38*(u-0.18-i*0.06).abs()+0.09*(u*5.+i).sin()
            }else{
                0.37+i*0.061+0.235*(u*5.6+i*0.46).sin()+0.072*(u*11.-i*0.19).cos()
            };
            d.c.line_to(u*w,v*h);
        }
        d.c.line_to(w,h);d.c.close_path();
        d.c.fill_linear_gradient(&[(0.,palette[6]),(0.23,palette[2+2*(k%2)]),(0.52,palette[5]),
            (0.79,palette[7]),(1.,palette[3])],0.,h*(0.14+i*0.044),w,h*(0.73+i*0.042));
    }
}

fn app_mark(page:&Human,d:&mut Draw<'_>,index:usize,x:f64,y:f64,s:f64,circle:bool){
    if circle{
        d.c.save();
        d.c.begin_path();d.c.arc(x+s/2.,y+s/2.,s/2.,0.,std::f64::consts::TAU);d.c.clip();
    }
    page.app_mark(d,index,x,y,s);
    if circle{d.c.restore();}
}
pub(super) fn grid(d:&mut Draw<'_>,x:f64,y:f64,ink:&str){
    for j in -1..=1{for i in -1..=1{
        d.dot(ink,x+i as f64*7.,y+j as f64*7.,2.15);
    }}
}
impl Human{
    pub(super) fn app_mark(&self,d:&mut Draw<'_>,i:usize,x:f64,y:f64,s:f64){
        if i<=HQ{art::icon(d,i,x,y,s);return;}
        let product=Product::at(i);
        let (top,bottom)=match i{
            HATCH=>("#35312d","#141110"),MARKET=>("#243857","#090f20"),
            OASIS=>("#ffda98","#c56449"),_=>("#24466a","#121929"),
        };
        d.rect("#090c2744",x,y+2.,s,s,s*0.28);
        art::wash(d,Rect::new(x,y,s,s),s*0.28,top,bottom);
        d.c.set_stroke_color("#ffffff57");d.c.set_stroke_width(1.);
        d.c.stroke_rounded_rect(x+0.5,y+0.5,s-1.,s-1.,s*0.28);
        if self.guest.linked(){
            d.c.save();
            self.guest.icon(d.c,Rect::new(x,y,s,s).inset(s*0.10),product);
            d.c.restore();
        }else{
            d.mid(["H","M","M","J"][i-HATCH],x+s/2.,y+s/2.,(s*0.5) as i32,WHITE);
        }
    }
    fn wallpaper(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let (os,theme)=(self.recipe.os,self.sys.theme);
        let paint=|surface:&mut Draw<'_>|{
            if os==1{self.landscape(surface,w,h);}else{folds(surface,w,h,os,theme);}
            if os==0{
                let shade=(w*0.35).clamp(170.,465.);
                surface.c.begin_path();surface.c.rect(0.,0.,shade,h);
                surface.c.fill_linear_gradient(&[(0.,"#03225298"),(0.35,"#063c7745"),(1.,"#0d4c8800")],0.,0.,shade,0.);
            }
        };
        // The native take draws both the live scene and a sequence of PNGs.
        // Retain just the static layer at the actual output resolution.
        #[cfg(not(target_arch="wasm32"))]
        {
            let mut slot=self.wallpaper.borrow_mut();
            if !self.app.take.active{*slot=None;}
            else if w.fract()==0.&&h.fract()==0.&&w*h<=8_388_608.&&d.c.dpr()==1.{
                if let Some(target)=d.c.image_painter(){
                    let size=(w as u32,h as u32);
                    if !slot.as_ref().is_some_and(|v|v.os==os&&v.theme==theme&&(v.image.width,v.image.height)==size){
                        let spec=crate::boring::take::spec(size.0,size.1);
                        *slot=uzor_export::render_to_rgba(&spec,|c|{
                            paint(&mut Surface{c,x:0.,y:0.,scale:1.,hot:None,hits:vec![],geometry:None});
                        }).ok().map(|image|Wallpaper{os,theme,image});
                    }
                    if let Some(Wallpaper{image,..})=slot.as_ref(){
                        target.draw_image_rgba(&image.rgba,image.width,image.height,0.,0.,w,h);
                        return;
                    }
                }
            }
        }
        paint(d);
    }

    pub(super) fn desktop(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let os=self.recipe.os;
        let active=if self.screen==HOME{HOME}else if self.recipe.web{4}else if self.screen==0&&self.app.work.active&&self.app.work.edit{1}else if self.screen==HQ{self.guest.product.index()}else{self.screen};
        let p=self.sys.palette();
        self.wallpaper(d,w,h);
        let linux=os==2;
        let mac=os==1;
        if os==0{
            // The desktop shortcuts occupy only exposed space.
            let safe=self.sim.layout(self.device_area(Rect::new(0.,0.,w,h))).map(|l|l.body.x).unwrap_or(w);
            if self.screen==HOME||safe>99.{
                let pitch=((h-70.)/9.).clamp(72.,96.);
                let rows=((h-70.)/pitch).floor().max(1.) as usize;
                for (j,i) in [1,HATCH,MARKET,OASIS,JOURNAL,HQ,4,6,5].into_iter().enumerate(){
                    let top=12.+(j%rows) as f64*pitch;
                    let x=51.+(j/rows) as f64*98.;
                    if x+47.>if self.screen==HOME{w}else{safe}{break;}
                    let size=(pitch-33.).min(44.);
                    let font=if i==MARKET{12}else{13};
                    if d.hit(if i==6{A::Switcher}else{A::Shortcut(i)},x-46.,top,92.,pitch-2.){d.rect("#ffffff45",x-46.,top,92.,pitch-2.,6.);}
                    self.app_mark(d,i,x-size/2.,top+4.,size);
                    d.mid(APPS[i].1,x,top+size+21.,font,INK);
                    d.mid(APPS[i].1,x,top+size+20.,font,WHITE);
                    if i==HQ&&self.screen==HOME&&self.app.hot==Some(A::Shortcut(HQ))&&w>=442.{
                        d.rect("#111c30ed",x+50.,top+11.,312.,34.,7.);
                        d.label("Hatchery, MyLittleChart, Mirage и Журнал",x+62.,top+28.,13,WHITE);
                    }
                }
            }
            self.windows_bar(d,w,h);
        }else{
            d.rect(if p.dark{"#141317ed"}else if self.sys.theme==2{"#452c20dc"}else if mac{"#13112670"}else{"#15131b"},0.,0.,w,32.,0.);
            if linux{
                d.rect(if self.sys.theme==2{"#392217e8"}else if p.dark{"#101015ee"}else{"#1c1725dc"},0.,32.,62.,h-32.,0.);
                clear(d,A::Menu,Rect::new(4.,0.,110.,32.),"Обзор",WHITE);
                if w>540.{d.mid("18 дек   09:41",w/2.,16.,14,WHITE);}
                if d.hit(A::Home,6.,h-56.,50.,50.){d.rect("#ffffff24",6.,h-56.,50.,50.,8.);}
                grid(d,31.,h-31.,WHITE);
            }else{
                for j in 0..3{d.rect(["#9ee3d6","#c0afff","#ffc784"][j],14.+j as f64*6.,7.+j as f64*2.,4.,17.-j as f64*2.,2.);}
                clear(d,A::Menu,Rect::new(37.,0.,65.,32.),"Uzor",WHITE);
                if w>750.{
                    for (n,(a,t)) in [(A::Shortcut(5),"Файл"),(A::Shortcut(1),"Вид"),(A::Home,"Окно"),(A::Shortcut(3),"Терминал")].into_iter().enumerate(){
                        clear(d,a,Rect::new(102.+n as f64*72.,0.,if n==3{98.}else{72.},32.),t,WHITE);
                    }
                }
                d.end("Пт, 18 дек.   09:41",w-15.,16.,13,WHITE);
                let width=(w-20.).min(884.);
                let x=(w-width)/2.;
                d.rect(if p.dark{"#14141ab5"}else if self.sys.theme==2{"#f0aa7766"}else{"#f3f5ff3b"},x,h-86.,width,76.,23.);
                d.c.set_stroke_color("#ffffff6a");d.c.set_stroke_width(1.);
                d.c.stroke_rounded_rect(x,h-86.,width,76.,23.);
            }
            if w>340.{
                let end=if linux{w-9.}else{w-151.};
                if d.hit(A::Status,end-64.,0.,64.,32.){d.rect("#ffffff24",end-64.,1.,64.,30.,5.);}
                glyph(d,if self.sys.flags[2]{2}else if self.sys.flags[0]{0}else{1},end-47.,16.,20.,WHITE);
                glyph(d,3,end-18.,16.,21.,WHITE);
                if w>625.{clear(d,A::Switcher,Rect::new(end-180.,0.,114.,32.),"Устройство",WHITE);}
            }
        }
        if os!=0&&self.guest.linked(){
            let (x,y)=(w-if mac{if w>625.{356.}else{234.}}else if w>625.{217.}else{90.},16.);
            let hot=d.hit(A::Tray,x-16.,y-15.,32.,30.);
            if hot{d.rect("#ffffff45",x-16.,y-15.,32.,30.,5.);}
            self.app_mark(d,self.guest.product.index(),x-11.,y-11.,22.);
        }
        let order=&DOCK;
        for (index,&i) in order.iter().enumerate(){
            let (cx,cy,cell,size)=match os{
                0=>{let (cell,start)=desktop::windows_slots(w);(start+(index as f64+1.5)*cell,h-27.,cell,31.)}
                1=>{let cell=((w-38.)/HOME as f64).min(72.);(w/2.+(index as f64-5.5)*cell,h-50.,cell,51.)}
                _=>{let cell=((h-106.)/HOME as f64).min(62.);(31.,41.+(index as f64+0.5)*cell,cell,42.)}
            };
            let hot=d.hit(A::Launch(i),cx-cell/2.,cy-cell/2.,cell,cell);
            if !mac&&(hot||active==i){
                d.rect(if linux{"#ffffff24"}else{p.card},cx-cell/2.+3.,cy-cell/2.+3.,cell-6.,cell-6.,8.);
            }
            let distance=match self.app.hot{Some(A::Launch(j))=>index.abs_diff(order.iter().position(|k|*k==j).unwrap_or(10)),_=>10};
            let grow=if mac{match distance{0=>15.,1=>5.,_=>0.}}else if hot{2.}else{0.};
            let s=f64::min(size,cell-7.)+grow;
            self.app_mark(d,i,cx-s/2.,cy-s/2.-grow/2.,s);
            if i==self.guest.product.index()&&self.running&&active!=i{
                if linux{d.dot("#adc7ff",5.,cy,2.4);}
                else{d.dot(if mac{WHITE}else{p.accent},cx,h-if mac{16.}else{6.},2.4);}
            }
            if i==active{
                if linux{d.rect("#ff8b45",2.,cy-3.,5.,6.,2.);}
                else if mac{d.dot(WHITE,cx,h-16.,2.5);}
                else{d.rect(p.accent,cx-7.,h-7.,14.,3.,1.5);}
            }
            if hot{
                let x=if linux{111.}else{cx.clamp(52.,(w-52.).max(52.))};
                let y=if linux{cy}else if mac{h-114.}else{h-77.};
                if !linux||self.screen==HOME{
                    d.rect(p.card,x-52.,y-14.,104.,28.,7.);
                    d.mid(APPS[i].1,x,y,13,p.ink);
                }
            }
        }
    }

    pub(super) fn menu(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let win=self.recipe.os==0;
        let width=(w-24.).min(if win{436.}else{274.});
        let height=(h-86.).min(if win{360.}else{505.});
        let x=if win{(w-width)/2.}else{9.};
        let y=if win{h-height-68.}else{37.};
        let p=self.sys.palette();
        self.dismiss_regions(d,w,h,Rect::new(x,y,width,height));
        d.c.save();d.c.translate(d.x,d.y);
        d.rect("#0d16323b",x-3.,y+3.,width+6.,height+4.,17.);
        d.rect(p.base,x,y,width,height,15.);
        d.label(if win{"Закреплённые"}else{"Приложения"},x+20.,y+27.,16,p.ink);
        clear(d,A::Menu,Rect::new(x+width-49.,y+6.,40.,38.),"×",p.ink);
        clear(d,A::Home,Rect::new(x+width-132.,y+6.,78.,38.),"Домой",p.accent);
        let cols=if win{4}else{1};
        let cw=(width-22.)/cols as f64;
        let ch=(height-58.)/(HOME/cols) as f64;
        for (index,i) in DOCK.into_iter().enumerate(){
            let a=A::Launch(i);
            let name=if i==0&&!self.app.work.active{"Задания"}else{APPS[i].1};
            let u=x+11.+(index%cols) as f64*cw;
            let v=y+47.+(index/cols) as f64*ch;
            if d.hit(a,u,v,cw,ch){d.rect(p.hover,u,v,cw,ch,6.);}
            let s=if win{(ch-29.).clamp(15.,42.)}else{(ch-5.).clamp(12.,23.)};
            let cx=if win{u+cw/2.}else{u+21.};
            let cy=if win{v+ch/2.-8.}else{v+ch/2.};
            self.app_mark(d,i,cx-s/2.,cy-s/2.,s);
            if win{d.mid(name,cx,cy+s*0.5+14.,if i==MARKET{12}else{13},p.ink);}
            else{d.label(name,u+47.,cy,14,p.ink);}
        }
        d.c.restore();
    }

    pub(super) fn chrome_detail(&self,d:&mut Draw<'_>,l:Layout){
        let top=l.status_or_caption();
        let s=l.scale;
        let y=top.center_y();
        if self.recipe.device==0{
            if self.recipe.os==1{
                for (hit,r) in l.caption_controls(){
                    let color=match hit{Hit::Close=>"#ff6059",Hit::Minimize=>"#ffbd44",_=>"#2bc950"};
                    d.dot(color,r.center_x(),r.center_y(),6.2*s);
                }
            }
            if self.recipe.os==0&&!self.custom_title()&&l.screen.width>500.*s{
                let x=if self.recipe.left{top.x+95.*s}else{top.x+9.*s};
                art::icon(d,if self.recipe.web{4}else if self.screen==0&&self.app.work.active&&self.app.work.edit{1}else{self.screen},x,y-9.*s,18.*s);
            }
            return;
        }
        let ios=self.recipe.os==3;
        let color=WHITE;
        let a=top.x+if ios{31.}else{15.}*s;
        d.label("9:41",a,y,(15.*s).round() as i32,color);
        let mut end=top.right()-51.*s;
        if self.sys.flags[3]{glyph(d,3,end,y,18.*s,"#fdcc6c");end-=22.*s;}
        if self.sys.flags[0]{glyph(d,0,end,y,18.*s,color);end-=22.*s;}
        if self.sys.flags[1]{glyph(d,1,end,y,16.*s,color);end-=21.*s;}
        if self.sys.flags[2]{glyph(d,2,end,y,18.*s,color);}
        if self.sys.flags[4]{glyph(d,4,a+49.*s,y,14.*s,color);}
        if !ios&&self.sys.flags[5]{glyph(d,5,a+66.*s,y,14.*s,color);}
        if self.recipe.device>=2&&self.recipe.device!=3{
            let x=top.center_x()+if ios{22.*s}else{0.};
            d.dot("#17263b",x,y,4.*s);
            d.dot("#46607e",x-s,y-s,1.4*s);
        }
        if !ios{
            let r=l.home_strip();
            let x=r.center_x();
            let y=r.center_y();
            d.rect("#12161e",x-r.width*0.20,y-5.*s,r.width*0.4,10.*s,0.);
            d.c.set_stroke_color("#e2e8ef");d.c.set_stroke_width(1.7*s);
            d.c.begin_path();d.c.arc(x,y,6.*s,0.,std::f64::consts::TAU);d.c.stroke();
            let u=x-r.width*0.29;
            d.path(WHITE,&[(u+3.*s,y-6.*s),(u-4.*s,y),(u+3.*s,y+6.*s)],1.8*s);
            d.c.stroke_rounded_rect(x+r.width*0.29-5.*s,y-5.*s,10.*s,10.*s,2.*s);
        }
    }

    pub(super) fn landscape(&self,d:&mut Draw<'_>,w:f64,h:f64){
        art::landscape(d,w,h);
        if self.sys.theme!=0{d.rect(if self.sys.theme==1{"#06092173"}else{"#a549143e"},0.,0.,w,h,0.);}
    }

    pub(super) fn android(&self,d:&mut Draw<'_>,w:f64,h:f64){
        folds(d,w,h,4,self.sys.theme);
        let p=self.sys.palette();
        let short=h<525.;
        if !short{
            d.label("Пт, 18 дек.",24.,46.,18,WHITE);
            d.label("09:41",20.,if h<620.{88.}else{116.},if h<620.{52}else{76},WHITE);
            let r=Rect::new(20.,if h<620.{130.}else{171.},w-40.,(h*0.17).min(151.));
            if d.hit(A::Shortcut(1),r.x,r.y,r.width,r.height){d.rect(p.hover,r.x,r.y,r.width,r.height,28.);}
            else{d.rect(p.base,r.x,r.y,r.width,r.height,28.);}
            let doc=&self.app.work.doc;
            let name=if doc.name.chars().count()>14{format!("{}…",doc.name.chars().take(13).collect::<String>())}else{doc.name.clone()};
            let count=doc.panels.len();
            let links=doc.panels.iter().filter(|p|p.source.is_some()).count();
            let detail=if count==0{"Создать приложение".to_owned()}else{format!("Панелей {count}   Связей {links}")};
            d.label("Boring",r.x+20.,r.y+21.,14,p.accent);
            d.label(&name,r.x+19.,r.center_y(),if r.width>345.{22}else{18},p.ink);
            d.label(&detail,r.x+20.,r.bottom()-21.,13,p.ink);
            let side=(r.height-32.).min(r.width*0.31).min(105.);
            let (x,y)=(r.right()-side-18.,r.center_y()-side*0.5);
            if count==0{
                art::icon(d,1,x+side*0.12,y+side*0.12,side*0.76);
            }else{
                // Read the live document. The shortcut never paints or activates the hidden app.
                let used=|zone|doc.panels.iter().any(|p|p.zone==zone);
                let width=|zone:usize|if used(zone){side*doc.sizes[zone-1] as f64/100.}else{0.};
                let (l,r,b)=(width(1),width(2),width(3));
                d.rect(p.rule,x,y,side,side,10.);
                d.rect(p.accent,x+5.,y+5.,side-10.,6.,2.);
                let h=side-b-20.;
                if l>0.{d.rect(p.control,x+5.,y+15.,(l-3.).max(2.),h,3.);}
                if r>0.{d.rect(p.control,x+side-r-2.,y+15.,(r-3.).max(2.),h,3.);}
                if b>0.{d.rect(p.control,x+5.,y+side-b-1.,side-10.,(b-4.).max(2.),3.);}
                d.rect(p.card,x+5.+l,y+15.,(side-l-r-10.).max(2.),h,3.);
            }
        }
        let cols=if short&&w>540.{6}else{4};
        let rows=HOME/cols;
        let ceiling=if short{12.}else{(if h<620.{138.}else{183.})+(h*0.17).min(151.)};
        let pitch=((h-ceiling-12.)/rows as f64).min(112.);
        let cell=((w-10.)/cols as f64).min(108.);
        for (n,i) in [1,HQ,4,6,HATCH,MARKET,OASIS,JOURNAL,0,2,3,5].into_iter().enumerate(){
            let center=w/2.+((n%cols) as f64-(cols-1) as f64*0.5)*cell;
            let y=h-12.-pitch*(1+n/cols) as f64;
            let hot=d.hit(A::Launch(i),center-cell/2.,y,cell,pitch);
            let side=(pitch-23.).min(cell-10.).min(55.)+if hot{3.}else{0.};
            let top=y+(pitch-side-18.)*0.5;
            app_mark(self,d,i,center-side/2.,top,side,true);
            let font=if i==MARKET||cell<82.{11}else{13};
            d.mid(APPS[i].1,center,top+side+14.,font,INK);
            d.mid(APPS[i].1,center,top+side+13.,font,WHITE);
        }
    }
}
