//! Bind a rectangular worksheet selection to an existing Uzor figure.
//! Preserve the display order and reject gaps or incompatible units.
//! Decimal to f64 conversion happens only at the rendering boundary.
use crate::formula::{Cell, Error, Result};
use rust_decimal::prelude::ToPrimitive;
use uzor::{Rect, render::RenderContext};
use uzor_figures::FigureTheme;
use uzor_figures_registry::{
    BarSeriesSpec, BarSpec, CurveSeriesSpec, CurveSpec, FigureSpec, HistogramSpec,
    SpecBarMode, render_spec, spec_to_json,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Auto, Bars, Curve, Histogram }

pub struct RangeFigure {
    pub kind: Kind,
    pub spec: FigureSpec,
}

impl RangeFigure {
    /// One-based, inclusive corners. The caller maps view coordinates to records.
    pub fn from_cells(
        a: (usize, usize), b: (usize, usize), title: &str, kind: Kind,
        mut read: impl FnMut(usize, usize) -> Option<Cell>,
    ) -> Result<Self> {
        let first = a.0.min(b.0);
        let last = a.0.max(b.0);
        if first == 0 || a.1 == 0 || a.1 != b.1 { return Err(Error::Reference) }
        let count = last - first + 1;
        if count > 250_000 { return Err(Error::Limit) }
        let kind = match kind {
            Kind::Auto if count > 24 => Kind::Curve,
            Kind::Auto => Kind::Bars,
            Kind::Bars if count > 24 => return Err(Error::Limit),
            Kind::Curve if count < 2 => return Err(Error::Empty),
            k => k,
        };
        let mut values = Vec::with_capacity(count);
        let mut source = None;
        for row in first..=last {
            let Some(Cell::Numeric(n)) = read(row, a.1) else { return Err(Error::Empty) };
            let pair = (n.unit, n.domain);
            if source.as_ref().is_some_and(|prev| prev != &pair) { return Err(Error::Unit) }
            values.push(n.value.to_f64().ok_or(Error::Limit)?);
            source = Some(pair);
        }
        let (unit, _) = source.ok_or(Error::Empty)?;
        let name = title.to_owned();
        let title = Some(if unit.is_empty() { name.clone() } else { format!("{name} · {unit}") });
        let spec = match kind {
            Kind::Curve => FigureSpec::Curve(CurveSpec {
                series: vec![CurveSeriesSpec { name, points: values.into_iter().enumerate()
                    .map(|(i, v)| ((first + i) as f64, v)).collect() }],
                title, fill: false, downsample: Some(1800),
                legend_position: None, annotations: vec![],
            }),
            Kind::Histogram => FigureSpec::Histogram(HistogramSpec {
                bin_count: ((count as f64).sqrt().ceil() as usize).clamp(1, 50),
                samples: values, title,
            }),
            _ => FigureSpec::Bar(BarSpec {
                categories: (first..=last).map(|row| row.to_string()).collect(),
                series: vec![BarSeriesSpec { name, values }],
                mode: SpecBarMode::Grouped, title,
                show_value_labels: false, legend_position: None, annotations: vec![],
            }),
        };
        Ok(Self { kind, spec })
    }

    pub fn json(&self) -> Result<String> {
        spec_to_json(&self.spec).map_err(|_| Error::Syntax)
    }

    pub fn draw(&self, ctx: &mut dyn RenderContext, rect: Rect, light: bool) {
        let mut theme = if light { FigureTheme::light() } else { FigureTheme::dark() };
        theme.label_font = "12px Inter".into();
        theme.label_font_family = "Inter".into();
        theme.palette.fill(if light { "#3266b5" } else { "#82adf3" }.into());
        theme.background = if light { "#ffffff" } else { "#101723" }.into();
        ctx.save();
        ctx.clip_rect(rect.x, rect.y, rect.width, rect.height);
        render_spec(&self.spec, ctx, rect, &theme);
        ctx.restore();
    }
}
