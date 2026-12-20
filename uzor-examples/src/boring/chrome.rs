//! An empty cell, a drag region or a single command. A command never has two owners.
use super::{workshop::Document,Workshop,W};

pub(super) const KEYS:[&str;14]=["empty","drag","project","gallery","layouts","style","panels","zoom","snapshot","export","edit","atlas","record","terminal"];
pub(super) const NAMES:[&str;14]=["Стереть","Захват","Проект","Образцы","Макеты","Окно","Панели","Фокус","Снимок","Экспорт","Правка","Атлас","Запись","Консоль"];
pub(super) const SMALL:[&str;14]=["·","↔","П","Об","М","О","Сл","Ф","Сн","Э","Из","А","●",">_"];

impl Document{
    pub fn line(&self,z:usize)->bool{
        self.seams[z-1].unwrap_or(self.style[3]==1)
    }
    pub fn strip(&self)->[usize;20]{
        self.chrome.unwrap_or(if self.style[0]==3{
            [2,1,3,4,5,1,1,1,1,1,6,1,1,1,7,1,1,9,8,10]
        }else{[0;20]})
    }
}
impl Workshop{
    pub fn set_slot(&mut self,at:usize,tool:usize){
        let mut strip=self.doc.strip();
        if tool>1{
            for i in &mut strip{if *i==tool{*i=0;}}
        }
        strip[at]=tool;
        self.doc.style[0]=3;self.doc.chrome=Some(strip);
    }
    pub fn drop_tool(&mut self,op:W,at:usize){
        let old=self.doc.clone();
        match op{
            W::Tool(tool)=>{self.set_slot(at,tool);self.tool=tool;}
            W::Slot(from)=>{
                let mut strip=self.doc.strip();strip.swap(from,at);
                self.doc.style[0]=3;self.doc.chrome=Some(strip);
            }
            _=>return,
        }
        self.remember(old);
    }
    pub fn command(&self,tool:usize)->Option<W>{
        Some(match tool{
            2=>W::Project,3=>W::Gallery,4=>W::Lab,5=>W::Style,
            6=>if self.doc.menu{W::Menu}else{W::Layers},7=>W::MaximizePane,
            8=>W::Snapshot,9=>W::Export,10=>W::Run,11=>W::Atlas,12=>W::Track,13=>W::Terminal,
            _=>return None,
        })
    }
}
