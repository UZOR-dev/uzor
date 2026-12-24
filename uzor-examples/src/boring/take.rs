//! User-initiated screen and pointer takes. No global input or desktop capture.
use super::*;
use uzor_framework::{automation::CursorFrame,Point};

#[derive(Default)]
pub(crate) struct Take{
    pub active:bool,pub shot:bool,
    pub pointer:std::cell::Cell<Option<CursorFrame>>,events:Vec<Value>,
    start:u64,#[cfg(not(target_arch="wasm32"))]last:u64,frames:usize,prev:Option<(Option<(f64,f64)>,bool,u64)>,
    samples:Vec<Value>,images:Vec<Value>,original:Value,pub output:String,
    #[cfg(not(target_arch="wasm32"))]
    dir:std::path::PathBuf,
}
impl Take{
    pub fn info(&self)->Value{
        json!({"active":self.active,"frames":self.frames,"samples":self.samples.len(),"output":self.output})
    }
    pub fn event(&mut self,now:u64,id:String,revision:u64){
        if self.events.len()<20000{
            self.events.push(json!({"ms":now.saturating_sub(self.start),"id":id,"revision":revision}));
        }
    }
    pub fn data(&self)->Value{
        json!({"format":"uzor.bs.take/1","initial":self.original,"pointer":self.samples,"actions":self.events,"images":self.images})
    }
}

#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
extern "C"{
    #[wasm_bindgen(catch,js_name=uzorBoringMedia)]
    fn media(action:&str,data:&str)->Result<(),JsValue>;
}
#[cfg(not(target_arch="wasm32"))]
fn directory()->Result<std::path::PathBuf,String>{
    use std::{time::SystemTime,fs};
    let root=std::env::var_os("UZOR_BORING_OUT").map(std::path::PathBuf::from)
        .unwrap_or_else(||std::env::temp_dir().join("Uzor Boring"));
    fs::create_dir_all(&root).map_err(|e|e.to_string())?;
    let stamp=SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir=root.join(format!("{stamp}-{}",std::process::id()));
    fs::create_dir(&dir).map_err(|e|e.to_string())?;
    Ok(dir)
}

impl Boring{
    #[cfg(target_arch="wasm32")]
    pub(super) fn publish_project(&mut self){
        self.work.notice=if media("html",&self.project().to_string()).is_ok(){
            "Приложение сохранено в HTML"
        }else{"Не удалось сохранить приложение"}.into();
    }

    pub(super) fn export_project(&mut self){
        let data=serde_json::to_string_pretty(&self.project()).unwrap();
        #[cfg(not(target_arch="wasm32"))]
        let result=directory().and_then(|dir|{
            let path=dir.join("project.json");
            std::fs::write(&path,data).map_err(|e|e.to_string())?;
            Ok(path.display().to_string())
        });
        #[cfg(target_arch="wasm32")]
        let result=media("project",&data).map(|_|"project.json".to_string());
        self.work.notice=match result{
            Ok(path)=>{
                self.take.output=path;
                if cfg!(target_arch="wasm32"){"Проект сохранён".into()}
                else if std::env::var_os("UZOR_BORING_OUT").is_some(){"Проект сохранён в UZOR_BORING_OUT".into()}
                else{"Проект сохранён в %TEMP%\\Uzor Boring".into()}
            }
            Err(_)=>"Не удалось сохранить проект".into()
        };
    }

    pub(super) fn toggle_take(&mut self){
        if self.take.active{
            self.take.active=false;
            let data=self.take.data().to_string();
            #[cfg(not(target_arch="wasm32"))]
            let result=std::fs::write(self.take.dir.join("take.json"),data);
            #[cfg(target_arch="wasm32")]
            let result=media("stop",&data);
            self.work.notice=if result.is_ok(){"Запись сохранена"}else{"Не удалось завершить запись"}.into();
            return;
        }
        let mut take=Take{active:true,start:self.clock,original:self.project(),..Default::default()};
        #[cfg(not(target_arch="wasm32"))]
        {
            let Ok(path)=directory()else{self.work.notice="Папка недоступна".into();return;};
            take.output=path.display().to_string();
            take.dir=path;
        }
        #[cfg(target_arch="wasm32")]
        {
            if media("start","").is_err(){self.work.notice="Запись экрана недоступна".into();return;}
            take.output="Uzor-Take.zip".into();
        }
        self.take=take;
    }

}

impl Workshop{
    /// Drawing a thumbnail or an observation must not move the next drag in the editor.
    pub(super) fn projected<R>(&self,draw:impl FnOnce()->R)->R{
        let layout=(self.viewport.get(),self.compact.get(),self.phone.get());
        let canvas=self.canvas.layout.take();
        let scene=self.scene().map(|s|(&s.layout,s.layout.get()));
        let panels:Vec<_>=self.live.values().map(|p|(p,p.board.get(),p.scroll_max.get())).collect();
        let result=draw();
        self.viewport.set(layout.0);
        self.canvas.layout.replace(canvas);
        if let Some((cell,saved))=scene{cell.set(saved);}
        self.compact.set(layout.1);
        self.phone.set(layout.2);
        for (panel,board,max) in panels{
            panel.board.set(board);
            panel.scroll_max.set(max);
        }
        result
    }
}

pub(crate) fn spec(width_px:u32,height_px:u32)->uzor_export::ExportSpec{
    uzor_export::ExportSpec{width_px,height_px,dpr:1.,background:None}
}

