//! How much of each pixel a shape covers: the exact area inside it, for smooth edges.
//!
//! The picture is divided into tiles of 4 by 4 pixels. Only a tile with a part of the edge in it
//! needs a number for each pixel. What lies between two of those in a row of tiles is either all
//! inside or all outside, so a large shape costs hardly more than a small one.
//!
//! This is the way of vello's sparse strips (<https://github.com/linebender/vello>, Copyright 2020
//! the Vello Authors, MIT licence), which drew the screen before. The order of the sums is the
//! same too, so that no pixel is rounded to another number than it was.

use crate::flatten::{Bounds, Pixel, fused};

/// The pixels along a side of a tile.
pub(crate) const TILE: u16 = 4;
const SIDE: usize = TILE as usize;

/// The coverage of a tile's pixels, row by row. 255 is all of a pixel.
pub(crate) type Mask = [u8; SIDE * SIDE];

/// Some tiles beside each other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Span {
    /// The row of tiles.
    pub(crate) row: u16,
    pub(crate) start: u16,
    pub(crate) end: u16,
    pub(crate) fill: Fill,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Fill {
    /// Every pixel is inside.
    Solid,
    /// Each tile has a mask. This is where that of the first one is.
    Masks(usize),
}

/// A shape's coverage: spans from the top left to the bottom right that do not overlap.
#[derive(Clone, Debug, Default)]
pub(crate) struct Coverage {
    pub(crate) spans: Vec<Span>,
    pub(crate) masks: Vec<Mask>,
}

impl Coverage {
    /// The pixels of all tiles with some coverage.
    pub(crate) fn bounds(&self) -> Bounds {
        let (Some(first), Some(last)) = (self.spans.first(), self.spans.last()) else {
            return Bounds::default();
        };
        let start = self.spans.iter().map(|span| span.start).min();
        let end = self.spans.iter().map(|span| span.end).max();
        Bounds {
            x0: start.unwrap_or(0) * TILE,
            y0: first.row * TILE,
            x1: end.unwrap_or(0) * TILE,
            y1: (last.row + 1) * TILE,
        }
    }

    /// Adds a mask at the end, in the last span if that ends here.
    fn push_mask(&mut self, row: u16, tile: u16, mask: Mask) {
        match self.spans.last_mut() {
            Some(span)
                if span.row == row && span.end == tile && matches!(span.fill, Fill::Masks(_)) =>
            {
                span.end += 1;
            }
            _ => self.spans.push(Span {
                row,
                start: tile,
                end: tile + 1,
                fill: Fill::Masks(self.masks.len()),
            }),
        }
        self.masks.push(mask);
    }

    fn push_solid(&mut self, row: u16, start: u16, end: u16) {
        if start >= end {
            return;
        }
        match self.spans.last_mut() {
            Some(span)
                if span.row == row && span.end == start && matches!(span.fill, Fill::Solid) =>
            {
                span.end = end;
            }
            _ => self.spans.push(Span {
                row,
                start,
                end,
                fill: Fill::Solid,
            }),
        }
    }

    /// The coverage of a rectangle of whole pixels.
    pub(crate) fn of_rect(rect: Bounds) -> Self {
        let mut coverage = Self::default();
        let Bounds { x0, y0, x1, y1 } = rect;
        for row in y0 / TILE..y1.div_ceil(TILE) {
            let is_whole = row * TILE >= y0 && (row + 1) * TILE <= y1;
            for tile in x0 / TILE..x1.div_ceil(TILE) {
                if is_whole && tile * TILE >= x0 && (tile + 1) * TILE <= x1 {
                    coverage.push_solid(row, tile, tile + 1);
                    continue;
                }
                let mask = std::array::from_fn(|i| {
                    let (x, y) = (tile * TILE + i as u16 % TILE, row * TILE + i as u16 / TILE);
                    if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                        255
                    } else {
                        0
                    }
                });
                coverage.push_mask(row, tile, mask);
            }
        }
        coverage
    }

    /// What two shapes have in common.
    pub(crate) fn intersect(&self, other: &Self) -> Self {
        let mut common = Self::default();
        let (mut a, mut b) = (self.spans.iter().peekable(), other.spans.iter().peekable());
        while let (Some(first), Some(second)) = (a.peek(), b.peek()) {
            let ends = [(first.row, first.end), (second.row, second.end)];
            if first.row == second.row {
                let (start, end) = (first.start.max(second.start), first.end.min(second.end));
                match (first.fill, second.fill) {
                    (Fill::Solid, Fill::Solid) => common.push_solid(first.row, start, end),
                    _ => {
                        for tile in start..end {
                            let mask = match (self.mask(first, tile), other.mask(second, tile)) {
                                (Some(a), Some(b)) => product(a, b),
                                (Some(mask), None) | (None, Some(mask)) => *mask,
                                (None, None) => [255; SIDE * SIDE],
                            };
                            common.push_mask(first.row, tile, mask);
                        }
                    }
                }
            }
            if ends[0] <= ends[1] {
                a.next();
            } else {
                b.next();
            }
        }
        common
    }

    /// The mask of a span's tile, if the span is not solid.
    fn mask(&self, span: &Span, tile: u16) -> Option<&Mask> {
        match span.fill {
            Fill::Solid => None,
            Fill::Masks(first) => self.masks.get(first + usize::from(tile - span.start)),
        }
    }
}

