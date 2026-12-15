//! An explicit two-way relation between projections on one slide.
//! Only stable object IDs are saved. The host supplies the workbook and cache.
use crate::{
    linked::Binding,
    objects::{Command, Document, Id, Source},
    workbook::{At, Range},
};
use serde::{Deserialize, Serialize};
use super::Presentation;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Link {
    pub table: Id,
    pub chart: Id,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkError {
    MissingSlide,
    MissingObject(Id),
    ExpectedCells,
    ExpectedChart,
    DifferentSource,
    OutsideRange,
    InvalidSeries,
}

impl Link {
    /// Resolve again after every document edit, including removal and rebinding.
    /// A table may include labels, totals and extra columns around the numeric series.
    pub fn resolve<'a>(&self, doc: &'a Document) -> Result<(Range, &'a Binding), LinkError> {
        let get = |id| doc.get(id).ok_or(LinkError::MissingObject(id));
        let Source::Cells { sheet, range } = &get(self.table)?.source else {
            return Err(LinkError::ExpectedCells);
        };
        let Source::Chart(binding) = &get(self.chart)?.source else {
            return Err(LinkError::ExpectedChart);
        };
        if *sheet != binding.sheet || !range.contains(binding.range.first)
            || !range.contains(binding.range.last)
        {
            return Err(LinkError::DifferentSource);
        }
        Ok((*range, binding))
    }

    /// Retarget the chart to the chosen column. Return true only if its cached
    /// series needs replacing. Changing rows alone does not reread any data.
    pub fn choose(&self, doc: &mut Document, at: At) -> Result<bool, LinkError> {
        let (range, binding) = self.resolve(doc)?;
        if !range.contains(at) || !(binding.range.first.0..=binding.range.last.0).contains(&at.0) {
            return Err(LinkError::OutsideRange);
        }
        if binding.range.first.1 == at.1 { return Ok(false); }
        let column = Range::new((binding.range.first.0, at.1), (binding.range.last.0, at.1));
        let next = Binding::new(&binding.sheet, column, binding.kind)
            .map_err(|_| LinkError::InvalidSeries)?;
        doc.apply(Command::Bind { id: self.chart, source: Source::Chart(next) })
            .map_err(|_| LinkError::InvalidSeries)?;
        Ok(true)
    }

    /// Marks report absolute worksheet rows, including reduced and binned views.
    pub fn cell(&self, doc: &Document, row: usize) -> Result<At, LinkError> {
        let (_, binding) = self.resolve(doc)?;
        let at = (row, binding.range.first.1);
        binding.range.contains(at).then_some(at).ok_or(LinkError::OutsideRange)
    }
}

impl Presentation {
    /// Assign one controlling table per chart. Multiple charts can share a table.
    pub fn connect(&mut self, slide: usize, link: Link) -> Result<(), LinkError> {
        link.resolve(self.objects(slide).ok_or(LinkError::MissingSlide)?)?;
        self.align();
        let pairs = &mut self.links[slide];
        pairs.retain(|pair| pair.chart != link.chart);
        pairs.push(link);
        Ok(())
    }

