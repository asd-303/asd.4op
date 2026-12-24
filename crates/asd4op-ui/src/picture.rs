//! The pixels of a picture, and painting on them.
//!
//! Colours are mixed and rounded as in vello (<https://github.com/linebender/vello>, Copyright 2020
//! the Vello Authors, MIT licence), which drew the screen before, so they are the same.

use crate::colour::Colour;
use crate::coverage::{Coverage, Fill, Mask, Rasterizer, Span, TILE};
use crate::flatten::{Bounds, Pixel, Placement, flatten};
use crate::known_shapes::KnownShapes;
use crate::path::PathEl;
use crate::screen::PixelArea;
use std::ops::Range;
use std::sync::Arc;

/// The bytes of a pixel: red, green, blue and alpha.
const PIXEL: usize = 4;
/// Those of a tile's row.
const TILE_ROW: usize = TILE as usize * PIXEL;

pub(crate) struct Picture {
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) pixels: Vec<u8>,
}

impl Picture {
    /// Everything see-through.
    pub(crate) fn new(width: u16, height: u16) -> Self {
        let pixels = vec![0; usize::from(width) * usize::from(height) * PIXEL];
        Self {
            width,
            height,
            pixels,
        }
    }

    /// The bytes of some pixels in a row of an area, which is all inside the picture.
    fn row(&mut self, area: PixelArea, y: u16, x: Range<u16>) -> &mut [u8] {
        let row = usize::from(area.y + y) * usize::from(self.width) + usize::from(area.x);
        let (start, end) = (row + usize::from(x.start), row + usize::from(x.end));
        &mut self.pixels[start * PIXEL..end * PIXEL]
    }
}

/// Something to paint, in one colour.
struct Step {
    what: What,
    pixel: [u8; PIXEL],
}

enum What {
    /// The whole pixels from (`x0`, `y0`) to (`x1`, `y1`), all of them in the area.
    Rect(Bounds),
    Shape(Arc<Coverage>),
}

/// Works out what to paint on an area of a picture, and paints all of it at the end. Kept
/// between pictures, because it reuses its memory.
#[derive(Default)]
pub(crate) struct Painter {
    area: PixelArea,
    lines: Vec<[Pixel; 2]>,
    rasterizer: Rasterizer,
    known: KnownShapes,
    /// Shapes to stay inside of. The last one is what all of them have in common.
    clips: Vec<Arc<Coverage>>,
    /// From the back to the front.
    steps: Vec<Step>,
}

impl Painter {
    /// Forgets what was not painted, and begins with an area, which may have been painted before.
    pub(crate) fn begin(&mut self, area: PixelArea) {
        self.area = area;
        self.clips.clear();
        self.steps.clear();
        self.known.begin(area);
    }

    /// Paints what is inside an outline. Its places are relative to the area's top left.
    pub(crate) fn fill(&mut self, outline: &[PathEl], placement: Placement, colour: Colour) {
        let coverage = self.cover(outline, placement);
        self.steps.push(Step {
            what: What::Shape(coverage),
            pixel: colour.pixel(),
        });
    }

    /// Paints a rectangle of whole pixels in a solid colour.
    pub(crate) fn fill_rect(&mut self, rect: Bounds, colour: Colour) {
        let rect = Bounds {
            x0: rect.x0.min(rect.x1).min(self.area.width),
            x1: rect.x1.min(self.area.width),
            y1: rect.y1.min(self.area.height),
            ..rect
        };
        let what = match self.clips.last() {
            Some(clip) => What::Shape(Arc::new(clip.intersect(&Coverage::of_rect(rect)))),
            None => What::Rect(rect),
        };
        self.steps.push(Step {
            what,
            pixel: colour.pixel(),
        });
    }

    /// From here on, what is painted stays inside an outline.
    pub(crate) fn begin_clip(&mut self, outline: &[PathEl], placement: Placement) {
        let clip = self.cover(outline, placement);
        self.clips.push(clip);
    }

    pub(crate) fn end_clip(&mut self) {
        self.clips.pop();
    }

    /// The coverage of an outline inside the clip.
    fn cover(&mut self, outline: &[PathEl], placement: Placement) -> Arc<Coverage> {
        let clip = self.clips.last();
        let whole = Bounds {
            x0: 0,
            y0: 0,
            x1: self.area.width,
            y1: self.area.height,
        };
        let bounds = clip.map_or(whole, |clip| clip.bounds());
        flatten(outline, placement, bounds, &mut self.lines);
        let coverage = self.known.coverage(&self.lines, |lines| {
            self.rasterizer.cover(lines, (whole.x1, whole.y1))
        });
        match clip {
            Some(clip) => Arc::new(clip.intersect(&coverage)),
            None => coverage,
        }
    }