fn product(a: &Mask, b: &Mask) -> Mask {
    let mut product = *a;
    for (own, other) in product.iter_mut().zip(b) {
        *own = ((u16::from(*own) * u16::from(*other) + 255) >> 8) as u8;
    }
    product
}

/// The tile that a place is in. Like `floor`, which takes long on processors that do not have it.
fn tile_at(place: f32) -> i32 {
    let towards_zero = place as i32;
    towards_zero - i32::from(place < towards_zero as f32)
}

/// What a tile holds for each line of the outline in it, packed so that they sort by place.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct TileLine(u64);

impl TileLine {
    fn new(row: u16, tile: u16, line: usize, crosses_top: bool) -> Self {
        let place = u64::from(row) << 48 | u64::from(tile) << 32;
        Self(place | (line as u64) << 1 | u64::from(crosses_top))
    }

    fn row(self) -> u16 {
        (self.0 >> 48) as u16
    }

    fn tile(self) -> u16 {
        (self.0 >> 32) as u16
    }

    fn line(self) -> usize {
        (self.0 as u32 >> 1) as usize
    }

    /// Whether the line enters or leaves the tile through its top, which changes whether the
    /// tiles to the right of it are inside.
    fn crosses_top(self) -> bool {
        self.0 & 1 == 1
    }
}

/// What the lines to the left of the picture do to a row of tiles.
#[derive(Clone, Copy, Debug, Default)]
struct Left {
    /// How many more lines go up through the row's top than down.
    winding: i32,
    /// The same for each row of pixels, less `winding`, where a line ends within the row.
    partial: [f32; SIDE],
}

/// Works out coverage. Kept between shapes, because it reuses its memory.
#[derive(Default)]
pub(crate) struct Rasterizer {
    tiles: Vec<TileLine>,
    left: Vec<Left>,
    /// Whether `left` has anything in it.
    is_left_used: bool,
}

impl Rasterizer {
    /// The coverage of the shape inside `lines`, for a picture of `width` by `height`.
    /// Outlines within each other all count as inside if they turn the same way.
    pub(crate) fn cover(&mut self, lines: &[[Pixel; 2]], (width, height): (u16, u16)) -> Coverage {
        let mut coverage = Coverage::default();
        let (columns, rows) = (width.div_ceil(TILE), height.div_ceil(TILE));
        self.tiles.clear();
        if self.is_left_used || self.left.len() != usize::from(rows) {
            self.left.clear();
            self.left.resize(rows.into(), Left::default());
            self.is_left_used = false;
        }
        for (index, line) in lines.iter().enumerate() {
            self.add_line(index, *line, columns, rows);
        }
        self.tiles.sort_unstable();
        self.sum_up(lines, columns, &mut coverage);
        coverage
    }

