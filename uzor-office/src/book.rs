//! A single dependency graph for a set of virtual sheets. The projection is
//! private to the evaluator. Stored formulas always retain their original A1
//! spelling and the display order of each sheet stays under host control.
use super::*;

#[derive(Clone, Debug)]
pub struct Tab {
    pub name: String,
    pub rows: usize,
    pub cols: usize,
}
impl Tab {
    pub fn new(name: impl Into<String>, rows: usize, cols: usize) -> Self {
        Self { name: name.into(), rows, cols }
    }
}

/// Quote the sheet even when the name happens to look like a cell.
pub fn qualify(name: &str, address: &str) -> String {
    format!("'{}'!{address}", name.replace('\'', "''"))
}

struct Ref {
    at: At,
    fixed: (bool,bool),
    end: usize,
}

fn address(s: &str) -> Option<Ref> {
    let b = s.as_bytes();
    let x = b.first()==Some(&b'$');
    let mut i = x as usize;
    let mut col = 0usize;
    while i<b.len() && b[i].is_ascii_alphabetic() {
        col = col.saturating_mul(26).saturating_add((b[i].to_ascii_uppercase()-b'A'+1) as usize);
        i+=1;
    }
    if col==0 {return None}
    let y = b.get(i)==Some(&b'$');
    i+=y as usize;
    let start=i;
    while i<b.len() && b[i].is_ascii_digit() {i+=1;}
    if i==start || s[i..].starts_with(|c:char| c.is_alphanumeric() || c=='_') {return None}
    Some(Ref { at:(s[start..i].parse().unwrap_or(0),col),fixed:(y,x),end:i })
}
pub(super) fn direct(s:&str)->Option<At>{
    let s=s.trim().strip_prefix('=')?.trim();
    let a=address(s)?;
    (a.end==s.len()).then_some(a.at)
}

/// Return the consumed qualifier including !. Doubled apostrophes escape one.
fn qualifier(s:&str)->Option<(&str,String)> {
    if s.starts_with('\'') {
        let mut i=1;
        loop {
            i+=s[i..].find('\'')?+1;
            if s[i..].starts_with('!') {
                return Some((&s[..i+1],s[1..i-1].replace("''","'")));
            }
            if !s[i..].starts_with('\'') {return None}
            i+=1;
        }
    }
    let n=s.find(|c:char|!c.is_alphanumeric() && !matches!(c,'_'|'.'))?;
    (n>0 && s[n..].starts_with('!')).then(||(&s[..n+1],s[..n].to_string()))
}

// Parse references before the arithmetic parser folds case and whitespace.
// The right endpoint inherits its qualifier only within the same range.
fn rewrite(input:&str,mut emit:impl FnMut(&mut String, &str, Option<&str>, bool, Ref)->Result<(),Error>)->Result<String,Error>{
    let mut out=String::with_capacity(input.len());
    let mut s=input;
    let mut previous:Option<String>=None;
    let mut endpoint=false;
    while !s.is_empty(){
        let (prefix,explicit)=qualifier(s).map(|(p,n)|(p,Some(n))).unwrap_or(("",None));
        if let Some(token)=address(&s[prefix.len()..]) {
            s=&s[prefix.len()+token.end..];
            let name=explicit.or_else(||if endpoint{previous.clone()}else{None});
            emit(&mut out,prefix,name.as_deref(),endpoint,token)?;
            previous=name;
            endpoint=false;
        }else{
            if !prefix.is_empty() || s.starts_with(['\'','!']) {return Err(Error::Reference)}
            let ch=s.chars().next().unwrap();
            let n=if ch.is_alphabetic() || ch=='_' {
                s.find(|c:char|!c.is_alphanumeric() && c!='_').unwrap_or(s.len())
            }else{ch.len_utf8()};
            if !ch.is_whitespace() {
                endpoint=ch==':';
                if !endpoint { previous=None; }
            }
            out.push_str(&s[..n]);
            s=&s[n..];
        }
    }
    Ok(out)
}

