//! The small panel under "save" in the strip, over whatever is shown: a name to save the sound
//! under, and a way to delete the current preset.

use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect};
use crate::preset_field;
use crate::presets::{Deletion, SavePanel};
use crate::sheet::TILE_TEXT;
use crate::switch::HEADER;
use crate::text_field::BASELINE;
use crate::theme::{LABEL, ON_ACCENT, PANEL, TEXT};
use crate::view::View;

pub(crate) const AREA: Rect = Rect::new(506.0, 52.0, 798.0, 130.0);

const LEFT: f64 = 518.0;
const NAME: Rect = Rect::new(LEFT, 88.0, 700.0, 118.0);
/// Wide enough for both of its words, so that nothing moves while a name is typed.
const SAVE: Rect = Rect::new(710.0, 88.0, 786.0, 118.0);
const DELETE: Rect = Rect::new(710.0, 56.0, 786.0, 84.0);

/// What the user can press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelPart {
    /// The field to type a name in.
    Name,
    Save,
    Delete,
    /// Between the others.
    Nothing,
}

/// `None` is outside of the panel.
pub(crate) fn part_at(at: Point) -> Option<PanelPart> {
    let parts = [
        (NAME, PanelPart::Name),
        (SAVE, PanelPart::Save),
        (DELETE, PanelPart::Delete),
        (AREA, PanelPart::Nothing),
    ];
    let mut parts = parts.into_iter();
    parts
        .find(|(area, _)| area.contains(at))
        .map(|(_, part)| part)
}

pub(crate) fn draw_save_panel(canvas: &mut Canvas, view: &View, panel: &SavePanel) {
    let accent = view.accent.colour();
    // The frame sets it apart from the panel of the same grey that it lies on.
    canvas.fill_rect(AREA, LABEL);
    canvas.fill_rect(AREA.inset(-1.0), PANEL);

    let baseline = DELETE.center().y + BASELINE;
    let (title, colour) = match panel.problem {
        Some(problem) => (problem.text(), TEXT),
        None => ("name", LABEL),
    };
    canvas.text(title, (LEFT, baseline), Align::Left, HEADER, colour);

    let deletion = match panel.deletion {
        Deletion::Impossible => None,
        Deletion::Offered => Some(("delete", LABEL)),
        Deletion::Sure => Some(("sure?", TEXT)),
    };
    if let Some((word, colour)) = deletion {
        let at = (DELETE.center().x, baseline);
        canvas.text(word, at, Align::Centre, HEADER, colour);
    }

    preset_field::draw(canvas, NAME, &panel.name, "", accent);

    canvas.fill_rect(SAVE, accent);
    let word = if panel.replaces { "replace" } else { "save" };
    let at = (SAVE.center().x, SAVE.center().y + BASELINE);
    canvas.text(word, at, Align::Centre, TILE_TEXT, ON_ACCENT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::embedded_fonts;
    use crate::presets::PresetProblem;

    #[test]
    fn every_text_fits_its_place() {
        let fonts = embedded_fonts();
        for problem in PresetProblem::ALL {
            let width = fonts.width(problem.text(), HEADER);
            assert!(LEFT + width < DELETE.x0 - 8.0, "{problem:?}: {width}");
        }
        for (text, style, area) in [
            ("delete", HEADER, DELETE),
            ("sure?", HEADER, DELETE),
            ("save", TILE_TEXT, SAVE),
            ("replace", TILE_TEXT, SAVE),
        ] {
            assert!(fonts.width(text, style) < area.width() - 8.0, "{text}");
        }
    }
}