pub(crate) trait Capture:Scene{
    /// Keep hit geometry and the exported frame on the same draw pass.
    fn png(&self,b:Rect,cursor:Option<CursorFrame>)->Result<(Vec<u8>,Vec<(A,Rect)>),String>{
        let (w,h)=(b.width.ceil() as u32,b.height.ceil() as u32);
        if w==0||h==0||u64::from(w)*u64::from(h)>16_777_216{return Err("invalid viewport".into());}
        let mut hits=Vec::new();
        let bytes=uzor_export::render_to_png(&spec(w,h),|ctx|{
            ctx.translate(-b.x,-b.y);
            hits=self.model().work.projected(||self.draw(ctx,b));
            if let Some(frame)=cursor{frame.draw(ctx);}
        }).map_err(|e|e.to_string())?;
        Ok((bytes,hits))
    }

    fn capture(&mut self,now:u64,point:Option<(f64,f64)>,down:bool,c:&mut dyn RenderContext){
        let shot=std::mem::take(&mut self.model_mut().take.shot);
        if !self.model().take.active&&!shot{return;}
        let hit=self.model().pressed.or_else(||point.and_then(|p|self.model().over(p)));
        let cursor=self.model().take.pointer.get().or_else(||point.map(|(x,y)|CursorFrame{point:Point::new(x,y),pressed:down,
            icon:hit.map(|a|self.icon(a,down)).unwrap_or_default()}));
        let sample=(point,down,self.model().revision);
        let ms=now.saturating_sub(self.model().take.start);
        let changed=self.model().take.prev!=Some(sample);
        if self.model().take.active{
            if let Some(frame)=cursor{frame.draw(c);}
            if changed{
                let target=hit.map(|a|a.id(self));
                let data=json!({"ms":ms,"xy":point,"down":down,"target":target,"pointer":self.pointer_snapshot(),
                    "revision":self.model().revision,"size":[self.model().area.width,self.model().area.height]});
                self.model_mut().take.samples.push(data);
                self.model_mut().take.prev=Some(sample);
            }
        }
        #[cfg(target_arch="wasm32")]
        if shot{
            self.model_mut().work.notice=if media("shot","").is_ok(){"Снимок сохранён"}else{"Снимок недоступен"}.into();
        }
        #[cfg(not(target_arch="wasm32"))]
        if shot||changed&&(self.model().take.frames==0||ms.saturating_sub(self.model().take.last)>=180){
            let result=(||->Result<(),String>{
                let (data,_)=self.png(self.model().area,cursor)?;
                let (dir,name)=if self.model().take.active{
                    (self.model().take.dir.clone(),format!("frame-{:04}.png",self.model().take.frames))
                }else{(directory()?,"screen.png".to_string())};
                let path=dir.join(&name);
                std::fs::write(&path,data).map_err(|e|e.to_string())?;
                if self.model().take.active{
                    let rev=self.model().revision;
                    self.model_mut().take.images.push(json!({"ms":ms,"file":name,"revision":rev}));
                    self.model_mut().take.frames+=1;self.model_mut().take.last=ms;
                }else{self.model_mut().take.output=path.display().to_string();}
                Ok(())
            })();
            if result.is_err(){
                if self.model().take.active{self.model_mut().toggle_take();}
                self.model_mut().work.notice="Ошибка записи кадра".into();
            }else if shot{self.model_mut().work.notice="Снимок сохранён".into();}
        }
        if self.model().take.active&&(self.model().take.samples.len()>=20000||self.model().take.frames>=180){self.model_mut().toggle_take();}
    }

    /// Use the same display-space measurement as Studio. Return controls intersecting
    /// changed tiles so an observer can test the visible effect of an input.
    fn vision(&self,params:&Value)->Result<Value,String>{
        use uzor_framework::production::observation::{Grid,COLS,ROWS};
        let b=self.model().area;
        let w=b.width.ceil() as usize;
        let h=b.height.ceil() as usize;
        if w<COLS||h<ROWS||w.saturating_mul(h)>16_777_216{return Err("invalid viewport".into());}
        let threshold=params.get("threshold").map(|v|v.as_u64().filter(|n|(1..=255).contains(n))
            .ok_or("expected threshold 1..255")).transpose()?.unwrap_or(8) as u8;
        let previous=params.get("previous").map(|v|{
            let tiles:Vec<[u8;4]>=serde_json::from_value(v.clone()).map_err(|_|"invalid grid")?;
            tiles.try_into().map(Grid).map_err(|_|"invalid grid size")
        }).transpose()?;
        let mut targets=Vec::new();
        let image=uzor_export::render_to_rgba(&spec(w as u32,h as u32),|ctx|{
            ctx.translate(-b.x,-b.y);
            targets=self.model().work.projected(||self.draw(ctx,b));
        }).map_err(|e|e.to_string())?;
        let grid=Grid::from_rgba(&image.rgba,w,h).ok_or("invalid frame")?;
        let heat=if let Some(prev)=&previous{grid.difference(prev)}else{grid.0.map(|p|p[3])};
        let regions=Grid::regions(&heat,threshold);
        let areas:Vec<_>=regions.iter().take(24).map(|region|{
            let [l,t,r,d]=region.bounds;
            let x0=b.x+(l*w/COLS) as f64;
            let x1=b.x+(r*w/COLS) as f64;
            let y0=b.y+(t*h/ROWS) as f64;
            let y1=b.y+(d*h/ROWS) as f64;
            let ids:Vec<_>=targets.iter().filter(|(_,r)|r.x<x1&&r.right()>x0&&r.y<y1&&r.bottom()>y0)
                .map(|(a,_)|a.id(self)).collect();
            json!({"rect":[x0,y0,x1-x0,y1-y0],"mass":region.mass,"controls":ids})
        }).collect();
        Ok(json!({"revision":self.model().revision,"size":[w,h],"grid":[COLS,ROWS],"token":&grid.0[..],
            "metric":if previous.is_some(){"rgb-edge-delta"}else{"edge-contrast"},"areas":areas}))
    }
}

impl<T:Scene> Capture for T{}