pub(super) fn shift(input:&str,from:At,to:At)->String {
    rewrite(input,|out,prefix,_,_,token|{
        let step=|n:usize,a:usize,b:usize,fixed:bool,max:usize| {
            if n==0 || n>max{return None}
            let v=if fixed{n}else{n.checked_add(b)?.checked_sub(a)?};
            (v>0 && v<=max).then_some(v)
        };
        let row=step(token.at.0,from.0,to.0,token.fixed.0,MAX_ROWS);
        let col=step(token.at.1,from.1,to.1,token.fixed.1,MAX_COLS);
        if let (Some(row),Some(col))=(row,col){
            out.push_str(prefix);
            if token.fixed.1{out.push('$')}
            let name=a1((row,col));
            let (letters,digits)=name.split_at(name.find(|c:char|c.is_ascii_digit()).unwrap());
            out.push_str(letters);
            if token.fixed.0{out.push('$')}
            out.push_str(digits);
        }else{out.push_str("#REF!");}
        Ok(())
    }).unwrap_or_else(|_|input.to_owned())
}

type Provider<'a> = dyn Fn(usize, usize, usize) -> Option<Cell> + 'a;

#[derive(Default)]
struct Layout {
    tabs:Vec<Tab>,
    offsets:Vec<usize>,
    by_name:HashMap<String,usize>,
}
impl Layout {
    fn encode(&self,tab:usize,(r,c):At)->Result<At,Error>{
        let sheet=self.tabs.get(tab).ok_or(Error::Reference)?;
        if r==0 || r>sheet.rows || c==0 || c>sheet.cols {return Err(Error::Reference)}
        Ok((r,self.offsets[tab]+c))
    }
    fn decode(&self,(r,c):At)->Option<(usize,At)> {
        let i=self.offsets.partition_point(|&off|off<c).checked_sub(1)?;
        let p=(r,c-self.offsets[i]);
        self.encode(i,p).ok().map(|_|(i,p))
    }
    fn read(&self,at:At,read:&Provider)->Option<Cell> {
        let (i,(r,c))=self.decode(at)?;
        read(i,r,c)
    }
    fn bind(&self,tab:usize,input:&str)->Result<String,Error>{
        if !input.trim_start().starts_with('=') {return Ok(input.to_owned())}
        if input.len()>2048 {return Err(Error::Limit)}
        // The arithmetic parser folds whitespace. Do it before resolving
        // addresses so "A 1" can never fall through to a physical column.
        let mut quoted=false;
        let compact:String=input.chars().filter(|&ch|{
            if ch=='\'' {quoted=!quoted;}
            quoted || !ch.is_whitespace()
        }).collect();
        if quoted {return Err(Error::Reference)}
        let mut last=None;
        let result=rewrite(&compact,|out,_,qualifier,endpoint,token|{
            let i=match qualifier {
                None=>tab,
                Some(name)=>*self.by_name.get(&name.to_uppercase()).ok_or(Error::Reference)?,
            };
            if endpoint && last!=Some(i) {return Err(Error::Reference)}
            last=Some(i);
            out.push_str(&a1(self.encode(i,token.at)?));
            Ok(())
        })?;
        Ok(result)
    }
}

/// Sheet indices follow the order of `Tab` values passed to `new`. Row and
/// column indices start at one. Only overrides and dependency edges are stored.
#[derive(Default)]
pub struct Workbook {
    layout:Layout,
    graph:Sheet,
    overrides:Vec<BTreeMap<At,String>>,
}
impl Workbook {
    pub fn new(tabs:impl IntoIterator<Item=Tab>)->Result<Self,Error>{
        let mut book=Self::default();
        for tab in tabs {
            let i=book.layout.tabs.len();
            if tab.name.trim().is_empty() || book.layout.by_name.insert(tab.name.to_uppercase(),i).is_some(){
                return Err(Error::Reference)
            }
            if tab.cols==0 || tab.cols>MAX_COLS || tab.rows>MAX_ROWS {return Err(Error::Limit)}
            book.layout.offsets.push(book.graph.cols);
            book.graph.cols=book.graph.cols.checked_add(tab.cols).ok_or(Error::Limit)?;
            book.graph.ids.resize(book.graph.ids.len().max(tab.rows),0);
            book.layout.tabs.push(tab);
            book.overrides.push(BTreeMap::new());
        }
        Ok(book)
    }
    pub fn alias(&mut self,tab:usize,name:&str)->Result<(),Error>{
        let key=name.to_uppercase();
        if self.layout.tabs.get(tab).is_none() || self.layout.by_name.contains_key(&key)
            || name.trim().is_empty() || !self.graph.inputs.is_empty() {return Err(Error::Reference)}
        self.layout.by_name.insert(key,tab);
        Ok(())
    }
    pub fn extent(&self,tab:usize)->At {
        self.overrides.get(tab).into_iter().flat_map(|cells|cells.iter()).filter(|(_,s)|!s.is_empty())
            .fold((0,0),|(r,c),(&(y,x),_)|(r.max(y),c.max(x)))
    }
    pub fn evaluated(&self)->usize { self.graph.evaluated }

