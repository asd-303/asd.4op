//! Where something is in a picture, in its pixels.

use crate::geometry::{Rect, Size};

/// A rectangle of the picture, in its pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelArea {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl PixelArea {
    /// The pixels that `area` touches, at `scale`, on a screen of a logical `size`.
    pub fn around(area: Rect, scale: f64, size: Size) -> Self {
        let pixels = area.scale_from_origin(scale).expand();
        let (x, y) = (pixels.x0 as u16, pixels.y0 as u16);
        Self {
            x,
            y,
            width: (pixels.x1 as u16).min(pixel_length(size.width, scale)) - x,
            height: (pixels.y1 as u16).min(pixel_length(size.height, scale)) - y,
        }
    }
}

/// How many pixels long a side of a screen is at `scale`.
pub fn pixel_length(logical: f64, scale: f64) -> u16 {
    (logical * scale).round() as u16
}