    /// Notes the line in every tile that it runs through.
    fn add_line(&mut self, index: usize, [from, to]: [Pixel; 2], columns: u16, rows: u16) {
        // In tiles from here on.
        let side = f32::from(TILE);
        let (p0, p1) = ([from.x / side, from.y / side], [to.x / side, to.y / side]);
        let (left, right) = if p0[0] < p1[0] {
            (p0[0], p1[0])
        } else {
            (p1[0], p0[0])
        };
        if left > f32::from(columns) {
            return;
        }
        let goes_down = p0[1] < p1[1];
        let ([top_x, top], [bottom_x, bottom]) = if goes_down { (p0, p1) } else { (p1, p0) };
        // Numbers below 0 become 0 here.
        let first_row = (top as u16).min(rows);
        let end_row = (bottom as u16)
            .saturating_add(u16::from(bottom > f32::from(bottom as u16)))
            .min(rows);
        let direction = if goes_down { -1 } else { 1 };

        if right < 0.0 {
            for row in first_row..end_row {
                let y = f32::from(row);
                if top < y && bottom >= y + 1.0 {
                    // All of the row, which no sum needs to tell.
                    self.left[usize::from(row)].winding += direction;
                    self.is_left_used = true;
                } else {
                    self.add_left(row, [top, bottom], direction, top <= y);
                }
            }
            return;
        }

        let is_in_one_tile = tile_at(top) == tile_at(bottom) && tile_at(top_x) == tile_at(bottom_x);
        if is_in_one_tile || left == right {
            let mut tile = left as u16;
            if tile >= columns {
                if is_in_one_tile {
                    return;
                }
                // Along the right edge it still ends what is inside.
                tile = columns - 1;
            }
            for row in first_row..end_row {
                let crosses_top = f32::from(row) >= top;
                let line = TileLine::new(row, tile, index, crosses_top);
                self.tiles.push(line);
            }
            return;
        }

        let slope = (p1[0] - p0[0]) / (p1[1] - p0[1]);
        let goes_right = bottom_x >= top_x;
        let x_at = |y: f32| p0[0] + (y - p0[1]) * slope;
        for row in first_row..end_row {
            let y = f32::from(row);
            let crosses_top = y >= top;
            let row_top = larger(top, y);
            let row_bottom = smaller(bottom, y + 1.0);
            let (x_top, x_bottom) = (x_at(row_top), x_at(row_bottom));
            // For a flat line they are not numbers, and this makes them its ends.
            let row_left = larger(smaller(x_top, x_bottom), left);
            let row_right = smaller(larger(x_top, x_bottom), right);
            if row_left < 0.0 {
                if row_right < 0.0 {
                    self.add_left(row, [row_top, row_bottom], direction, crosses_top);
                    continue;
                }
                let per_x = (p1[1] - p0[1]) / (p1[0] - p0[0]);
                let edge = row_top - x_top * per_x;
                let outside = if x_top < 0.0 {
                    [row_top, row_bottom.min(edge)]
                } else {
                    [row_top.max(edge), row_bottom]
                };
                // The tile at the edge gets the line too, and counts its crossing of the top.
                self.add_left(row, outside, direction, false);
            }
            let (first, last) = (row_left as u16, (row_right as u16).min(columns - 1));
            for tile in first..=last {
                let is_at_top = tile == if goes_right { first } else { last };
                let line = TileLine::new(row, tile, index, crosses_top && is_at_top);
                self.tiles.push(line);
            }
        }
    }

    /// Notes a part of a line to the left of the picture, from its top to its bottom in tiles.
    fn add_left(&mut self, row: u16, [top, bottom]: [f32; 2], direction: i32, crosses_top: bool) {
        self.is_left_used = true;
        let left = &mut self.left[usize::from(row)];
        let (y, side, sign) = (f32::from(row), f32::from(TILE), direction as f32);
        let (start, end) = ((top - y) * side, (bottom - y) * side);
        let counted = if crosses_top {
            left.winding += direction;
            sign
        } else {
            0.0
        };
        for (i, partial) in left.partial.iter_mut().enumerate() {
            let pixel = i as f32;
            let height = ((pixel + 1.0).min(end) - pixel.max(start)).max(0.0);
            *partial = fused(height, sign, *partial - counted);
        }
    }

    /// Goes through the tiles from the left to the right of each row. Every line changes the
    /// pixels to the right of it.
    fn sum_up(&self, lines: &[[Pixel; 2]], columns: u16, coverage: &mut Coverage) {
        let mut next_row = 0;
        for in_row in self.tiles.chunk_by(|a, b| a.row() == b.row()) {
            let row = in_row[0].row();
            self.fill_rows(next_row..row, columns, coverage);
            next_row = row + 1;
            self.sum_up_row(row, in_row, lines, columns, coverage);
        }
        self.fill_rows(next_row..self.left.len() as u16, columns, coverage);
    }

    /// Rows without a line in them are all inside or all outside.
    fn fill_rows(&self, rows: std::ops::Range<u16>, columns: u16, coverage: &mut Coverage) {
        if !self.is_left_used {
            return;
        }
        for row in rows {
            if self.left[usize::from(row)].winding != 0 {
                coverage.push_mask(row, 0, [255; SIDE * SIDE]);
                coverage.push_solid(row, 1, columns);
            }
        }
    }

