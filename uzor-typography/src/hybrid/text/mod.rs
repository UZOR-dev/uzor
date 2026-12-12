//! Text as the hybrid document sets it: the markup of a frame ([`markup`]),
//! what an object covers when text is told to flow around it ([`silhouette`]),
//! and the flow itself ([`flow`]): around contours, out of rectangles it is
//! told to stay out of, and on into the frames of a chain.

pub mod flow;
pub mod markup;
pub mod silhouette;