    /// Exclude stale references even for data supplied by an old or edited file.
    pub fn connections(&self, slide: usize) -> impl Iterator<Item = Link> + '_ {
        let doc = self.objects(slide);
        self.links.get(slide).into_iter().flatten().copied()
            .filter(move |link| doc.is_some_and(|d| link.resolve(d).is_ok()))
    }

    /// All chart/table pairs that can show an address, in deck order. The
    /// caller decides whether to jump, highlight, or offer a choice of views.
    pub fn targets<'a>(&'a self, sheet: &'a str, at: At) -> impl Iterator<Item = (usize, Link)> + 'a {
        (0..self.slides.len()).flat_map(move |slide| {
            let doc = self.objects(slide);
            self.connections(slide).filter_map(move |link| {
                let (range, binding) = link.resolve(doc?).ok()?;
                (binding.sheet == sheet && range.contains(at)
                    && (binding.range.first.0..=binding.range.last.0).contains(&at.0))
                    .then_some((slide, link))
            })
        })
    }

    pub fn disconnect(&mut self, slide: usize, chart: Id) -> bool {
        if slide >= self.slides.len() { return false; }
        let Some(pairs) = self.links.get_mut(slide) else { return false };
        let old = pairs.len();
        pairs.retain(|link| link.chart != chart);
        pairs.len() != old
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{linked::Kind, objects::{Bounds, Place}, studio::Slide};

    fn sample() -> (Presentation, Link) {
        let mut p = Presentation::default();
        p.append(Slide::default(), Default::default());
        let doc = p.objects_mut(0).unwrap();
        let table = doc.insert(Source::Cells {
            sheet: "log".into(), range: Range::new((6, 3), (12, 8))
        }, Place::Canvas, Bounds::default()).unwrap();
        let chart = doc.insert(Source::Chart(
            Binding::new("log", Range::new((6, 5), (12, 5)), Kind::Curve).unwrap()
        ), Place::Canvas, Bounds::default()).unwrap();
        let link = Link { table, chart };
        p.connect(0, link).unwrap();
        (p, link)
    }

    #[test]
    fn addresses_follow_the_column_and_do_not_leak_between_copies() {
        let (mut p, link) = sample();
        p.duplicate(0).unwrap();
        assert_eq!(p.connections(1).next(), Some(link));
        assert_eq!(p.targets("log",(9,3)).collect::<Vec<_>>(), vec![(0,link),(1,link)]);
        assert_eq!(p.targets("other",(9,3)).next(),None);
        assert_eq!(p.targets("log",(9,9)).next(),None);
        let doc = p.objects_mut(1).unwrap();
        assert_eq!(link.choose(doc, (9, 3)), Ok(true));
        assert_eq!(link.choose(doc, (7, 3)), Ok(false));
        assert_eq!(link.choose(doc, (5, 6)), Err(LinkError::OutsideRange));
        assert_eq!(link.cell(doc, 11), Ok((11, 3)));
        assert_eq!(link.cell(doc, 13), Err(LinkError::OutsideRange));
        assert_eq!(link.cell(p.objects(0).unwrap(), 11), Ok((11, 5)));
        assert!(p.disconnect(1, link.chart));
        assert!(p.move_slide(0, 1));
        assert_eq!(p.connections(1).next(), Some(link));
        p.remove(0);
        assert_eq!(p.connections(0).next(), Some(link));
    }

    #[test]
    fn headers_and_totals_survive_a_series_change_without_becoming_chart_points() {
        let (mut p,link)=sample();
        p.objects_mut(0).unwrap().apply(Command::Bind { id:link.table,source:Source::Cells {
            sheet:"log".into(), range:Range::new((3,1),(13,9))
        }}).unwrap();
        assert_eq!(p.targets("log",(4,3)).next(),None);
        assert_eq!(p.targets("log",(12,9)).next(),Some((0,link)));
        let doc=p.objects_mut(0).unwrap();
        assert_eq!(link.choose(doc,(13,3)),Err(LinkError::OutsideRange));
        assert_eq!(link.choose(doc,(7,9)),Ok(true));
        assert_eq!(link.resolve(doc).unwrap().1.range,Range::new((6,9),(12,9)));
    }

    #[test]
    fn stale_or_cross_sheet_references_never_retarget_another_chart() {
        let (mut p, link) = sample();
        assert_eq!(p.connect(5, link), Err(LinkError::MissingSlide));
        let doc = p.objects_mut(0).unwrap();
        doc.apply(Command::Bind { id: link.table, source: Source::Cells {
            sheet:"other".into(), range:Range::new((6, 3), (12, 8)) } }).unwrap();
        assert_eq!(link.choose(doc, (6, 3)), Err(LinkError::DifferentSource));
        assert!(doc.remove(link.table));
        assert_eq!(link.cell(doc, 8), Err(LinkError::MissingObject(link.table)));
        assert_eq!(p.connections(0).count(), 0);
    }
}
