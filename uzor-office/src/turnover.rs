//! A portable, single-unit turnover statement. The data provider owns coverage
//! and identity. The worksheet holds an editable scenario separate from the source.
use crate::{formula::Error, workbook::{At, Range}};
use rust_decimal::Decimal;

#[derive(Clone, Debug)]
pub struct Period {
    pub label: String,
    pub opening: Option<Decimal>,
    pub incoming: Decimal,
    /// Signed outflow, zero or negative.
    pub outgoing: Decimal,
    pub closing: Option<Decimal>,
    pub count: usize,
    /// False means known movements only. A gap must not be inferred.
    pub complete: bool,
}

impl Period {
    pub fn net(&self) -> Option<Decimal> { self.incoming.checked_add(self.outgoing) }

    pub fn difference(&self) -> Option<Decimal> {
        if !self.complete { return None; }
        self.closing?.checked_sub(self.opening?)?.checked_sub(self.net()?)
    }
}

pub struct Labels<'a> {
    pub columns: [&'a str;10],
    pub total: &'a str,
    pub covered: &'a str,
    pub partial: &'a str,
}

pub struct Block {
    pub cells: Vec<(At, Option<String>)>,
    pub table: Range,
    pub movement: Range,
    pub cumulative: Range,
    pub differences: Range,
    pub spark: At,
}

// Never evaluate a formula supplied as a caption by a data provider.
fn text(s:&str) -> String {
    format!("'{}",s.replace(['\n','\r','\t']," "))
}

impl Block {
    /// Each period supplies independent observed balances. The editable net,
    /// running total and reconciliation are ordinary worksheet expressions.
    pub fn build(top:usize, title:[&str;5], periods:&[Period], labels:Labels<'_>) -> Result<Self,Error> {
        if periods.is_empty() {return Err(Error::Empty);}
        if periods.len()>10_000 {return Err(Error::Limit);}
        let total=top.checked_add(periods.len()+2).ok_or(Error::Reference)?;
        if top==0 || total>1_048_576 {return Err(Error::Reference);}
        let first=top+2;
        let last=total-1;
        let mut cells=Vec::new();
        let mut put=|r,c,s|cells.push(((r,c),Some(s)));
        for (i,s) in title.into_iter().enumerate(){put(top,i+1,text(s));}
        for (i,s) in labels.columns.into_iter().enumerate(){put(top+1,i+1,text(s));}
        for (i,p) in periods.iter().enumerate() {
            if p.incoming<Decimal::ZERO || p.outgoing>Decimal::ZERO {return Err(Error::Unit);}
            let r=first+i;
            put(r,1,text(&p.label));
            if let Some(n)=p.opening {put(r,2,n.normalize().to_string());}
            put(r,3,p.incoming.normalize().to_string());
            put(r,4,p.outgoing.normalize().to_string());
            put(r,5,format!("=C{r}+D{r}"));
            if let Some(n)=p.closing {put(r,6,n.normalize().to_string());}
            if p.difference().is_some() {put(r,7,format!("=F{r}-B{r}-E{r}"));}
            put(r,8,if r==first {format!("=E{r}")} else {format!("=H{}+E{r}",r-1)});
            put(r,9,p.count.to_string());
            put(r,10,text(if p.complete { labels.covered } else { labels.partial }));
        }
        put(total,1,text(labels.total));
        if periods[0].opening.is_some() {put(total,2,format!("=B{first}"));}
        for (col,name) in [(3,"C"),(4,"D"),(5,"E"),(9,"I")] {
            put(total,col,format!("=SUM({name}{first}:{name}{last})"));
        }
        if periods[periods.len()-1].closing.is_some() {put(total,6,format!("=F{last}"));}
        let complete=periods.iter().all(|p|p.complete);
        if complete && periods[0].opening.is_some() && periods[periods.len()-1].closing.is_some() {
            put(total,7,format!("=F{total}-B{total}-E{total}"));
        }
        put(total,8,format!("=H{last}"));
        put(total,10,text(if complete {labels.covered}else{labels.partial}));
        let series=|c|Range::new((first,c),(last,c));
        Ok(Self {cells,table:Range::new((top,1),(total,10)),movement:series(5),
            cumulative:series(8),differences:Range::new((first,7),(total,7)),spark:(top,6)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{formula::Cell,linked::{Binding,Kind},workbook::Sheet};

    fn sample() -> Period {
        Period {label:"=A4".into(),opening:Some(10.into()),incoming:5.into(),outgoing:(-4).into(),
            closing:Some(11.into()),count:2,complete:true}
    }
    fn block(p:&[Period])->Block{
        Block::build(3,["title";5],p,Labels{columns:["column";10],total:"total",covered:"ok",partial:"partial"}).unwrap()
    }
    #[test]
    fn one_edit_updates_both_series_and_reconciliation_without_changing_the_provider() {
        let p=sample();
        let b=block(&[p.clone(),p.clone()]);
        let mut sheet=Sheet::blank(10,12);
        let blank=|_,_|Some(Cell::Empty);
        sheet.write(b.cells,&blank).unwrap();
        let sum=Binding::new("tab",b.cumulative,Kind::Curve).unwrap();
        let read=|s:&Sheet|sum.snapshot(|_,r,c|s.value((r,c),&blank)).unwrap().values;
        assert_eq!(read(&sheet),[Decimal::ONE,Decimal::TWO]);
        assert_eq!(sheet.value((5,1),&blank),Ok(Cell::Text));
        sheet.paste((5,3),"7",&blank).unwrap();
        assert_eq!(read(&sheet),[Decimal::from(3),Decimal::from(4)]);
        assert_eq!(sheet.value((5,7),&blank),Ok(Cell::decimal("-2","","")));
        assert_eq!(p.difference(),Some(Decimal::ZERO));
        assert!(sheet.undo(&blank));
        assert_eq!(read(&sheet),[Decimal::ONE,Decimal::TWO]);
    }
    #[test]
    fn unknown_opening_and_partial_coverage_do_not_fabricate_zero_variance() {
        let mut p=sample();
        p.opening=None;
        let mut q=sample();
        q.complete=false;
        let b=block(&[p,q]);
        assert!(!b.cells.iter().any(|((r,c),_)| *r>=5 && *c==7));
        assert_eq!(b.movement,Range::new((5,5),(6,5)));
        assert_eq!(b.spark,(3,6));
    }
}
