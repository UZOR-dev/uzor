//! An editable, sparse sheet over an immutable data provider. All public coordinates
//! are one-based. The host chooses row identities and owns storage and formatting.
use crate::formula::{self, Cell, Error};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

const MAX_EDIT: usize = 250_000;
const MAX_INPUT: usize = 8_192;
const MAX_ROWS: usize = 1_048_576;
const MAX_COLS: usize = 16_384;
pub type At = (usize, usize);

#[derive(Clone,Copy,Debug,PartialEq,Eq,Default,Serialize,Deserialize)]
pub enum Display { #[default] General, Fixed, Percent }
#[derive(Clone,Copy,Debug,PartialEq,Eq,Default,Serialize,Deserialize)]
pub struct Style { pub bold:bool, pub display:Display }
impl Display {
    /// Group decimal digits without conversion to binary floating point.
    pub fn format(self,value:Decimal,separator:char,decimal:char)->String {
        let scaled=if self==Self::Percent {
            let Some(v)=value.checked_mul(Decimal::from(100)) else{return "#LIMIT!".into()};
            v
        }else{value};
        let raw=if self==Self::General {scaled.abs().normalize().to_string()}
            else{format!("{:.2}",scaled.abs().round_dp(2))};
        let (whole,part)=raw.split_once('.').unwrap_or((&raw,""));
        let mut s=String::new();
        if scaled<Decimal::ZERO {s.push('−');}
        for (i,c) in whole.chars().enumerate() {
            if i>0 && (whole.len()-i)%3==0 {s.push(separator);}
            s.push(c);
        }
        if !part.is_empty(){ s.push(decimal); s.push_str(part); }
        if self==Self::Percent {s.push_str(" %");}
        s
    }
}
type Read<'a> = dyn Fn(usize, usize) -> Option<Cell> + 'a;
type Value = Result<Cell, Error>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub first: At,
    pub last: At,
}
impl Range {
    pub fn new(a: At, b: At) -> Self {
        Self { first: (a.0.min(b.0), a.1.min(b.1)), last: (a.0.max(b.0), a.1.max(b.1)) }
    }
    pub fn contains(&self, (r,c): At) -> bool {
        (self.first.0..=self.last.0).contains(&r) && (self.first.1..=self.last.1).contains(&c)
    }
    fn len(&self) -> usize {
        (self.last.0 - self.first.0 + 1).saturating_mul(self.last.1 - self.first.1 + 1)
    }
    pub fn cells(self) -> impl Iterator<Item=At> {
        (self.first.0..=self.last.0).flat_map(move |r| (self.first.1..=self.last.1).map(move |c|(r,c)))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone { Positive, Negative, Accent, Warning }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Test { Less, Greater, Equal, AtLeast, AtMost, Error, Empty }
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub range: Range,
    pub test: Test,
    pub threshold: String,
    pub tone: Tone,
}
impl Rule {
    fn matches(&self, value: &Value) -> bool {
        match (self.test, value) {
            (Test::Error, Err(_)) | (Test::Empty, Ok(Cell::Empty)) => true,
            (test, Ok(Cell::Numeric(n))) => {
                let Ok(t)=Decimal::from_str_exact(&self.threshold) else {return false};
                match test {
                    Test::Less => n.value<t, Test::Greater => n.value>t, Test::Equal => n.value==t,
                    Test::AtLeast => n.value>=t, Test::AtMost => n.value<=t, _=>false
                }
            }
            _ => false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Entry { at: usize, input: String }
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    rows: BTreeMap<usize, BTreeMap<usize,Entry>>,
    pub rules: Vec<Rule>,
    styles: BTreeMap<usize,BTreeMap<usize,Style>>,
}
#[derive(Clone, Debug)]
struct Change { pos: At, before: Option<String>, after: Option<String> }
#[derive(Clone, Debug)]
enum Edit {
    Cells(Vec<Change>),
    Format(Vec<Rule>,Vec<Rule>),
    Style(Vec<(At,Style,Style)>),
}
#[derive(Default)]
pub struct Sheet {
    doc: Document,
    ids: Vec<usize>,
    cols: usize,
    inputs: BTreeMap<At,String>,
    values: HashMap<At,Value>,
    forward: HashMap<At,HashSet<At>>,
    reverse: HashMap<At,HashSet<At>>,
    undo: VecDeque<Edit>,
    redo: Vec<Edit>,
    pub evaluated: usize,
}
impl Sheet {
    /// Pass distinct, stable IDs for the rows in their current display order.
    /// Relative formulas move with their record. Absolute axes stay fixed.
    pub fn open(doc: Document, ids: Vec<usize>, cols: usize, read: &Read) -> Self {
        let cols = cols.min(MAX_COLS);
        let mut sheet = Self { doc, ids, cols, ..Self::default() };
        for (i,id) in sheet.ids.iter().enumerate() {
            if let Some(row)=sheet.doc.rows.get(id) {
                for (&c,entry) in row {
                    if c>0 && c<=cols {
                        sheet.inputs.insert((i+1,c),translate(&entry.input,(entry.at,c),(i+1,c)));
                    }
                }
            }
        }
        let dirty=sheet.inputs.keys().copied().collect();
        sheet.calculate(dirty,read);
        sheet
    }
    pub fn blank(rows:usize,cols:usize)->Self {
        Self::open(Document::default(),(1..=rows.min(MAX_ROWS)).collect(),cols.min(MAX_COLS), &|_,_|Some(Cell::Empty))
    }
    pub fn document(&self)->&Document { &self.doc }
    pub fn input(&self, at:At)->Option<&str> { self.inputs.get(&at).map(String::as_str) }
    /// Direct inputs actually read by the current calculation. Unordered,
    /// without expanding a range again or visiting skipped branches.
    pub fn precedents(&self, at:At) -> impl Iterator<Item=At> + '_ {
        self.forward.get(&at).into_iter().flatten().copied()
    }
    /// Inverse projection, suitable for highlighting the impact of an edit.
    pub fn dependents(&self, at:At) -> impl Iterator<Item=At> + '_ {
        self.reverse.get(&at).into_iter().flatten().copied()
    }
    pub fn result(&self, at:At)->Option<&Value> { self.values.get(&at) }
    pub fn value(&self, at:At, read:&Read)->Value {
        if !self.valid(at) { return Err(Error::Reference); }
        self.values.get(&at).cloned().unwrap_or_else(||read(at.0,at.1).ok_or(Error::Reference))
    }
    pub fn tone(&self, at:At, read:&Read)->Option<Tone> {
        let mut v=None;
        self.doc.rules.iter().rev().find(|r| r.range.contains(at) &&
            r.matches(v.get_or_insert_with(||self.value(at,read)))).map(|r|r.tone)
    }
    fn valid(&self,at:At)->bool {
        (1..=self.ids.len().min(MAX_ROWS)).contains(&at.0) && (1..=self.cols).contains(&at.1)
    }
    pub fn extent(&self)->At{
        self.inputs.iter().filter(|(_,s)|!s.is_empty()).fold((0,0),|(r,c),(&(y,x),_)|(r.max(y),c.max(x)))
    }
    pub fn style(&self,p:At)->Style {
        p.0.checked_sub(1).and_then(|i|self.ids.get(i)).and_then(|id|self.doc.styles.get(id))
            .and_then(|r|r.get(&p.1)).copied().unwrap_or_default()
    }
    pub fn restyle(&mut self,area:Range,mut f:impl FnMut(Style)->Style)->Result<(),Error>{
        self.validate(area)?;
        let changes:Vec<_>=area.cells().filter_map(|p|{let old=self.style(p);let new=f(old);
            (old!=new).then_some((p,old,new))}).collect();
        if !changes.is_empty(){self.apply(Edit::Style(changes),&|_,_|None)}
        Ok(())
    }
    fn validate(&self, range:Range)->Result<(),Error>{
        if !self.valid(range.first) || !self.valid(range.last) ||
          range.first.0>range.last.0 || range.first.1>range.last.1 { return Err(Error::Reference); }
        if range.len()>MAX_EDIT { return Err(Error::Limit); }
        Ok(())
    }
    /// A missing override reveals the source. An explicitly empty string hides it.
    pub fn write(&mut self, data:impl IntoIterator<Item=(At,Option<String>)>, read:&Read)->Result<(),Error> {
        let mut entries=BTreeMap::new();
        for (i,(at,input)) in data.into_iter().enumerate() {
            if !self.valid(at) {return Err(Error::Reference)}
            if i>=MAX_EDIT || input.as_ref().is_some_and(|s|s.len()>MAX_INPUT) {return Err(Error::Limit)}
            entries.insert(at,input);
        }
        let changes:Vec<_>=entries.into_iter().filter_map(|(pos,after)| {
            let before=self.inputs.get(&pos).cloned();
            (before!=after).then_some(Change{pos,before,after})
        }).collect();
        if !changes.is_empty(){ self.apply(Edit::Cells(changes),read); }
        Ok(())
    }
    pub fn paste(&mut self,at:At,text:&str,read:&Read)->Result<Range,Error> {
        let mut last=at;
        let mut cells=Vec::new();
        for (y,line) in text.strip_suffix('\n').unwrap_or(text).split('\n').enumerate(){
            for (x,input) in line.trim_end_matches('\r').split('\t').enumerate(){
                let p=(at.0.saturating_add(y),at.1.saturating_add(x));
                if !self.valid(p) {return Err(Error::Reference)}
                if cells.len()>=MAX_EDIT || input.len()>MAX_INPUT {return Err(Error::Limit)}
                last=(p.0,last.1.max(p.1));
                cells.push((p,Some(input.to_owned())));
            }
        }
        self.write(cells,read)?;
        Ok(Range::new(at,last))
    }
    pub fn clear(&mut self,area:Range,revert:bool,read:&Read)->Result<(),Error> {
        self.validate(area)?;
        self.write(area.cells().map(|pos|(pos,(!revert).then(String::new))),read)
    }
    /// Tile a rectangular source in either direction, reading all inputs before committing.
    pub fn fill(&mut self,from:Range,to:Range,raw:&dyn Fn(At)->String,read:&Read)->Result<(),Error>{
        self.validate(from)?;
        self.validate(to)?;
        let axis=|v:usize,a:usize,b:usize|a+(v as isize-a as isize).rem_euclid((b-a+1) as isize) as usize;
        let mut entries=Vec::new();
        for dest in to.cells().filter(|p|!from.contains(*p)){
            let pos=(axis(dest.0,from.first.0,from.last.0),axis(dest.1,from.first.1,from.last.1));
            let input=match self.input(pos){
                Some(s)=>translate(s,pos,dest),
                None=>{ let mut s=raw(pos); if s.trim_start().starts_with('='){s.insert(0,'\'');} s }
            };
            entries.push((dest,Some(input)));
        }
        self.write(entries,read)
    }
    pub fn format(&mut self,mut rule:Rule)->Result<(),Error>{
        if !self.valid(rule.range.first) || !self.valid(rule.range.last) {return Err(Error::Reference)}
        if self.doc.rules.len()>=256{return Err(Error::Limit)}
        if !matches!(rule.test,Test::Error|Test::Empty) {
            rule.threshold=Decimal::from_str_exact(&rule.threshold.trim().replace(',',".")).map_err(|_|Error::Syntax)?.normalize().to_string();
        }
        let before=self.doc.rules.clone();
        let mut after=before.clone();
        after.push(rule);
        self.apply(Edit::Format(before,after),&|_,_|None);
        Ok(())
    }
    pub fn clear_format(&mut self,area:Range)->Result<(),Error>{
        self.validate(area)?;
        let before=self.doc.rules.clone();
        let mut after=Vec::new();
        for rule in &before {
            let Range{first:(a,b),last:(c,d)}=rule.range;
            let Range{first:(x,y),last:(z,w)}=area;
            if a>z || c<x || b>w || d<y {after.push(rule.clone());continue}
            let mut add=|range|after.push(Rule{range,..rule.clone()});
            if a<x { add(Range::new((a,b),(x-1,d))) }
            if c>z { add(Range::new((z+1,b),(c,d))) }
            if b<y { add(Range::new((a.max(x),b),(c.min(z),y-1))) }
            if d>w { add(Range::new((a.max(x),w+1),(c.min(z),d))) }
        }
        if after.len()>256 { return Err(Error::Limit) }
        if after!=before {self.apply(Edit::Format(before,after),&|_,_|None);}
        Ok(())
    }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    pub fn undo(&mut self,read:&Read)->bool {
        let Some(edit)=self.undo.pop_back() else {return false};
        self.run(&edit,false,read);
        self.redo.push(edit);
        true
    }
    pub fn redo(&mut self,read:&Read)->bool {
        let Some(edit)=self.redo.pop() else {return false};
        self.run(&edit,true,read);
        self.undo.push_back(edit);
        true
    }
    fn apply(&mut self,edit:Edit,read:&Read){
        self.run(&edit,true,read);
        self.redo.clear();
        if self.undo.len()>=64 {self.undo.pop_front();}
        self.undo.push_back(edit);
    }
    fn run(&mut self,edit:&Edit,forward:bool,read:&Read) {
        match edit {
            Edit::Format(old,new)=>self.doc.rules=if forward {new}else{old}.clone(),
            Edit::Style(changes)=>{
                for &(pos,old,new) in changes {
                    let id=self.ids[pos.0-1];
                    let style=if forward {new}else{old};
                    if style==Style::default() {
                        if let Some(row)=self.doc.styles.get_mut(&id){ row.remove(&pos.1);if row.is_empty(){self.doc.styles.remove(&id);} }
                    }else{ self.doc.styles.entry(id).or_default().insert(pos.1,style); }
                }
            }
            Edit::Cells(changes)=>{
                for change in changes {
                    let pos=change.pos;
                    let id=self.ids[pos.0-1];
                    if let Some(input)=if forward {&change.after}else{&change.before} {
                        self.inputs.insert(pos,input.clone());
                        self.doc.rows.entry(id).or_default().insert(pos.1,Entry{at:pos.0,input:input.clone()});
                    } else {
                        self.inputs.remove(&pos);
                        if let Some(row)=self.doc.rows.get_mut(&id) {
                            row.remove(&pos.1);
                            if row.is_empty(){self.doc.rows.remove(&id);}
                        }
                    }
                }
                self.invalidate(changes.iter().map(|c|c.pos),read);
            }
        }
    }
    /// Publish changed source coordinates. Recalculate only their transitive dependents.
    pub fn invalidate(&mut self,changes:impl IntoIterator<Item=At>,read:&Read) {
        let mut dirty=BTreeSet::new();
        let mut next=changes.into_iter().collect::<Vec<_>>();
        while let Some(p)=next.pop(){
            if dirty.insert(p){
                if let Some(deps)=self.reverse.get(&p){next.extend(deps)}
            }
        }
        self.calculate(dirty,read);
    }
    // A filled running total would otherwise store a triangular graph. Reuse
    // the immediately preceding cell only while its *current expression*
    // proves that it sums the identical prefix. The dependency on that cell
    // forces re-planning if somebody replaces it, so no sum is double counted.
    fn sum_plan(&self, (row,col): At, input: &str) -> Option<String> {
        if row <= 1 { return None; }
        let (start, end, source) = formula::simple_sum(input)?;
        if col == source { return None; }
        let above = (row - 1, col);
        let (prev_start, prev_end, prev_source) = formula::simple_sum(self.input(above)?)?;
        if start != prev_start || source != prev_source { return None; }
        if prev_end == end { return Some(format!("={}", a1(above))); }
        if prev_end + 1 != end { return None; }
        Some(format!("=SUM({};{})", a1(above), a1((end,source))))
    }

