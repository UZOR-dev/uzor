//! UTF-8 entry and selection gestures shared by worksheet hosts.
use crate::workbook::{At, Range, translate};
use std::ops::Range as Span;

#[derive(Clone,Debug)]
pub struct Entry {
    pub at: At,
    text:String,
    caret:usize,
    anchor:usize,
    reference: Option<Span<usize>>,
}
impl Entry {
    pub fn new(at:At,text:String)->Self{
        let caret=text.len();
        Self{at,text,caret,anchor:caret,reference:None}
    }
    pub fn text(&self)->&str{&self.text}
    pub fn caret(&self)->usize{self.caret}
    pub fn span(&self)->Span<usize>{self.anchor.min(self.caret)..self.anchor.max(self.caret)}
    pub fn select_all(&mut self){ self.anchor=0; self.caret=self.text.len(); self.reference=None; }
    pub fn insert(&mut self, text:&str) {
        let span=self.span();
        let mut available=8192usize.saturating_sub(self.text.len()-span.len());
        let next:String=text.chars().filter(|c|!c.is_control()).take_while(|c|{
            if available<c.len_utf8(){return false}
            available-=c.len_utf8();true
        }).collect();
        self.caret=span.start+next.len();
        self.text.replace_range(span,&next);
        self.anchor=self.caret;
        self.reference=None;
    }
    pub fn move_cursor(&mut self,right:bool,edge:bool,select:bool) {
        self.reference=None;
        let span=self.span();
        self.caret=if edge {
            if right {self.text.len()}else{0}
        }else if !select && !span.is_empty(){
            if right {span.end}else{span.start}
        }else if right {
            self.caret+self.text[self.caret..].chars().next().map(char::len_utf8).unwrap_or(0)
        }else{self.text[..self.caret].char_indices().next_back().map(|(i,_)|i).unwrap_or(0)};
        if !select {self.anchor=self.caret;}
    }
    pub fn delete(&mut self,back:bool){
        if self.span().is_empty(){self.move_cursor(!back,false,true);}
        self.insert("");
    }
    pub fn can_reference(&self)->bool {
        self.text.trim_start().starts_with('=') &&
        (self.reference.is_some() || self.text[..self.caret].trim_end().ends_with(['=','+','-','*','/','(',':',',',';','>','<']))
    }
    pub fn point(&mut self, address:&str) {
        if let Some(span)=self.reference.take(){self.anchor=span.start;self.caret=span.end;}
        let start=self.span().start;
        self.insert(address);
        self.reference=Some(start..self.caret);
    }
    pub fn preview(&self)->String{
        let mut display=self.text.clone();
        display.insert(self.caret,'│');
        display
    }
    pub fn apply_to(&self,area:Range)->impl Iterator<Item=(At,Option<String>)>+'_ {
        area.cells().map(|p|(p,Some(translate(&self.text,self.at,p))))
    }
}

/// Keep a fill gesture on one axis. Tiles may extend left and up as well.
pub fn fill_target(source:Range, at:At)->Range {
    let (a,b)=source.first;
    let (c,d)=source.last;
    let (r,s)=at;
    let dy=r.abs_diff(r.clamp(a,c));
    let dx=s.abs_diff(s.clamp(b,d));
    if dy>=dx{Range::new((a.min(r),b),(c.max(r),d))}
    else{Range::new((a,b.min(s)),(c,d.max(s)))}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn unicode_caret_and_range_replacement(){
        let mut e=Entry::new((1,1),"=СУММ(".into());
        e.point("B1"); e.point("B1:B9"); e.insert(")");
        assert_eq!(e.text(),"=СУММ(B1:B9)");
        e.move_cursor(false,true,false);e.move_cursor(true,false,false);e.delete(false);
        assert_eq!(e.text(),"=УММ(B1:B9)");
        e.select_all(); e.insert("=A1");assert_eq!(e.text(),"=A1");
        assert_eq!(fill_target(Range::new((2,2),(4,4)),(1,8)),Range::new((2,2),(4,8)));
    }
}
