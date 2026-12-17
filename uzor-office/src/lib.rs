//! Portable models. The host owns source records, labels, persistence and drawing.
pub mod allocation;
pub mod calculator;
pub mod delimited;
pub mod flow;
pub mod formula;
pub mod finance;
pub mod workbook;
pub mod linked;
pub mod objects;
pub mod surface;
pub mod range_view;
pub mod chart_view;
pub mod spark;
pub mod templates;
pub mod turnover;
pub mod waterfall;
pub mod editor;
pub mod canvas;
pub mod presentation;
pub mod studio;

// Reuse the standalone full-bleed writer without dragging the native font
// catalog or the PDF rasterizer into a WASM worksheet.
#[path="../../uzor-typography/src/pptx.rs"]
pub mod pptx;

#[cfg(feature = "figures")]
pub mod figure;
#[cfg(feature = "figures")]
pub mod presenter;