    /// Paints everything on the picture. The pixels outside of the area stay as they are.
    pub(crate) fn finish(&mut self, picture: &mut Picture) {
        let area = self.area;
        /// Some rows after the other, with everything that is on them, because a large picture
        /// does not fit in the processor's fast memory.
        const TILES_AT_ONCE: u16 = 4;
        let mut next_spans = vec![0; self.steps.len()];
        for tiles in (0..area.height.div_ceil(TILE)).step_by(TILES_AT_ONCE.into()) {
            let tiles = tiles..tiles + TILES_AT_ONCE;
            for (step, next_span) in self.steps.iter().zip(&mut next_spans) {
                match &step.what {
                    What::Rect(rect) => {
                        let start = rect.y0.max(tiles.start * TILE);
                        for y in start..rect.y1.min(tiles.end * TILE) {
                            fill_row(picture.row(area, y, rect.x0..rect.x1), step.pixel);
                        }
                    }
                    What::Shape(coverage) => {
                        let spans = &coverage.spans[*next_span..];
                        for span in spans.iter().take_while(|span| span.row < tiles.end) {
                            paint(picture, area, &coverage.masks, *span, step.pixel);
                            *next_span += 1;
                        }
                    }
                }
            }
        }
        self.steps.clear();
    }
}

/// Paints one span of a shape, as far as it is in the area.
fn paint(picture: &mut Picture, area: PixelArea, masks: &[Mask], span: Span, pixel: [u8; PIXEL]) {
    let top = span.row * TILE;
    let rows = 0..TILE.min(area.height - top);
    let Fill::Masks(first) = span.fill else {
        let end = (span.end * TILE).min(area.width);
        for y in rows {
            let row = picture.row(area, top + y, span.start * TILE..end);
            if pixel[3] == 255 {
                fill_row(row, pixel);
            } else {
                blend_solid(row, pixel);
            }
        }
        return;
    };
    for (tile, mask) in (span.start..span.end).zip(&masks[first..]) {
        let start = tile * TILE;
        let end = (start + TILE).min(area.width);
        for y in rows.clone() {
            let row = picture.row(area, top + y, start..end);
            let covered = mask.as_chunks().0[usize::from(y)];
            if let Some(row) = row.as_mut_array() {
                *row = blend_masked(*row, covered, pixel);
            } else {
                // The picture ends within the tile.
                let mut whole = [0; TILE_ROW];
                whole[..row.len()].copy_from_slice(row);
                row.copy_from_slice(&blend_masked(whole, covered, pixel)[..row.len()]);
            }
        }
    }
}

fn fill_row(row: &mut [u8], pixel: [u8; PIXEL]) {
    row.as_chunks_mut().0.fill(pixel);
}

/// Paints a see-through colour.
fn blend_solid(row: &mut [u8], pixel: [u8; PIXEL]) {
    let rest = u16::from(255 - pixel[3]);
    let own: [u8; TILE_ROW] = std::array::from_fn(|i| pixel[i % PIXEL]);
    // A span is made of whole tiles, except at the picture's edge. The length that is known here
    // lets the compiler do all bytes of a tile's row at once.
    let (tiles, end) = row.as_chunks_mut::<TILE_ROW>();
    for tile in tiles {
        for (below, own) in tile.iter_mut().zip(own) {
            *below = share(u16::from(*below) * rest) + own;
        }
    }
    for (below, own) in end.iter_mut().zip(own) {
        *below = share(u16::from(*below) * rest) + own;
    }
}

/// Paints a row of a tile: as much of the colour on each pixel as is covered of it.
fn blend_masked(
    below: [u8; TILE_ROW],
    covered: [u8; TILE as usize],
    pixel: [u8; PIXEL],
) -> [u8; TILE_ROW] {
    // Everything once for each byte, which the compiler does at once.
    let own: [u16; TILE_ROW] = std::array::from_fn(|i| pixel[i % PIXEL].into());
    let covered: [u16; TILE_ROW] = std::array::from_fn(|i| covered[i / PIXEL].into());
    std::array::from_fn(|i| {
        // The product divided by 255, without its rest.
        let alpha = u16::from(pixel[3]) * covered[i];
        let rest = 255 - ((alpha + (alpha >> 8) + 1) >> 8);
        share(u16::from(below[i]) * rest + own[i] * covered[i])
    })
}

/// A product of two bytes as a byte. It divides by 256 and rounds up, which is faster than
/// dividing by 255, and exact for the products of 255.
fn share(product: u16) -> u8 {
    ((product + 255) >> 8) as u8
}
