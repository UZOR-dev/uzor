//! Bounded A1 evaluation. Expressions cannot execute code or access outside data.
//! The caller maps visible, one-based row and column coordinates to cells.
use crate::finance::Function;
use crate::workbook::Range;
use rust_decimal::Decimal as D;
use std::str::FromStr;

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Number {
    pub value:D,
    pub unit:String,
    pub domain:String,
}
impl Number{
    pub fn scalar(value:D)->Self{Self{value,unit:String::new(),domain:String::new()}}
    pub(crate) fn plain(&self)->bool{self.unit.is_empty() && self.domain.is_empty()}
    fn combine(mut self,b:Self,op:u8)->Result<Self>{
        let same=self.unit==b.unit && self.domain==b.domain;
        if !same && !self.plain() && !b.plain() {return Err(Error::Unit)}
        let a=self.value;
        self.value=match op{
            b'+'=>a.checked_add(b.value),b'-'=>a.checked_sub(b.value),
            b'*'=>{if !self.plain() && !b.plain(){return Err(Error::Unit)}a.checked_mul(b.value)},
            b'/'=>{
                if b.value.is_zero(){return Err(Error::Divide)}
                if !b.plain() && !same{return Err(Error::Unit)}
                if same{return a.checked_div(b.value).map(Number::scalar).ok_or(Error::Limit)}
                a.checked_div(b.value)
            }
            _=>return Err(Error::Syntax)
        }.ok_or(Error::Limit)?;
        if self.plain(){self.unit=b.unit;self.domain=b.domain}
        Ok(self)
    }
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Cell { Empty, Text, Numeric(Number) }
impl Cell{
    pub fn decimal(raw:&str,unit:&str,domain:&str)->Self{
        if raw.is_empty() {return Self::Empty}
        let Ok(value)=D::from_str_exact(raw).or_else(|_|D::from_scientific(raw)) else{return Self::Text};
        Self::Numeric(Number{value,unit:unit.into(),domain:domain.into()})
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error {Syntax, Reference, Unit, Divide, Empty, Limit, Function, Cycle}
impl Error{
    pub fn code(self)->&'static str{match self{
        Self::Syntax=>"SYNTAX",Self::Reference=>"REF",Self::Unit=>"UNIT",Self::Divide=>"DIV0",
        Self::Empty=>"EMPTY",Self::Limit=>"LIMIT",Self::Function=>"NAME",Self::Cycle=>"CYCLE"
    }}
}
pub type Result<T>=std::result::Result<T,Error>;
pub fn evaluate(input:&str, read:impl FnMut(usize,usize)->Option<Cell>)->Result<Number>{
    evaluate_bound(input, 16_384, read)
}
pub(crate) fn evaluate_bound(input:&str, max_col:usize, mut read:impl FnMut(usize,usize)->Option<Cell>)->Result<Number>{
    if input.contains("#REF!"){return Err(Error::Reference)}
    if input.len()>2048{return Err(Error::Limit)}
    let s=input.trim().trim_start_matches('=').replace([' ','\t','\n','\r','$'],"").replace('−',"-").to_uppercase();
    let mut p=Parser{max_col,src:&s,pos:0,left:250_000,depth:0,read:&mut read};
    let n=p.expr(0)?;
    if p.pos!=s.len(){return Err(Error::Syntax)}
    Ok(n)
}
struct Parser<'a>{
    max_col:usize,src:&'a str,pos:usize,left:usize,depth:u8,
    read:&'a mut dyn FnMut(usize,usize)->Option<Cell>,
}
impl Parser<'_>{
    fn peek(&self)->u8{self.src.as_bytes().get(self.pos).copied().unwrap_or_default()}
    fn take(&mut self,c:u8)->bool{if self.peek()==c{self.pos+=1;true}else{false}}
    fn require(&mut self,c:u8)->Result<()> {if self.take(c){Ok(())}else{Err(Error::Syntax)}}
    fn reference(&mut self)->Result<(usize,usize)>{
        let mut col=0usize;
        while self.peek().is_ascii_uppercase(){
            col=col.checked_mul(26).and_then(|n|n.checked_add((self.peek()-b'A'+1) as usize)).ok_or(Error::Reference)?;
            if col>self.max_col{return Err(Error::Reference)}
            self.pos+=1
        }
        let start=self.pos;
        while self.peek().is_ascii_digit(){self.pos+=1}
        let row=self.src[start..self.pos].parse::<usize>().map_err(|_|Error::Reference)?;
        if row==0 || row>1048576 || col==0{return Err(Error::Reference)}
        Ok((row,col))
    }
    fn get(&mut self,r:usize,c:usize)->Result<Cell>{
        self.left=self.left.checked_sub(1).ok_or(Error::Limit)?;
        (self.read)(r,c).ok_or(Error::Reference)
    }
    fn expr(&mut self,min:u8)->Result<Number>{
        if self.depth>=48{return Err(Error::Limit)}
        self.depth+=1;
        let mut n=self.atom()?;
        loop{
            if self.take(b'%'){n=n.combine(Number::scalar(D::from(100)),b'/')?;continue}
            let op=self.peek();
            let level=match op{b'<'|b'>'|b'='=>1,b'+'|b'-'=>2,b'*'|b'/'=>3,_=>break};
            if level<min{break}
            self.pos+=1;
            let different=op==b'<' && self.take(b'>');
            let equal=level==1 && !different && self.take(b'=');
            let b=self.expr(level+1)?;
            if level==1{
                let d=n.combine(b,b'-')?.value;
                let yes=if different{!d.is_zero()}else{(equal&&d.is_zero())||match op{b'<'=>d<D::ZERO,b'>'=>d>D::ZERO,_=>d.is_zero()}};
                n=Number::scalar(D::from(yes as u8));
            }else{n=n.combine(b,op)?;}
        }
        self.depth-=1;
        Ok(n)
    }
    fn atom(&mut self)->Result<Number>{
        if self.take(b'-'){let mut a=self.expr(4)?;a.value=-a.value;return Ok(a)}
        if self.take(b'+'){return self.expr(4)}
        if self.take(b'('){let n=self.expr(0)?;self.require(b')')?;return Ok(n)}
        let start=self.pos;
        if self.peek().is_ascii_digit()||self.peek()==b'.' {
            while self.peek().is_ascii_digit()||self.peek()==b'.'{self.pos+=1}
            let num=D::from_str(&self.src[start..self.pos]).map_err(|_|Error::Syntax)?;
            return Ok(Number::scalar(num))
        }
        let name=self.src[start..].chars().take_while(|c|c.is_alphabetic()).collect::<String>();
        if name.is_empty(){return Err(Error::Syntax)}
        self.pos+=name.len();
        if self.take(b'('){return self.call(&name)}
        self.pos=start;
        let (r,c)=self.reference()?;
        match self.get(r,c)?{
            Cell::Numeric(n)=>Ok(n),Cell::Empty=>Ok(Number::scalar(D::ZERO)),Cell::Text=>Err(Error::Empty)
        }
    }
    fn call(&mut self,name:&str)->Result<Number>{
        if let Some(function)=Function::from_name(name) {return self.finance(function)}
        let name=match name{
            "СУММ"=>"SUM","СРЗНАЧ"=>"AVERAGE","СЧЁТ"|"СЧЕТ"=>"COUNT","СЧЁТЗ"|"СЧЕТЗ"=>"COUNTA",
            "МИН"=>"MIN","МАКС"=>"MAX","ЕСЛИ"=>"IF","ЧПС"|"ЧДД"=>"NPV",
            "ЕБИТДА"|"ЭБИТДА"=>"EBITDA","СУММЕСЛИ"=>"SUMIF",s=>s,
        };
        if name=="SUMIF" {return self.sum_if()}
        // Evaluate only the chosen branch. Reading both would create spurious
        // dependencies and division errors in guard expressions.
        if name=="IF" {
            let yes=!self.expr(0)?.value.is_zero();
            if !self.take(b';'){self.require(b',')?}
            let mut selected=None;
            for branch in [true,false] {
                if branch==yes {selected=Some(self.expr(0)?);}
                else {
                    let start=self.pos;
                    let mut nested=0usize;
                    while let Some(&next)=self.src.as_bytes().get(self.pos) {
                        match next {
                            b')' if nested==0=>break,
                            b';'|b',' if nested==0=>break,
                            b'('=>nested+=1,
                            b')'=>nested-=1,
                            _=>{}
                        }
                        self.pos+=1;
                    }
                    if self.pos==start {return Err(Error::Syntax)}
                }
                if branch && !self.take(b';'){self.require(b',')?}
            }
            self.require(b')')?;
            return selected.ok_or(Error::Syntax)
        }
        let mut acc:Option<Number>=None;
        let mut args=vec![];
        let mut count=0u32;
        let mut discount=D::ONE;
        let mut add=|cell:Cell|->Result<()>{
            if name=="COUNTA"{count+=u32::from(!matches!(cell,Cell::Empty));return Ok(())}
            let Cell::Numeric(mut n)=cell else{return Ok(())};
            count+=1;
            if name=="COUNT"{return Ok(())}
            if name=="NPV" {
                if count==1{
                    if !n.plain()||n.value<=-D::ONE{return Err(Error::Unit)}
                    args.push(n);return Ok(())
                }
                discount=discount.checked_mul(D::ONE.checked_add(args[0].value).ok_or(Error::Limit)?).ok_or(Error::Limit)?;
                n.value=n.value.checked_div(discount).ok_or(Error::Limit)?;
            }
            if matches!(name,"SUM"|"AVERAGE"|"MIN"|"MAX"|"NPV"){
                acc=Some(if let Some(prev)=acc.take(){
                    if name=="MIN"||name=="MAX"{
                        if !prev.plain()&&!n.plain()&&(prev.unit!=n.unit||prev.domain!=n.domain){return Err(Error::Unit)}
                        if (name=="MIN")==(prev.value<=n.value){prev}else{n}
                    }else{prev.combine(n,b'+')?}
                }else{n});
            }else if args.len()<3 {args.push(n)}else{return Err(Error::Syntax)}
            Ok(())
        };
        loop{
            let at=self.pos;
            // A bare reference retains text/blank semantics for COUNT and COUNTA.
            let reference=self.reference().ok();
            let range=reference.filter(|_|self.peek()==b':');
            if let Some((r,c))=range {
                self.pos+=1;
                let (r2,c2)=self.reference()?;
                for i in r.min(r2)..=r.max(r2){
                    for j in c.min(c2)..=c.max(c2){add(self.get(i,j)?)?;}
                }
            }else if let Some((r,c))=reference.filter(|_|matches!(self.peek(),b')'|b','|b';') &&
                          matches!(name,"COUNT"|"COUNTA"|"SUM"|"AVERAGE"|"MIN"|"MAX"|"NPV")) {
                add(self.get(r,c)?)?;
            }else{
                self.pos=at;
                add(Cell::Numeric(self.expr(0)?))?;
            }
            if self.take(b')'){break}
            if !self.take(b';'){self.require(b',')?}
        }
        match name{
            "COUNT"|"COUNTA"=>Ok(Number::scalar(D::from(count))),
            "AVERAGE"=>acc.ok_or(Error::Empty)?.combine(Number::scalar(D::from(count)),b'/'),
            "SUM"=>Ok(acc.unwrap_or_else(|| Number::scalar(D::ZERO))),
            "MIN"|"MAX"|"NPV"=>acc.ok_or(Error::Empty),
            "ABS" if args.len()==1=>{let mut n=args.remove(0);n.value=n.value.abs();Ok(n)},
            "EBITDA" if args.len()==2=>args.remove(0).combine(args.remove(0),b'+'),
            _=>Err(Error::Function)
        }
    }

    fn separator(&mut self) -> Result<()> {
        if !self.take(b';') { self.require(b',')?; }
        Ok(())
    }

    /// Positional functions must not flatten a range or drop a blank argument.
    fn finance(&mut self, function: Function) -> Result<Number> {
        let (required, maximum) = function.arity();
        let mut args = Vec::with_capacity(maximum);
        let mut skip_payment = false;
        loop {
            let i = args.len();
            if i == maximum { return Err(Error::Syntax); }
            if matches!(self.peek(), b',' | b';' | b')') {
                if i == 2 && matches!(function, Function::PresentValue | Function::FutureValue) {
                    skip_payment = true;
                } else if i < required || (skip_payment && i == 3) {
                    return Err(Error::Syntax);
                }
                args.push(Number::scalar(D::ZERO));
            } else {
                args.push(self.expr(0)?);
            }
            if self.take(b')') { break; }
            self.separator()?;
        }
        if skip_payment && args.len() < 4 { return Err(Error::Syntax); }
        function.evaluate(&args)
    }

    fn area(&mut self) -> Result<Range> {
        let a = self.reference()?;
        let b = if self.take(b':') { self.reference()? } else { a };
        Ok(Range::new(a, b))
    }

    /// Numeric SUMIF. A quoted comparison is a literal, never a second
    /// expression evaluator. Only matched sum cells become dependencies.
    fn sum_if(&mut self) -> Result<Number> {
        let selection = self.area()?;
        self.separator()?;
        let (op, target) = if self.take(b'"') {
            let end = self.src[self.pos..].find('"').ok_or(Error::Syntax)? + self.pos;
            let raw = &self.src[self.pos..end];
            self.pos = end + 1;
            let op = ["<>", ">=", "<=", ">", "<", "="].into_iter()
                .find(|prefix| raw.starts_with(*prefix)).unwrap_or("");
            let literal = &raw[op.len()..];
            let mut value = D::from_str_exact(literal.strip_suffix('%').unwrap_or(literal)).map_err(|_| Error::Syntax)?;
            if literal.ends_with('%') {
                value = value.checked_div(D::from(100)).ok_or(Error::Limit)?;
            }
            (op, Number::scalar(value))
        } else {
            ("=", self.expr(0)?)
        };
        let sums = if self.take(b')') {
            selection
        } else {
            self.separator()?;
            let range = self.area()?;
            self.require(b')')?;
            range
        };
        let shape = |r: Range| (r.last.0 - r.first.0, r.last.1 - r.first.1);
        if shape(selection) != shape(sums) { return Err(Error::Reference); }
        let mut total = Number::scalar(D::ZERO);
        let mut dimension = None;
        for ((r,c), (row,col)) in selection.cells().zip(sums.cells()) {
            let Cell::Numeric(group) = self.get(r,c)? else { continue; };
            if !group.plain() {
                if !target.plain() && (group.unit != target.unit || group.domain != target.domain) {
                    return Err(Error::Unit);
                }
                let expected = dimension.get_or_insert_with(|| (group.unit.clone(), group.domain.clone()));
                if group.unit != expected.0 || group.domain != expected.1 { return Err(Error::Unit); }
            }
            let (a,b) = (group.value, target.value);
            let matched = match op {
                ">" => a>b, "<" => a<b, ">=" => a>=b, "<=" => a<=b, "<>" => a!=b, _ => a==b,
            };
            if !matched { continue; }
            let value = if (r,c)==(row,col) { group } else {
                let Cell::Numeric(n) = self.get(row,col)? else { continue; };
                n
            };
            total = total.combine(value, b'+')?;
        }
        Ok(total)
    }
}

/// Recognize only a complete single-column SUM. Share parser limits and the
/// reference grammar with evaluation. Fall back for expressions and reversed ranges.
pub(crate) fn simple_sum(input: &str) -> Option<(usize, usize, usize)> {
    if input.len() > 2048 || !input.contains(':') || !input.trim_start().starts_with('=') {
        return None;
    }
    let text = input.replace([' ', '\t', '\n', '\r', '$'], "").to_uppercase();
    let src = text.strip_prefix("=SUM(").or_else(|| text.strip_prefix("=СУММ("))?;
    let mut p = Parser { max_col: usize::MAX, src, pos: 0, depth: 0, left: 0, read: &mut |_,_| None };
    let (a, c) = p.reference().ok()?;
    p.require(b':').ok()?;
    let (b, d) = p.reference().ok()?;
    p.require(b')').ok()?;
    (p.pos == src.len() && c == d && a <= b && b - a < 250_000).then_some((a, b, c))
}