    fn sum_up_row(
        &self,
        row: u16,
        tiles: &[TileLine],
        lines: &[[Pixel; 2]],
        columns: u16,
        coverage: &mut Coverage,
    ) {
        let left = self.left[usize::from(row)];
        let mut winding = left.winding;
        // The winding at the left edge of the tile, for each row of pixels.
        let mut edge = [winding as f32; SIDE];
        // Where the last tile ended.
        let mut end = 0;
        if tiles[0].tile() == 0 {
            for (edge, partial) in edge.iter_mut().zip(left.partial) {
                *edge += partial;
            }
        } else if winding != 0 {
            coverage.push_mask(row, 0, [255; SIDE * SIDE]);
            end = 1;
        }

        for in_tile in tiles.chunk_by(|a, b| a.tile() == b.tile()) {
            let tile = in_tile[0].tile();
            if tile > end {
                if winding != 0 {
                    coverage.push_solid(row, end, tile);
                }
                // Free of what rounding added on the way here.
                edge = [winding as f32; SIDE];
            }
            let mut sums = Sums::new(edge);
            for line in in_tile {
                winding += sums.add(lines[line.line()], row, tile, line.crosses_top());
            }
            coverage.push_mask(row, tile, sums.mask());
            edge = sums.edge;
            end = tile + 1;
        }
        if winding != 0 {
            coverage.push_solid(row, end, columns);
        }
    }
}

/// The coverage of a tile's pixels while its lines are added.
struct Sums {
    /// For each column, from its top.
    columns: [[f32; SIDE]; SIDE],
    /// The winding at the right edge.
    edge: [f32; SIDE],
}

impl Sums {
    fn new(edge: [f32; SIDE]) -> Self {
        Self {
            columns: [edge; SIDE],
            edge,
        }
    }

    /// Adds a line, and tells by how much it changes the winding of the tiles to the right.
    ///
    /// There are no decisions in here, although most lines do not touch most columns: which ones
    /// they touch is different every time, and a wrong guess of the processor takes longer than
    /// the sum.
    fn add(&mut self, [p0, p1]: [Pixel; 2], row: u16, tile: u16, crosses_top: bool) -> i32 {
        let left = f32::from(tile) * f32::from(TILE);
        let top = f32::from(row) * f32::from(TILE);
        let (x0, y0, x1, y1) = (p0.x - left, p0.y - top, p1.x - left, p1.y - top);
        if y0 == y1 {
            return 0;
        }
        let goes_down = y0 < y1;
        let sign = if goes_down { -1.0 } else { 1.0 };
        let (top_y, bottom_y) = (smaller(y0, y1), larger(y0, y1));
        let (top_x, bottom_x) = if goes_down { (x0, x1) } else { (x1, x0) };
        // Without end for a vertical line.
        let y_slope = (bottom_y - top_y) / (bottom_x - top_x);
        let x_slope = 1.0 / y_slope;
        // Where the line would be at the top of the tile.
        let base = fused(top_y, -x_slope, top_x);
        // The part of the line in each row of pixels. Where there is none, the end is before the
        // start, and everything below counts from the end to the end.
        let starts: [f32; SIDE] = std::array::from_fn(|y| larger(top_y, y as f32));
        let ends: [f32; SIDE] = std::array::from_fn(|y| smaller(bottom_y, y as f32 + 1.0));

        // Where the line crosses the left edge of a column, or its nearest end if it does not, for
        // each row of pixels.
        let crossing = |x: usize| {
            let at = fused(x as f32 - top_x, y_slope, top_y);
            let y: [f32; SIDE] = std::array::from_fn(|y| smaller(larger(at, starts[y]), ends[y]));
            let x = y.map(|y| fused(y, x_slope, base));
            (y, x)
        };
        let mut from = crossing(0);
        let mut heights = [0.0; SIDE];
        for (x, column) in self.columns.iter_mut().enumerate() {
            let to = crossing(x + 1);
            for y in 0..SIDE {
                // The part of the line in this pixel, and the area to the right of that.
                let height = (to.0[y] - from.0[y]).abs();
                let area = height * (x as f32 + 1.0 - 0.5 * (to.1[y] + from.1[y]));
                column[y] += heights[y] + sign * area;
                heights[y] += sign * height;
            }
            from = to;
        }
        for (edge, height) in self.edge.iter_mut().zip(heights) {
            *edge += height;
        }
        i32::from(crosses_top) * sign as i32
    }

    fn mask(&self) -> Mask {
        // The compiler does all rows at once for whole numbers of this size, but not for bytes.
        let covered = self.columns.map(|column| {
            column.map(|winding| smaller(fused(winding.abs(), 255.0, 0.5), 255.0) as i32)
        });
        std::array::from_fn(|i| covered[i % SIDE][i / SIDE] as u8)
    }
}

