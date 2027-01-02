#![forbid(unsafe_code)]
//! Draws shapes and text into a [`Picture`], at any scale.
//!
//! The crate knows nothing about plugins, windows or hosts, nor what is drawn with it. Whoever draws
//! brings the fonts and the colours, makes a [`Canvas`] for an area of the picture, and puts the pixels
//! wherever they are to be seen.

mod canvas;
mod colour;
mod coverage;
mod flatten;
mod font;
mod geometry;
mod glow;
mod instant;
mod known_shapes;
mod parallel;
mod path;
mod picture;
mod pixel_area;
mod stroke;
mod text;

pub use canvas::{Align, Canvas, Tools};
pub use colour::Colour;
pub use font::{Font, Glyph};
pub use geometry::{Arc, Circle, Line, Margin, Point, Rect, RoundedRect, Shape, Size, Vec2};
pub use instant::Instant;
pub use path::{BezPath, PathEl};
pub use picture::Picture;
pub use pixel_area::{PixelArea, pixel_length};
pub use stroke::{Cap, Join, Stroke};
pub use text::{Face, Fonts, PlacedGlyph, Style, shortened};
