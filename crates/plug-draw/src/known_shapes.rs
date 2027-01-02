//! Shapes that were drawn a moment ago. Most of the screen stays as it is from one drawing to
//! the next, and working out what a shape covers takes most of the time. So that is kept for the
//! next drawing of the same area, and used again for every shape whose lines are the same.

use crate::coverage::Coverage;
use crate::flatten::Pixel;
use crate::pixel_area::PixelArea;
use std::collections::HashMap;
use std::sync::Arc;

type Lines = [[Pixel; 2]];

/// Enough to tell shapes apart nearly always: how many lines, and where some of them are.
#[derive(PartialEq, Eq, Hash)]
struct Key(usize, [[u32; 4]; 3]);

impl Key {
    fn of(lines: &Lines) -> Self {
        let places = [0, lines.len() / 2, lines.len().saturating_sub(1)];
        let line = |at: usize| {
            let [from, to] = lines.get(at).copied().unwrap_or_default();
            [from.x, from.y, to.x, to.y].map(f32::to_bits)
        };
        Self(lines.len(), places.map(line))
    }
}

struct Shape {
    lines: Box<Lines>,
    coverage: Arc<Coverage>,
}

/// The shapes of the last drawing of an area, and those of the one that is being made.
#[derive(Default)]
struct Drawing {
    last: HashMap<Key, Shape>,
    this: HashMap<Key, Shape>,
}

#[derive(Default)]
pub(crate) struct KnownShapes {
    /// The one that is being drawn is the last.
    areas: Vec<(PixelArea, Drawing)>,
}

impl KnownShapes {
    /// More than there are parts on the screen. Those of pages that are not shown any more go.
    const MOST_AREAS: usize = 24;

    /// Tells that a drawing of an area begins.
    pub(crate) fn begin(&mut self, area: PixelArea) {
        let known = self.areas.iter().position(|(known, _)| *known == area);
        let (_, mut drawing) = match known {
            Some(place) => self.areas.remove(place),
            None => (area, Drawing::default()),
        };
        drawing.last = std::mem::take(&mut drawing.this);
        if self.areas.len() >= Self::MOST_AREAS {
            self.areas.remove(0);
        }
        self.areas.push((area, drawing));
    }

    /// The coverage of the shape inside `lines`, worked out by `cover` if it is not known.
    pub(crate) fn coverage(
        &mut self,
        lines: &Lines,
        cover: impl FnOnce(&Lines) -> Coverage,
    ) -> Arc<Coverage> {
        if self.areas.is_empty() {
            self.areas.push(Default::default());
        }
        let last = self.areas.len() - 1;
        let Drawing { last, this } = &mut self.areas[last].1;
        let is_same = |shape: &Shape| *shape.lines == *lines;
        let key = Key::of(lines);
        let known = this.remove(&key).filter(is_same);
        let shape = known.or_else(|| last.remove(&key).filter(is_same));
        let shape = shape.unwrap_or_else(|| Shape {
            lines: lines.into(),
            coverage: Arc::new(cover(lines)),
        });
        let coverage = Arc::clone(&shape.coverage);
        this.insert(key, shape);
        coverage
    }
}