    // Never recurse across formulas. Wait for unresolved cells and wake only
    // blocked formulas. The remaining closed set contains cycles or their consumers.
    fn calculate(&mut self,mut dirty:BTreeSet<At>,read:&Read) {
        self.evaluated=0;
        for pos in &dirty {
            self.values.remove(pos);
            if let Some(old)=self.forward.remove(pos) {
                for d in old {
                    if let Some(back)=self.reverse.get_mut(&d) {
                        back.remove(pos);
                        if back.is_empty(){self.reverse.remove(&d);}
                    }
                }
            }
        }
        dirty.retain(|p|self.inputs.contains_key(p));
        let changed=dirty.clone();
        let mut ready:VecDeque<_>=dirty.iter().copied().collect();
        let mut waiting:HashMap<At,usize>=HashMap::new();
        let mut wake:HashMap<At,Vec<At>>=HashMap::new();
        while let Some(pos)=ready.pop_front(){
            let input=&self.inputs[&pos];
            let mut used=HashSet::new();
            let mut upstream=None;
            let value=if input.trim_start().starts_with('=') {
                let plan = self.sum_plan(pos, input);
                let expr = plan.as_deref().unwrap_or(input);
                // A pending condition cannot be interpreted as false. Doing
                // that could introduce a self-reference in the inactive arm.
                let conditional = expr.contains('(') && {
                    let upper = expr.to_uppercase();
                    upper.contains("IF") || upper.contains("ЕСЛИ")
                };
                let mut get=|r,c|{
                    let p=(r,c);
                    if !self.valid(p){return None}
                    used.insert(p);
                    if dirty.contains(&p){return (!conditional).then_some(Cell::Empty)}
                    match self.value(p,read) {
                        Ok(cell)=>Some(cell),
                        Err(e)=>{upstream.get_or_insert(e);None}
                    }
                };
                // A direct reference transports text and blanks as well as numbers.
                let v=if let Some(p) = book::direct(expr) {
                    get(p.0,p.1).ok_or(Error::Reference)
                } else {
                    formula::evaluate_bound(expr,self.cols,get).map(Cell::Numeric)
                };
                match upstream {Some(e)=>Err(e),None=>v}
            } else if input.starts_with('\'') { Ok(Cell::Text) }
            else {Ok(Cell::decimal(&input.trim().replace(',',".").replace('−',"-"),"",""))};
            let mut blocked=0;
            for &d in &used {
                if dirty.contains(&d) {wake.entry(d).or_default().push(pos);blocked+=1;}
            }
            if blocked>0 {
                waiting.insert(pos,blocked);
                self.forward.insert(pos,used);
                continue;
            }
            self.evaluated+=1;
            dirty.remove(&pos);
            self.values.insert(pos,value);
            if !used.is_empty(){self.forward.insert(pos,used);}
            if let Some(children)=wake.remove(&pos){
                for child in children {
                    let n=waiting.get_mut(&child).unwrap();
                    *n-=1;
                    if *n==0 { ready.push_back(child); }
                }
            }
        }
        for pos in dirty {
            self.values.insert(pos,Err(Error::Cycle));
        }
        // Include failed formulas so that repairing any input breaks the cycle.
        for pos in changed {
            if let Some(used)=self.forward.get(&pos){
                for &d in used { self.reverse.entry(d).or_default().insert(pos); }
            }
        }
    }
}

fn a1((row, mut col): At) -> String {
    let mut label = Vec::new();
    while col > 0 {
        col -= 1;
        label.push((b'A' + (col % 26) as u8) as char);
        col /= 26;
    }
    let mut name: String = label.into_iter().rev().collect();
    name.push_str(&row.to_string());
    name
}

/// Shift A1 tokens only, preserving function names and absolute row/column axes.
pub fn translate(input:&str,from:At,to:At)->String {
    if !input.trim_start().starts_with('=') || from==to {return input.to_owned()}
    book::shift(input, from, to)
}

#[path="book.rs"]
mod book;
pub use book::{Workbook, Tab, qualify};

#[cfg(test)]
mod tests {
    use super::*;
    fn blank(_:usize,_:usize)->Option<Cell>{Some(Cell::Empty)}
    fn val(s:&Sheet,p:At)->String{
        let Cell::Numeric(n)=s.value(p,&blank).unwrap() else {panic!()};
        n.value.normalize().to_string()
    }
    #[test]
    fn navigation_tracks_replacement_and_undo() {
        let mut s=Sheet::blank(3,3);
        s.paste((1,1),"2\t3\t=A1+B1",&blank).unwrap();
        assert_eq!(s.precedents((1,3)).collect::<BTreeSet<_>>(),BTreeSet::from([(1,1),(1,2)]));
        s.paste((1,3),"=A1",&blank).unwrap();
        assert_eq!(s.dependents((1,2)).next(),None);
        assert!(s.undo(&blank));
        assert_eq!(s.dependents((1,2)).next(),Some((1,3)));
        assert!(s.redo(&blank));
        assert_eq!(s.precedents((1,3)).next(),Some((1,1)));
        assert_eq!(s.dependents((1,2)).next(),None);
    }
    #[test]
    fn guarded_formulas_and_presentation_are_independent() {
        let mut s=Sheet::blank(3,3);
        s.paste((1,1),"0\t=ЕСЛИ(A1<>0;1/A1;0)\t=IF(1;4;C1)",&blank).unwrap();
        assert_eq!(val(&s,(1,2)),"0");assert_eq!(val(&s,(1,3)),"4");
        s.paste((1,1),"4",&blank).unwrap();
        assert_eq!(val(&s,(1,2)),"0.25");
        s.restyle(Range::new((1,1),(1,3)),|_|Style{bold:true,display:Display::Percent}).unwrap();
        assert_eq!(s.style((1,2)).display.format(Decimal::new(25,2),' ',','),"25,00 %");
        assert_eq!(s.extent(),(1,3));
        assert!(s.undo(&blank));assert!(!s.style((1,2)).bold);
        assert_eq!(val(&s,(1,2)),"0.25");
    }
    #[test]
    fn decimal_fill_chain_and_repair() {
        let mut s=Sheet::blank(10,8);
        s.paste((1,1),"1,2\t=A1*2\t=СУММ(B1:B3)\t=10\n2\n3",&blank).unwrap();
        s.fill(Range::new((1,2),(1,2)),Range::new((1,2),(3,2)),&|_|String::new(),&blank).unwrap();
        assert_eq!(val(&s,(1,3)),"12.4");
        s.paste((2,1),"40",&blank).unwrap();
        assert_eq!(s.evaluated,3);
        assert_eq!(val(&s,(1,3)),"88.4");
        s.paste((1,1),"=C1",&blank).unwrap();
        assert_eq!(s.value((1,3),&blank),Err(Error::Cycle));
        s.paste((1,1),"=3/0",&blank).unwrap();
        assert_eq!(s.value((1,3),&blank),Err(Error::Divide));
        s.paste((1,1),"0",&blank).unwrap();
        assert_eq!(val(&s,(1,3)),"86");
        assert!(s.undo(&blank));assert!(s.redo(&blank));
        assert_eq!(val(&s,(1,3)),"86");
    }
    #[test]
    fn copy_axes_and_bounds() {
        assert_eq!(translate("=СУММ($A1:Z$2)+$A$2+a1",(1,1),(3,2)),"=СУММ($A3:AA$2)+$A$2+B3");
        assert_eq!(translate("=A1",(1,2),(1,1)),"=#REF!");
        let mut s=Sheet::blank(2,2);
        s.paste((1,1),"4\t2",&blank).unwrap();
        assert_eq!(s.paste((1,1),"1\t2\t3",&blank),Err(Error::Reference));
        assert_eq!(val(&s,(1,1)),"4");
    }
    #[test]
    fn row_identity_rules_and_source_notifications() {
        let read=|r:usize,_| Some(Cell::decimal(&r.to_string(),"kg","goods"));
        let mut s=Sheet::open(Document::default(),vec![17,18,19],4,&read);
        s.paste((1,2),"=A1*2",&read).unwrap();
        let area=Range::new((1,2),(3,2));
        s.format(Rule{range:area,test:Test::Greater,threshold:"3".into(),tone:Tone::Accent}).unwrap();
        assert_eq!(s.tone((1,2),&read),None);
        let mut t=Sheet::open(s.document().clone(),vec![18,17,19],4,&read);
        assert_eq!(t.input((2,2)),Some("=A2*2"));
        assert_eq!(t.tone((2,2),&read),Some(Tone::Accent));
        t.invalidate([(2,1)],&|_,_|Some(Cell::decimal("0","kg","goods")));
        assert_eq!(t.tone((2,2),&read),None);
        t.invalidate([(2,1)],&read);
        t.clear_format(Range::new((2,2),(2,2))).unwrap();
        assert_eq!(t.tone((2,2),&read),None);
        assert!(t.undo(&read));
        assert_eq!(t.tone((2,2),&read),Some(Tone::Accent));
    }
    #[test]
    fn large_running_total_has_linear_dependencies_and_recovers_after_overwrite() {
        let n = 40_000;
        let mut sheet = Sheet::blank(n, 2);
        let read = |_:usize, _:usize| Some(Cell::decimal("1", "kg", "source"));
        let first = Range::new((1,2), (1,2));
        sheet.paste((1,2), "=СУММ($A$1:A1)", &read).unwrap();
        sheet.fill(first, Range::new((1,2),(n,2)), &|_| String::new(), &read).unwrap();
        assert_eq!(val(&sheet, (n,2)), "40000");
        assert_eq!(sheet.forward.values().map(HashSet::len).sum::<usize>(), 2*n - 1);
        sheet.paste((20_000,1),"42",&read).unwrap();
        assert_eq!(sheet.evaluated,20_002);
        assert_eq!(val(&sheet,(n,2)),"40041");
        sheet.paste((20_000,2),"999",&read).unwrap();
        assert_eq!(val(&sheet,(20_001,2)),"20042");
        assert_eq!(val(&sheet,(n,2)),"40041");
        assert!(sheet.undo(&read));
        assert_eq!(val(&sheet,(20_000,2)),"20041");
        assert_eq!(val(&sheet,(n,2)),"40041");
    }
    #[test]
    fn pending_conditions_do_not_poison_the_dependency_graph() {
        let mut sheet=Sheet::blank(3,3);
        sheet.paste((1,1),"=IF(B1;42;A1)\t1",&blank).unwrap();
        assert_eq!(val(&sheet,(1,1)),"42");
        sheet.paste((1,2),"0",&blank).unwrap();
        assert_eq!(sheet.value((1,1),&blank),Err(Error::Cycle));
        sheet.paste((1,2),"1",&blank).unwrap();
        assert_eq!(val(&sheet,(1,1)),"42");
    }
    #[test]
    fn long_reversed_chain_does_not_use_the_call_stack() {
        let mut s=Sheet::blank(5000,1);
        s.write((1..=5000).map(|r|((r,1),Some(if r==5000 {"1".into()}else{format!("=A{}+1",r+1)}))),&blank).unwrap();
        assert_eq!(val(&s,(1,1)),"5000");
    }
}
