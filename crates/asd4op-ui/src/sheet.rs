//! A sheet of tiles that takes the large panel's place, to pick one thing from.

use crate::canvas::Canvas;
use crate::faces::MEDIUM;
use crate::geometry::{Point, Rect, Size, Vec2};
use crate::layout::{PANEL_RADIUS, display_panel};
use crate::text::Style;
use crate::theme::{Colour, LINE, ON_ACCENT, PANEL, TEXT};
use crate::view::View;

pub(crate) const TILE_TEXT: Style = Style::new(MEDIUM, 14.0);

/// Tiles in rows from the top left. The last row may have room left over.
pub(crate) struct Sheet {
    panel: Rect,
    /// The part of the panel that the tiles share.
    grid: Rect,
    tiles: usize,
    columns: usize,
    rows: usize,
}

impl Sheet {
    /// Fills the panel with as many rows as it takes.
    pub(crate) fn new(view: &View, tiles: usize, columns: usize) -> Self {
        let rows = tiles.div_ceil(columns);
        Self::in_grid(view, display_panel(view), tiles, columns, rows)
    }

    /// Leaves the rest of the panel free for something else.
    pub(crate) fn in_grid(
        view: &View,
        grid: Rect,
        tiles: usize,
        columns: usize,
        rows: usize,
    ) -> Self {
        Self {
            panel: display_panel(view),
            grid,
            tiles,
            columns,
            rows,
        }
    }

    pub(crate) fn grid(&self) -> Rect {
        self.grid
    }

    fn tile(&self, index: usize) -> Rect {
        let size = Size::new(
            self.grid.width() / self.columns as f64,
            self.grid.height() / self.rows as f64,
        );
        let column = (index % self.columns) as f64;
        let row = (index / self.columns) as f64;
        let origin = self.grid.origin() + Vec2::new(column * size.width, row * size.height);
        Rect::from_origin_size(origin, size)
    }

    pub(crate) fn columns(&self) -> usize {
        self.columns
    }

    /// The places of the tiles.
    pub(crate) fn tiles(&self) -> impl Iterator<Item = Rect> {
        (0..self.tiles).map(|index| self.tile(index))
    }

    /// The tile at a point.
    pub(crate) fn tile_at(&self, at: Point) -> Option<usize> {
        (0..self.tiles).find(|index| self.tile(*index).contains(at))
    }

    /// `draw_tile` gets each tile's place and the colour to draw in.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas,
        view: &View,
        chosen: Option<usize>,
        draw_tile: impl Fn(&mut Canvas, usize, Rect, Colour),
    ) {
        let (panel, grid) = (self.panel, self.grid);
        let outline = panel.to_rounded_rect(PANEL_RADIUS);
        canvas.fill(outline, PANEL);
        canvas.begin_clip(outline);
        for index in 0..self.tiles {
            let tile = self.tile(index);
            let ink = if Some(index) == chosen {
                canvas.fill_rect(tile, view.accent.colour());
                ON_ACCENT
            } else {
                TEXT
            };
            draw_tile(canvas, index, tile, ink);
        }
        if grid.y0 > panel.y0 {
            canvas.horizontal(grid.x0, grid.x1, grid.y0, 1.0, LINE);
        }
        for column in 1..self.columns {
            let x = self.tile(column).x0;
            canvas.vertical(x, grid.y0, grid.y1, 1.0, LINE);
        }
        for row in 1..self.rows {
            let y = self.tile(row * self.columns).y0;
            canvas.horizontal(panel.x0, panel.x1, y, 1.0, LINE);
        }
        canvas.end_clip();
    }
}