    /// Publish this sheet's sparse edits, including removals and undo, without
    /// reading any untouched source row. Transitive consumers on all tabs run.
    pub fn sync(&mut self,tab:usize,sheet:&Sheet,read:&Provider)->Result<(),Error>{
        let spec=self.layout.tabs.get(tab).ok_or(Error::Reference)?;
        if (sheet.ids.len(),sheet.cols)!=(spec.rows,spec.cols) {return Err(Error::Reference)}
        let previous=&mut self.overrides[tab];
        let mut changes=Vec::new();
        for &at in previous.keys().filter(|p|!sheet.inputs.contains_key(p)){
            let pos=self.layout.encode(tab,at)?;
            self.graph.inputs.remove(&pos);
            changes.push(pos);
        }
        for (&at,input) in &sheet.inputs{
            if previous.get(&at)==Some(input) {continue}
            let pos=self.layout.encode(tab,at)?;
            let bound=match self.layout.bind(tab,input){
                Ok(s)=>s,
                Err(Error::Limit)=>input.clone(),
                Err(_)=>"=#REF!".to_owned(),
            };
            self.graph.inputs.insert(pos,bound);
            changes.push(pos);
        }
        if !changes.is_empty(){
            previous.clone_from(&sheet.inputs);
            let layout=&self.layout;
            self.graph.invalidate(changes,&|r,c|layout.read((r,c),read));
        }else{self.graph.evaluated=0}
        Ok(())
    }
    pub fn invalidate(&mut self,tab:usize,cells:impl IntoIterator<Item=At>,read:&Provider)->Result<(),Error>{
        let changes=cells.into_iter().map(|at|self.layout.encode(tab,at)).collect::<Result<Vec<_>,_>>()?;
        let layout=&self.layout;
        self.graph.invalidate(changes,&|r,c|layout.read((r,c),read));
        Ok(())
    }
    pub fn value(&self,tab:usize,at:At,read:&Provider)->Value{
        let pos=self.layout.encode(tab,at)?;
        self.graph.value(pos,&|r,c|self.layout.read((r,c),read))
    }
    pub fn evaluate(&self,tab:usize,expr:&str,read:&Provider)->formula::Result<formula::Number>{
        let input=self.layout.bind(tab,&format!("={}",expr.trim().trim_start_matches('=')))?;
        let mut error=None;
        let v=formula::evaluate_bound(&input,self.graph.cols,|r,c|{
            match self.graph.value((r,c),&|y,x|self.layout.read((y,x),read)){
                Ok(cell)=>Some(cell),
                Err(e)=>{error=Some(e);None}
            }
        });
        error.map_or(v,Err)
    }
    /// Resolve one direct A1 reference for drill-through, including text
    /// and blank cells. Formulas with multiple operands have no single target.
    pub fn reference(&self,tab:usize,at:At)->Option<(usize,At)> {
        let input=self.graph.input(self.layout.encode(tab,at).ok()?)?;
        self.layout.decode(direct(input)?)
    }

