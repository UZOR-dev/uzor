//! Editable worksheet seeds. No precalculated data or dependency on a host UI.
use crate::{formula::Error, workbook::{At, Range}};

/// Twelve equal periods with payments at period end, nominal annual interest,
/// and a 12-month straight-line asset schedule at zero residual value.
/// The final repayment clears any rounding remainder. Hosts supply headings.
pub struct Schedule {
    pub cells: Vec<(At, Option<String>)>,
    pub table: Range,
    pub balance: Range,
    pub interest: Range,
    pub spark: At,
}

impl Schedule {
    pub fn annual(top: usize, labels: [&str; 10]) -> Result<Self, Error> {
        if top == 0 || top > 1_048_576 - 14 { return Err(Error::Reference); }
        let mut cells = Vec::new();
        let mut put = |row, col, s| cells.push(((row, col), Some(s)));
        for (c, value) in [labels[0], "100000", labels[1], "12", labels[2], "60000"].iter().enumerate() {
            put(top, c+1, value.to_string());
        }
        let first = top + 3;
        let last = first + 11;
        for (c, label) in labels[3..].iter().enumerate() {
            put(first-1, c+1, label.to_string());
        }
        for r in first..=last {
            let args = format!("$D${top}/1200;A{r};12;$B${top}");
            put(r, 1, (r-first+1).to_string());
            put(r, 2, format!("=ROUND(C{r}+D{r};2)"));
            put(r, 3, format!("=ROUND(-IPMT({args});2)"));
            put(r, 4, if r == last { format!("=E{}", r-1) }
                else { format!("=ROUND(-PPMT({args});2)") });
            put(r, 5, format!("=ROUND($B${top}-SUM($D${first}:D{r});2)"));
            put(r, 6, format!("=ROUND(SLN($F${top};0;12)*A{r};2)"));
        }
        Ok(Self {
            cells,
            table: Range::new((top, 1), (last, 6)),
            balance: Range::new((first, 5), (last, 5)),
            interest: Range::new((first, 3), (last, 3)),
            spark: (first, 7),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{formula::Cell, workbook::Sheet, linked::{Binding,Kind}};
    use rust_decimal::Decimal;

    #[test]
    fn embedded_series_are_formulas_and_not_cached_example_numbers() {
        let template = Schedule::annual(8, ["Title"; 10]).unwrap();
        let mut sheet = Sheet::blank(50, 7);
        let source = |_,_| Some(Cell::Empty);
        sheet.write(template.cells, &source).unwrap();
        let link = Binding::new("tab", template.balance, Kind::Curve).unwrap();
        let series = |s: &Sheet| link.snapshot(|_,r,c| s.value((r,c), &source)).unwrap().values;
        let original = series(&sheet);
        assert_eq!(original[0], Decimal::new(9211512, 2));
        assert_eq!(original[11], Decimal::ZERO);
        sheet.write([((8, 2), Some("120000".into())), ((8, 4), Some("0".into()))], &source).unwrap();
        assert_eq!(series(&sheet), (0..12).rev().map(|n| Decimal::from(n * 10000)).collect::<Vec<_>>());
        let dep = Binding::new("tab", Range::new((11,6),(22,6)), Kind::Curve).unwrap()
            .snapshot(|_,r,c| sheet.value((r,c), &source)).unwrap();
        assert_eq!(dep.values[11], Decimal::from(60000));
        assert!(sheet.undo(&source));
        assert_eq!(series(&sheet), original);
    }
}
