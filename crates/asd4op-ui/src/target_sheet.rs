//! The sheet of targets to pick from, for whatever modulates.

use crate::canvas::{Align, Canvas};
use crate::geometry::Point;
use crate::page::Page;
use crate::sheet::{Sheet, TILE_TEXT};
use crate::view::{Display, View};
use asd4op_engine::Target;

/// With five, the pitches of all operators and of each stand in one row, their levels in the
/// next, and their ratios in the one after it.
const COLUMNS: usize = 5;

/// The ratios have later numbers than what else an operator has.
const RATIOS: [Target; 4] = [
    Target::RatioA,
    Target::RatioB,
    Target::RatioC,
    Target::RatioD,
];

/// The targets on offer, in the order of the tiles.
fn targets(display: Display) -> Vec<Target> {
    // The LFO's own rate and amount are for other sources.
    let offered = |target: &Target| {
        display != Display::Page(Page::Lfo)
            || !matches!(target, Target::LfoRate | Target::LfoAmount)
    };
    let mut targets: Vec<Target> = Target::working().filter(offered).collect();
    // `None` comes first, and would push the others out of their rows.
    targets.rotate_left(1);
    targets.retain(|target| !RATIOS.contains(target));
    targets.splice(2 * COLUMNS..2 * COLUMNS, RATIOS);
    targets
}

pub(crate) fn sheet(view: &View) -> Sheet {
    Sheet::new(view, targets(view.display).len(), COLUMNS)
}

/// The target whose tile is at a point.
pub(crate) fn target_at(at: Point, view: &View) -> Option<Target> {
    let targets = targets(view.display);
    let index = sheet(view).tile_at(at)?;
    Some(targets[index])
}

pub(crate) fn draw_targets(canvas: &mut Canvas, view: &View, chosen: Target) {
    let targets = targets(view.display);
    let chosen = targets.iter().position(|target| *target == chosen);
    let sheet = sheet(view);
    sheet.draw(canvas, view, chosen, |canvas, index, tile, ink| {
        let middle = tile.center();
        let at = (middle.x, middle.y + 5.0);
        canvas.text(targets[index].name(), at, Align::Centre, TILE_TEXT, ink);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use crate::layout::DISPLAY_WIDTH;

    #[test]
    fn every_name_fits_its_tile() {
        let fonts = embedded_fonts();
        let room = DISPLAY_WIDTH / COLUMNS as f64 - 16.0;
        for number in 0..Target::COUNT as u8 {
            let name = Target::from_number(number).name();
            let width = fonts.width(name, TILE_TEXT);
            assert!(width < room, "{name}: {width} of {room}");
        }
    }

    #[test]
    fn pitches_levels_and_ratios_stand_in_rows_of_their_own() {
        for display in [Display::Envelope, Display::Page(Page::Lfo)] {
            let targets = targets(display);
            assert_eq!(targets[0], Target::Pitch);
            assert_eq!(targets[COLUMNS], Target::LevelA);
            assert_eq!(targets[2 * COLUMNS], Target::RatioA);
            assert_eq!(targets.last(), Some(&Target::None));
        }
    }

    #[test]
    fn every_target_that_works_is_offered_but_the_lfo_not_to_itself() {
        let all = targets(Display::Page(Page::Main));
        assert_eq!(all.len(), Target::working().count());
        let of_the_lfo = targets(Display::Page(Page::Lfo));
        let left_out: Vec<Target> = all
            .into_iter()
            .filter(|target| !of_the_lfo.contains(target))
            .collect();
        assert_eq!(left_out, [Target::LfoRate, Target::LfoAmount]);
    }
}