    /// Return the original text at the end of a chain of direct references.
    pub fn text(&self,tab:usize,at:At,source:impl FnOnce(usize,At)->String)->Option<String>{
        let mut p=self.layout.encode(tab,at).ok()?;
        for _ in 0..=self.graph.inputs.len(){
            let Some(input)=self.graph.input(p) else{
                let (i,local)=self.layout.decode(p)?;
                return Some(source(i,local));
            };
            if !input.trim_start().starts_with('='){
                return Some(input.strip_prefix('\'').unwrap_or(input).to_owned());
            }
            p=direct(input)?;
        }
        None
    }
    /// Project cached results back onto the editable view for conditional
    /// formatting, display, range operations and chart bindings.
    pub fn project(&self,tab:usize,sheet:&mut Sheet)->Result<(),Error>{
        if self.overrides.get(tab)!=Some(&sheet.inputs){return Err(Error::Reference)}
        for &at in sheet.inputs.keys(){
            let pos=self.layout.encode(tab,at)?;
            let result=self.graph.result(pos).ok_or(Error::Reference)?;
            sheet.values.insert(at,result.clone());
        }
        sheet.evaluated=self.graph.evaluated;
        Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn empty(_:usize,_:usize)->Option<Cell>{Some(Cell::Empty)}
    fn raw(_:usize,_:usize,_:usize)->Option<Cell>{Some(Cell::Empty)}
    fn number(n:&str)->Value{ Ok(Cell::decimal(n,"","")) }
    #[test]
    fn typed_reference_recalculation_and_repair(){
        let mut book=Workbook::new(["Расчёты","Cash1","O'Brien 2"].map(|s|Tab::new(s,10,5))).unwrap();
        let mut calc=Sheet::blank(10,5);
        let mut cash=Sheet::blank(10,5);
        let mut more=Sheet::blank(10,5);
        calc.paste((1,1),"=СУММ(cash1!$A$1:A2;'O''Brien 2'!A1)\t=A1*2\t=Cash1!C1\t=1\t=IF(1;5;cash1!D1)",&empty).unwrap();
        cash.paste((1,1),"4\t=Расчёты!B1\tПример\t=Расчёты!E1\n5",&empty).unwrap();
        more.paste((1,1),"3",&empty).unwrap();
        for (i,s) in [&calc,&cash,&more].into_iter().enumerate(){book.sync(i,s,&raw).unwrap();}
        assert_eq!(book.value(1,(1,2),&raw),number("24"));
        assert_eq!(book.value(1,(1,4),&raw),number("5"));
        assert_eq!(book.value(0,(1,3),&raw),Ok(Cell::Text));
        assert_eq!(book.reference(0,(1,3)),Some((1,(1,3))));
        assert_eq!(book.evaluate(1,"= A 1 + 1",&raw).unwrap().value,Decimal::from(5));
        assert_eq!(book.text(0,(1,3),|_,_|panic!()).unwrap(),"Пример");
        more.paste((1,1),"10",&empty).unwrap();
        book.sync(2,&more,&raw).unwrap();
        assert_eq!(book.evaluated(),4);
        book.project(0,&mut calc).unwrap();
        assert_eq!(calc.value((1,2),&empty),number("38"));
        more.paste((1,1),"=cash1!B1",&empty).unwrap();
        book.sync(2,&more,&raw).unwrap();
        assert_eq!(book.value(0,(1,1),&raw),Err(Error::Cycle));
        more.undo(&empty);
        book.sync(2,&more,&raw).unwrap();
        assert_eq!(book.value(1,(1,2),&raw),number("38"));
    }

    #[test]
    fn ranges_escaping_and_provider_changes(){
        assert_eq!(translate("=X1!A2+'111 A2''s'!B$3+$C1",(1,1),(3,2)),
            "=X1!B4+'111 A2''s'!C$3+$C3");
        let mut book=Workbook::new([Tab::new("Rows",8,5),Tab::new("C",8,5)]).unwrap();
        let mut calc=Sheet::blank(8,5);
        calc.paste((1,1),"=SUM(Rows!D2:D3)\t=Bad!D1\t=Rows!F1\t=SUM(Rows!A1:C!A1)\t=Rows!A1",&empty).unwrap();
        let v=std::cell::Cell::new(1);
        let r=|sheet:usize,_:usize,_:usize|{assert_eq!(sheet,0);Some(Cell::decimal(&v.get().to_string(),"BTC","spot"))};
        book.sync(1,&calc,&r).unwrap();
        assert_eq!(book.value(1,(1,1),&r),Ok(Cell::decimal("2","BTC","spot")));
        for c in 2..=4 {assert_eq!(book.value(1,(1,c),&r),Err(Error::Reference));}
        v.set(3);
        book.invalidate(0,[(2,4),(3,4)],&r).unwrap();
        assert_eq!(book.evaluated(),1);
        assert_eq!(book.value(1,(1,1),&r),Ok(Cell::decimal("6","BTC","spot")));
    }
    #[test]
    fn running_sum_crosses_sheets_without_a_triangular_graph(){
        let mut book=Workbook::new([Tab::new("Raw",10000,4),Tab::new("Plan",10000,2)]).unwrap();
        let mut calc=Sheet::blank(10000,2);
        calc.paste((1,1),"=СУММ(Raw!$A$1:A1)",&empty).unwrap();
        calc.fill(Range::new((1,1),(1,1)),Range::new((1,1),(10000,1)),&|_|String::new(),&empty).unwrap();
        let calls=std::cell::Cell::new(0);
        let source=|_:usize,_:usize,_:usize|{calls.set(calls.get()+1);Some(Cell::decimal("1","",""))};
        book.sync(1,&calc,&source).unwrap();
        assert_eq!(book.value(1,(10000,1),&source),number("10000"));
        assert!(calls.get()<30000);
    }
}
