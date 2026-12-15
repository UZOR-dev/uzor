//! A virtual, cell-addressable worksheet. The host owns the data and painting.
//! Layout and pointer routing use the same coordinates, including partial cells.
use crate::types::Rect;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub row: usize,
    pub col: usize,
}

impl Cell {
    pub fn address(self, first_row: usize) -> String {
        let mut i = self.col;
        let mut name = Vec::new();
        loop {
            name.push((b'A' + (i % 26) as u8) as char);
            if i < 26 { break; }
            i = i / 26 - 1;
        }
        let mut s: String = name.into_iter().rev().collect();
        s.push_str(&self.row.saturating_add(first_row).to_string());
        s
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Cell,
    pub end: Cell,
}

impl Selection {
    pub fn select(&mut self, cell: Cell, extend: bool) {
        if !extend { self.anchor = cell; }
        self.end = cell;
    }

    pub fn rows(self) -> Range<usize> {
        self.anchor.row.min(self.end.row)..self.anchor.row.max(self.end.row).saturating_add(1)
    }

    pub fn columns(self) -> Range<usize> {
        self.anchor.col.min(self.end.col)..self.anchor.col.max(self.end.col).saturating_add(1)
    }

    pub fn contains(self, cell: Cell) -> bool {
        self.rows().contains(&cell.row) && self.columns().contains(&cell.col)
    }

    pub fn address(self, first_row: usize) -> String {
        let first = Cell { row: self.rows().start, col: self.columns().start };
        let last = Cell { row: self.rows().end - 1, col: self.columns().end - 1 };
        if first == last { return first.address(first_row); }
        format!("{}:{}", first.address(first_row), last.address(first_row))
    }
}

/// The viewport excludes fixed row numbers and column labels.
#[derive(Clone, Debug)]
pub struct Worksheet {
    pub body: Rect,
    pub rows: usize,
    pub row_height: f64,
    pub x: f64,
    pub y: f64,
    edges: Vec<f64>,
}

impl Worksheet {
    pub fn new(body: Rect, rows: usize, height: f64, widths: &[f64]) -> Self {
        let mut edges = vec![0.0];
        for width in widths {
            edges.push(*edges.last().unwrap() + width.max(1.0));
        }
        Self { body, rows, row_height: height.max(1.0), x: 0.0, y: 0.0, edges }
    }

    pub fn limits(&self) -> (f64, f64) {
        ((*self.edges.last().unwrap() - self.body.width).max(0.0),
         (self.row_height * self.rows as f64 - self.body.height).max(0.0))
    }

    pub fn scroll_to(&mut self, x: f64, y: f64) {
        let (w,h) = self.limits();
        self.x = x.clamp(0.0,w);
        self.y = y.clamp(0.0,h);
    }

    pub fn visible_rows(&self) -> Range<usize> {
        let start = (self.y / self.row_height).floor() as usize;
        let end = ((self.y + self.body.height) / self.row_height).ceil() as usize;
        start.min(self.rows)..end.min(self.rows)
    }

    pub fn column(&self, x: f64) -> Option<usize> {
        let i = self.edges.partition_point(|v| *v <= x - self.body.x + self.x).checked_sub(1)?;
        (i + 1 < self.edges.len()).then_some(i)
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<Cell> {
        if !self.body.contains(x,y) || x >= self.body.x + self.body.width || y >= self.body.y + self.body.height { return None; }
        let col = self.column(x)?;
        let row = ((y-self.body.y+self.y)/self.row_height).floor() as usize;
        (row < self.rows).then_some(Cell { row, col })
    }

    pub fn column_bounds(&self, col: usize) -> Option<(f64, f64)> {
        let left = *self.edges.get(col)?;
        Some((self.body.x + left - self.x, self.edges.get(col+1)? - left))
    }

    pub fn rect(&self, cell: Cell) -> Option<Rect> {
        let (x,w) = self.column_bounds(cell.col)?;
        let y = self.body.y + cell.row as f64*self.row_height - self.y;
        (cell.row < self.rows).then_some(Rect::new(x,y,w,self.row_height))
    }

    pub fn reveal(&mut self, cell: Cell) {
        if let Some(r) = self.rect(cell) {
            let fit = |p: f64, size: f64, extent: f64| if p < 0.0 { p } else { (p+size.min(extent)-extent).max(0.0) };
            self.scroll_to(self.x+fit(r.x-self.body.x,r.width,self.body.width),
                           self.y+fit(r.y-self.body.y,r.height,self.body.height));
        }
    }

    /// Calls the painter only for visible cells, including the two clipped edges.
    pub fn visit(&self, mut paint: impl FnMut(Cell, Rect)) {
        let first = self.column(self.body.x).unwrap_or_default();
        for row in self.visible_rows() {
            for col in first..self.edges.len()-1 {
                let cell = Cell { row, col };
                let r = self.rect(cell).unwrap();
                if r.x >= self.body.x+self.body.width { break; }
                paint(cell,r);
            }
        }
    }
}