/// The larger one, and `b` if `a` is not a number: where a vertical line runs along the edge of
/// a pixel, its height there is not known, and the line belongs to the pixel at its right.
fn larger(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

fn smaller(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: u16 = 64;

    /// The coverage of every pixel of a picture, for an outline through these points.
    fn covered(points: &[(f32, f32)]) -> Vec<u8> {
        let pixels: Vec<Pixel> = points.iter().map(|&(x, y)| Pixel { x, y }).collect();
        let ends = pixels.iter().cycle().skip(1);
        let lines: Vec<[Pixel; 2]> = pixels.iter().zip(ends).map(|(a, b)| [*a, *b]).collect();
        spread(&Rasterizer::default().cover(&lines, (SIZE, SIZE)))
    }

    fn spread(coverage: &Coverage) -> Vec<u8> {
        let size = usize::from(SIZE);
        let mut covered = vec![0; size * size];
        for span in &coverage.spans {
            for tile in span.start..span.end {
                let mask = coverage.mask(span, tile).unwrap_or(&[255; SIDE * SIDE]);
                for (i, value) in mask.iter().enumerate() {
                    let x = usize::from(tile) * SIDE + i % SIDE;
                    covered[(usize::from(span.row) * SIDE + i / SIDE) * size + x] = *value;
                }
            }
        }
        covered
    }

    fn at(covered: &[u8], x: usize, y: usize) -> u8 {
        covered[y * usize::from(SIZE) + x]
    }

    #[test]
    fn a_pixel_counts_as_much_as_is_inside() {
        let covered = covered(&[(2.5, 1.0), (30.0, 1.0), (30.0, 20.25), (2.5, 20.25)]);
        assert_eq!(
            [1, 2, 3, 29, 30].map(|x| at(&covered, x, 9)),
            [0, 128, 255, 255, 0]
        );
        assert_eq!(
            [0, 1, 19, 20, 21].map(|y| at(&covered, 9, y)),
            [0, 255, 255, 64, 0]
        );
        assert_eq!(at(&covered, 2, 20), 32);
    }

    #[test]
    fn slanted_edges_cover_their_exact_area() {
        for corner in [(50.0, 60.0), (13.3, 41.7), (61.9, 3.1)] {
            let covered = covered(&[(3.0, 5.0), (40.5, 9.25), corner]);
            let sum: f64 = covered.iter().map(|c| f64::from(*c) / 255.0).sum();
            let (x, y) = (f64::from(corner.0) - 3.0, f64::from(corner.1) - 5.0);
            let area = (37.5 * y - 4.25 * x).abs() / 2.0;
            assert!((sum - area).abs() < 0.2, "{sum}, not {area}");
        }
    }

    #[test]
    fn a_shape_that_goes_on_outside_fills_the_picture() {
        let all = covered(&[(-9.0, -50.0), (90.0, -7.0), (99.0, 90.0), (-70.0, 70.0)]);
        assert!(all.iter().all(|covered| *covered == 255));
        let right = covered(&[(-30.0, 32.0), (32.0, -30.0), (90.0, 32.0), (32.0, 90.0)]);
        assert_eq!(
            [at(&right, 0, 0), at(&right, 1, 0), at(&right, 0, 32)],
            [0, 128, 255]
        );
        let outside = covered(&[(-30.0, 2.0), (-3.0, 30.0), (-20.0, 60.0)]);
        assert!(outside.iter().all(|covered| *covered == 0));
    }

    /// The close line at the left just about crosses from one tile to the next. Its sum must not
    /// reach the pixels after the solid ones.
    #[test]
    fn a_line_along_the_edge_of_a_tile_changes_nothing_far_away() {
        let covered = covered(&[
            (60.0, 36.0),
            (41.75, 66.125),
            (19.999_992, -7.75),
            (20.000_004, 81.5),
        ]);
        for y in 48..52 {
            assert_eq!([at(&covered, 34, y), at(&covered, 38, y)], [255, 0]);
        }
    }

    #[test]
    fn two_shapes_have_their_common_pixels_in_common() {
        let rect = |x0, y0, x1, y1| Coverage::of_rect(Bounds { x0, y0, x1, y1 });
        let common = spread(&rect(3, 2, 40, 33).intersect(&rect(17, 0, 63, 30)));
        let expected = spread(&rect(17, 2, 40, 30));
        assert_eq!(common, expected);
        let apart = rect(0, 0, 10, 10).intersect(&rect(20, 0, 30, 10));
        assert!(spread(&apart).iter().all(|covered| *covered == 0));
    }
}
