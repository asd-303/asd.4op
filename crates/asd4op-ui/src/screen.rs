//! The picture of the screen, and drawing all of it or one part.

use crate::canvas::{Canvas, Tools};
use crate::faces::embedded_fonts;
use crate::geometry::{Rect, Size, Vec2};
use crate::layout::{
    DIVIDER_Y, HEIGHT, KEYBOARD_HEIGHT, Part, WIDTH, area, display_panel, has_upper_row, parts,
};
use crate::picture::Picture;
use crate::text::Fonts;
use crate::theme::{BACKGROUND, LINE, PANEL};
use crate::upright::{Piece, UPRIGHT_HEIGHT, UPRIGHT_WIDTH, Upright};
use crate::view::{Display, Knob, View};
use crate::{
    envelope, fm_switch, graph, knob, preset_sheet, ratio, save_panel, screen_keyboard, strip,
    target_field, target_sheet, wave,
};

/// Scales outside this range are clamped into it. The upper end keeps a picture under
/// 160 MB; both are far from any size that is of use.
const SCALES: std::ops::RangeInclusive<f64> = 0.25..=8.0;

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
    fn around(area: Rect, scale: f64, size: Size) -> Self {
        let pixels = area.scale_from_origin(scale).expand();
        let (x, y) = (pixels.x0 as u16, pixels.y0 as u16);
        Self {
            x,
            y,
            width: (pixels.x1 as u16).min(length(size.width, scale)) - x,
            height: (pixels.y1 as u16).min(length(size.height, scale)) - y,
        }
    }
}

fn length(logical: f64, scale: f64) -> u16 {
    (logical * scale).round() as u16
}

pub struct Screen {
    scale: f64,
    /// In logical pixels.
    height: f64,
    fonts: Fonts,
    tools: Tools,
    picture: Picture,
}

impl Screen {
    /// A blank screen without the keyboard. `scale` 1.0 is 960 by 560 pixels.
    pub fn new(scale: f64) -> Self {
        Self::of_size(scale, WIDTH, HEIGHT)
    }

    /// A blank screen with room for the keyboard: 960 by 640 pixels at `scale` 1.0.
    pub fn with_keyboard(scale: f64) -> Self {
        Self::of_size(scale, WIDTH, HEIGHT + KEYBOARD_HEIGHT)
    }

    /// A blank upright screen: [`UPRIGHT_WIDTH`] by [`UPRIGHT_HEIGHT`] pixels at `scale` 1.0.
    pub fn upright(scale: f64) -> Self {
        Self::of_size(scale, UPRIGHT_WIDTH, UPRIGHT_HEIGHT)
    }

    fn of_size(scale: f64, width: f64, height: f64) -> Self {
        let scale = if scale.is_nan() { 1.0 } else { scale };
        let scale = scale.clamp(*SCALES.start(), *SCALES.end());
        Self {
            scale,
            height,
            fonts: embedded_fonts(),
            tools: Tools::default(),
            picture: Picture::new(length(width, scale), length(height, scale)),
        }
    }

    pub fn width(&self) -> u16 {
        self.picture.width
    }

    pub fn height(&self) -> u16 {
        self.picture.height
    }

    /// The picture: rows from the top, four bytes per pixel (red, green, blue, and an alpha
    /// that is always 255 once [`Self::draw`] has run).
    pub fn pixels(&self) -> &[u8] {
        &self.picture.pixels
    }

    /// Draws everything.
    pub fn draw(&mut self, view: &View) {
        self.draw_area(view, Rect::new(0.0, 0.0, WIDTH, self.height));
    }

    /// Draws one part again and leaves the rest of the picture as it is. Returns the pixels
    /// that may have changed, or `None` if the view does not show the part.
    ///
    /// Enough when a value has moved. When other things are to be shown than before (another
    /// operator, display or accent, the colours, or the knobs of a fixed frequency), use
    /// [`Self::draw`].
    pub fn draw_part(&mut self, view: &View, part: Part) -> Option<PixelArea> {
        let area = area(part, view)?;
        Some(self.draw_area(view, area))
    }

    /// Draws all of the upright screen.
    pub fn draw_upright(&mut self, view: &View, upright: Upright) {
        let whole = Rect::new(0.0, 0.0, UPRIGHT_WIDTH, UPRIGHT_HEIGHT);
        let pixels = PixelArea::around(whole, self.scale, Size::new(UPRIGHT_WIDTH, UPRIGHT_HEIGHT));
        let mut canvas = Canvas::new(pixels, &mut self.tools, &self.fonts, self.scale, Vec2::ZERO);
        let arrangement = upright.arrangement(view);
        canvas.fill_rect(whole, BACKGROUND);
        canvas.fill_rect(arrangement.panel, PANEL);
        upright.draw_operators(&mut canvas, view);
        canvas.finish(&mut self.picture);
        for piece in arrangement.pieces {
            // And a little more, as its edges are moved to whole pixels.
            self.draw_piece(view, piece, piece.from.inflate(2.0, 2.0));
        }
    }

    /// Draws one part again wherever the upright screen has a piece of it. Returns the pixels that may
    /// have changed.
    pub fn draw_upright_part(
        &mut self,
        view: &View,
        upright: Upright,
        part: Part,
    ) -> Vec<PixelArea> {
        let Some(area) = area(part, view) else {
            return Vec::new();
        };
        let pieces = upright.arrangement(view).pieces.into_iter();
        pieces
            .filter_map(|piece| self.draw_piece(view, piece, area))
            .collect()
    }

    /// Draws as much of an area of the screen as a piece shows.
    fn draw_piece(&mut self, view: &View, piece: Piece, area: Rect) -> Option<PixelArea> {
        let scale = piece.scale * self.scale;
        // Lines are on whole pixels of the whole screen at this scale, and so are the piece's edges.
        let corner = piece.from.scale_from_origin(scale);
        let (left, top) = (corner.x0.round(), corner.y0.round());
        let place = piece.area().scale_from_origin(self.scale);
        let place = Rect::new(
            place.x0.round(),
            place.y0.round(),
            place.x1.round().min(self.width().into()),
            place.y1.round().min(self.height().into()),
        );
        let shift = Vec2::new(place.x0 - left, place.y0 - top);
        let there = area.scale_from_origin(scale).expand();
        let there = Rect::new(
            there.x0 + shift.x,
            there.y0 + shift.y,
            there.x1 + shift.x,
            there.y1 + shift.y,
        );
        let there = there.intersect(place);
        if there.width() < 1.0 || there.height() < 1.0 {
            return None;
        }
        let pixels = PixelArea {
            x: there.x0 as u16,
            y: there.y0 as u16,
            width: there.width() as u16,
            height: there.height() as u16,
        };
        let origin = Vec2::new(there.x0 - shift.x, there.y0 - shift.y);
        let shown = Rect::new(
            origin.x,
            origin.y,
            origin.x + there.width(),
            origin.y + there.height(),
        );
        self.draw_pixels(
            view,
            shown.scale_from_origin(1.0 / scale),
            pixels,
            scale,
            origin,
        );
        Some(pixels)
    }

    fn draw_area(&mut self, view: &View, area: Rect) -> PixelArea {
        let pixels = PixelArea::around(area, self.scale, Size::new(WIDTH, self.height));
        let origin = Vec2::new(f64::from(pixels.x), f64::from(pixels.y));
        self.draw_pixels(view, area, pixels, self.scale, origin);
        pixels
    }

    /// Draws an area of the screen at a scale into some pixels of the picture. `origin` is the pixel of
    /// the whole screen that the first of them shows.
    fn draw_pixels(
        &mut self,
        view: &View,
        area: Rect,
        pixels: PixelArea,
        scale: f64,
        origin: Vec2,
    ) {
        let mut canvas = Canvas::new(pixels, &mut self.tools, &self.fonts, scale, origin);
        canvas.fill_rect(
            Rect::new(0.0, 0.0, WIDTH, HEIGHT + KEYBOARD_HEIGHT),
            BACKGROUND,
        );
        if has_upper_row(view) {
            let panel = display_panel(view);
            canvas.horizontal(panel.x0, panel.x1, DIVIDER_Y, 1.0, LINE);
        }
        for part in parts(view) {
            let overlaps =
                crate::area(part, view).is_some_and(|other| other.intersect(area).area() > 0.0);
            if overlaps {
                draw_part(&mut canvas, view, part);
            }
        }

        canvas.finish(&mut self.picture);
    }
}

fn draw_part(canvas: &mut Canvas, view: &View, part: Part) {
    match part {
        Part::Graph => graph::draw_graph(canvas, view),
        Part::Sections => strip::draw_sections(canvas, view),
        Part::Display => match (view.targets, view.display) {
            (Some(chosen), _) => target_sheet::draw_targets(canvas, view, chosen),
            (None, Display::Envelope) => envelope::draw_envelopes(canvas, view),
            (None, Display::Wave) => wave::draw(canvas, view),
            (None, Display::Algorithms) => graph::draw_sheet(canvas, view),
            (None, Display::Presets) => preset_sheet::draw_presets(canvas, view),
            (None, Display::Page(page)) => (page.content().draw)(canvas, view),
        },
        Part::Knob(Knob::Fm) => fm_switch::draw(canvas, view),
        Part::Knob(knob) => knob::draw_knob(canvas, view, knob),
        Part::Target(mover) => target_field::draw(canvas, view, mover),
        Part::Ratio => ratio::draw(canvas, view),
        Part::SavePanel => {
            if let Some(panel) = &view.presets.saving {
                save_panel::draw_save_panel(canvas, view, panel);
            }
        }
        Part::Keyboard => screen_keyboard::draw(canvas, view),
        Part::Strip => strip::draw_strip(canvas, view),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Page;
    use crate::range::PointedKnob;
    use crate::screen_keyboard::{KeyboardView, Played};
    use crate::view::{Copying, Readout, Readouts, Typing};
    use crate::{Accent, Deletion, Rect, SavePanel};
    use crate::{PresetCategory, PresetField, PresetSheet, PresetView, SheetContent};
    use asd4op_engine::params::matrix_amount;
    use asd4op_engine::reach::Mover;
    use asd4op_engine::wave::MAX_PARTIALS;
    use asd4op_engine::{
        FilterPatch, LfoShape, Matrix, MatrixSource, NUM_ALGORITHMS, NUM_OPS, Patch, PitchEnvelope,
        ROUTES, Route, Shape, Target,
    };

    const TEST_SCALES: [f64; 3] = [1.0, 1.37, 2.0];

    fn view(display: Display, algorithm: u8, colours_open: bool) -> View {
        let mut patch = Patch {
            algorithm,
            ..Patch::default()
        };
        patch.pitch_envelope.amount = 60.0;
        patch.filter = FilterPatch {
            on: true,
            resonance: 1.0,
            envelope: 1.0,
            ..FilterPatch::default()
        };
        for op in &mut patch.ops {
            // Everything as large as it gets.
            op.level = 1.0;
            op.feedback = 1.0;
            (op.fine, op.ratio) = (1.998, 28.888);
            op.env.sustain = 1.0;
            op.env.decay_s = 20.0;
            op.env.release_s = 20.0;
        }
        patch.matrix = Matrix(
            [[Route {
                target: Target::PitchEnvelopeAmount,
                amount: 1.0,
            }; ROUTES]; MatrixSource::COUNT],
        );
        // The longest way for the line of the page.
        patch.lfo.shape = LfoShape::Square;
        patch.lfo.amount = 1.0;
        patch.lfo.target = Target::PitchEnvelopeAmount;
        let mut view = View {
            patch,
            // Every bar as high as it gets.
            drawn: [[1.0; MAX_PARTIALS]; NUM_OPS],
            phases: [[0.0; MAX_PARTIALS]; NUM_OPS],
            bar: None,
            step: None,
            point: Vec::new(),
            copying: None,
            pointed: None,
            selected: 1,
            display,
            targets: None,
            choosing: None,
            colours_open,
            version: "10.20.30",
            shows_address: colours_open,
            accent: Accent::default(),
            readouts: Readouts::default(),
            presets: PresetView::default(),
            filter_envelope: false,
            keyboard: None,
        };
        for knob in all_knobs() {
            view.readouts[knob] = Readout {
                position: 1.0,
                text: "−1000.0 ms".to_string(),
            };
        }
        view
    }

    fn all_knobs() -> impl Iterator<Item = Knob> {
        use Knob::*;
        [
            Attack,
            Decay,
            Sustain,
            Release,
            Coarse,
            Fine,
            Frequency,
            Multiplier,
            Level,
            LevelByVelocity,
            LevelByKey,
            Feedback,
            Phase,
            Fm,
            Knob::VOLUME,
            Knob::VOLUME_BY_VELOCITY,
            Knob::LFO_RATE,
            Knob::LFO_SYNCED_RATE,
            Knob::LFO_STEPS,
            Knob::LFO_AMOUNT,
            Knob::LFO_AMOUNT_2,
            Knob::LFO_PHASE,
            Knob::LFO_FADE_IN,
            Knob::PITCH_AMOUNT,
            Knob::PITCH_ATTACK,
            Knob::PITCH_DECAY,
            Knob::PITCH_SUSTAIN,
            Knob::PITCH_RELEASE,
            Knob::PITCH_BY_VELOCITY,
            Knob::PITCH_BY_KEY,
            Knob::PITCH_INITIAL,
            Knob::PITCH_END,
            Knob::PITCH_TARGET,
            Knob::FILTER_ATTACK,
            Knob::FILTER_DECAY,
            Knob::FILTER_SUSTAIN,
            Knob::FILTER_RELEASE,
            Knob::FILTER_FREQUENCY,
            Knob::FILTER_RESONANCE,
            Knob::FILTER_DRIVE,
            Knob::FILTER_SATURATION,
            Knob::FILTER_ENVELOPE,
            Knob::FILTER_BY_VELOCITY,
            Knob::FILTER_BY_KEY,
            Knob::ENVELOPE_TIME,
            ByVelocity,
            ByKey,
        ]
        .into_iter()
        .chain(amounts())
    }

    /// The sliders of the matrix page.
    fn amounts() -> impl Iterator<Item = Knob> {
        let slots = MatrixSource::ALL.into_iter();
        slots.flat_map(|source| {
            let name = "amount";
            (0..ROUTES).map(move |route| Knob::OfPage {
                param: matrix_amount(source, route),
                name,
            })
        })
    }

    /// Every arrangement of the screen: algorithms, displays, fixed frequency, colours.
    fn views() -> Vec<View> {
        let mut views = Vec::new();
        for algorithm in 1..=NUM_ALGORITHMS as u8 {
            views.push(view(Display::Envelope, algorithm, false));
        }
        let pages = Page::ALL.iter().copied().map(Display::Page);
        for display in pages.clone().chain([Display::Algorithms]) {
            views.push(view(display, 1, false));
        }
        for display in pages.chain([Display::Envelope]) {
            let mut targets = view(display, 1, false);
            targets.targets = Some(Target::Volume);
            views.push(targets);
        }
        let wide = "W".repeat(60);
        for names in [vec![], vec![wide.clone(); 1], vec![wide.clone(); 12]] {
            let mut presets = view(Display::Presets, 1, false);
            let field = PresetField {
                text: wide.clone(),
                typing: true,
                selected: true,
            };
            presets.presets = PresetView {
                current: Some(wide.clone()),
                changed: true,
                can_save: true,
                way_back: true,
                sheet: PresetSheet {
                    new_sound: names.len() == 1,
                    names,
                    factory: Vec::new(),
                    page: 9,
                    pages: 10,
                    content: SheetContent::Category(PresetCategory::Mine),
                    current_category: None,
                    has_own: true,
                    search: field.clone(),
                    problem: None,
                },
                saving: None,
            };
            let mut saving = presets.clone();
            saving.presets.saving = Some(SavePanel {
                name: field,
                replaces: true,
                deletion: Deletion::Offered,
                problem: None,
            });
            let mut unsaved = presets.clone();
            unsaved.display = Display::Envelope;
            let mut overview = presets.clone();
            overview.presets.sheet.content = SheetContent::Overview;
            views.extend([presets, overview, unsaved, saving]);
        }
        views.push(view(Display::Envelope, 1, true));
        let mut fixed = view(Display::Envelope, 4, false);
        for op in &mut fixed.patch.ops {
            op.fixed = true;
        }
        views.push(fixed);
        // The wave of every shape, with as many partials as there can be.
        for shape in Shape::ALL {
            let mut wave = view(Display::Wave, 1, false);
            for op in &mut wave.patch.ops {
                op.wave.shape = shape;
            }
            views.push(wave);
        }
        // The selected operator's glow reaches further out than the others.
        for (algorithm, selected) in [(11, 0), (11, 3), (1, 3)] {
            let mut outermost = view(Display::Envelope, algorithm, false);
            outermost.selected = selected;
            views.push(outermost);
        }
        // An operator is copied, with the pointer on another one or far outside of the graph.
        for (to, at) in [
            (Some(3), (216.0, 190.0)),
            (None, (-500.0, 900.0)),
            (None, (900.0, -9.0)),
        ] {
            let mut copying = view(Display::Envelope, 4, false);
            let at = at.into();
            copying.copying = Some(Copying { from: 0, to, at });
            views.push(copying);
        }
        // Every source moves the pitch envelope's amount, and the pointer is on one end of it.
        for mover in [
            None,
            Some(Mover::Lfo),
            Some(Mover::Matrix(MatrixSource::Aftertouch, 1)),
        ] {
            for dragged in [false, true] {
                let mut range = view(Display::Page(Page::Pitch), 1, false);
                range.readouts[Knob::PITCH_AMOUNT].position = 0.5;
                range.pointed = Some(PointedKnob {
                    knob: Knob::PITCH_AMOUNT,
                    mover,
                    dragged,
                });
                views.push(range);
            }
        }
        // Envelopes at their highest and with the slider of their loop.
        let mut looping = view(Display::Envelope, 1, false);
        for op in &mut looping.patch.ops {
            op.env_shape.initial = 1.0;
            op.env_shape.peak = 1.0;
            op.env_shape.end = 1.0;
            op.env_shape.looping = asd4op_engine::Looping::Synced(16.0);
        }
        let mut filter = view(Display::Page(Page::Filter), 1, false);
        filter.filter_envelope = true;
        filter.patch.filter.env_shape = looping.patch.ops[0].env_shape;
        filter.patch.filter.env = looping.patch.ops[0].env;
        let mut pitch = view(Display::Page(Page::Pitch), 1, false);
        pitch.patch.pitch_envelope = PitchEnvelope {
            initial: 96.0,
            sustain: 96.0,
            end: 96.0,
            release_s: 20.0,
            looping: asd4op_engine::Looping::Beats(16.0),
            ..pitch.patch.pitch_envelope
        };
        views.extend([looping, filter, pitch]);
        // The keyboard with every key down, and the wheels at both ends.
        for (lowest, end) in [(0, -1.0), (36, 0.0), (72, 1.0)] {
            let mut playing = view(Display::Envelope, 1, false);
            playing.keyboard = Some(KeyboardView {
                lowest,
                played: Played {
                    keys: u128::MAX,
                    bend: end,
                    mod_wheel: end.max(0.0),
                },
            });
            views.push(playing);
        }
        views
    }

    fn height_of(view: &View) -> f64 {
        match view.keyboard {
            Some(_) => HEIGHT + KEYBOARD_HEIGHT,
            None => HEIGHT,
        }
    }

    /// Draws one part alone, with room around the screen, and checks where it left marks.
    fn assert_stays_inside(view: &View, part: Part, scale: f64) {
        const ROOM: u16 = 50;
        let allowed = PixelArea::around(
            area(part, view).unwrap(),
            scale,
            Size::new(WIDTH, height_of(view)),
        );
        let width = length(WIDTH, scale) + 2 * ROOM;
        let height = length(height_of(view), scale) + 2 * ROOM;
        let mut picture = Picture::new(width, height);
        let whole = PixelArea {
            x: 0,
            y: 0,
            width,
            height,
        };
        let origin = Vec2::new(-f64::from(ROOM), -f64::from(ROOM));
        let (mut tools, fonts) = (Tools::default(), embedded_fonts());
        let mut canvas = Canvas::new(whole, &mut tools, &fonts, scale, origin);
        draw_part(&mut canvas, view, part);
        canvas.finish(&mut picture);

        let across = allowed.x + ROOM..allowed.x + ROOM + allowed.width;
        let down = allowed.y + ROOM..allowed.y + ROOM + allowed.height;
        let mut marks = 0;
        for (i, pixel) in picture.pixels.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] > 0 {
                let x = (i % usize::from(width)) as u16;
                let y = (i / usize::from(width)) as u16;
                marks += 1;
                assert!(
                    across.contains(&x) && down.contains(&y),
                    "{part:?} at {scale} leaves its area at {x}, {y}"
                );
            }
        }
        assert!(marks > 0, "{part:?} is empty");
    }

    #[test]
    fn every_part_stays_inside_its_area_at_any_scale() {
        for (i, view) in views().iter().enumerate() {
            // One scale per algorithm is enough: only the graph differs between them.
            let scales = match view.display {
                Display::Envelope if i > 0 && !view.colours_open => &TEST_SCALES[i % 3..][..1],
                _ => &TEST_SCALES[..],
            };
            for scale in scales {
                for part in parts(view) {
                    assert_stays_inside(view, part, *scale);
                }
            }
        }
    }

    #[test]
    fn a_text_being_typed_stays_inside_its_knobs_area() {
        for text in ["", "4.3 ms", "WWWWWWWWWWWWWWWWWWWWWWWW"] {
            for selected in [false, true] {
                let mut view = view(Display::Envelope, 1, false);
                let text = text.to_string();
                view.readouts.typing = Some(Typing {
                    knob: Knob::Attack,
                    text,
                    selected,
                });
                for scale in TEST_SCALES {
                    assert_stays_inside(&view, Part::Knob(Knob::Attack), scale);
                }
            }
        }
    }

    #[test]
    fn parts_do_not_overlap_or_leave_the_window_at_any_scale() {
        for view in views() {
            for scale in [0.25, 0.5, 1.0, 1.25, 1.37, 1.5, 2.0, 3.0, 8.0] {
                let areas: Vec<(Part, Rect)> = parts(&view)
                    .map(|part| {
                        let part_area = area(part, &view).unwrap();
                        let pixels =
                            PixelArea::around(part_area, scale, Size::new(WIDTH, height_of(&view)));
                        let (x, y) = (f64::from(pixels.x), f64::from(pixels.y));
                        let (right, bottom) =
                            (x + f64::from(pixels.width), y + f64::from(pixels.height));
                        assert!(right <= f64::from(length(WIDTH, scale)));
                        assert!(bottom <= f64::from(length(height_of(&view), scale)));
                        (part, Rect::new(x, y, right, bottom))
                    })
                    .collect();
                for (i, (part, area)) in areas.iter().enumerate() {
                    for (other, other_area) in &areas[i + 1..] {
                        // The choice of colours and the panel to save lie over the top of the
                        // others on purpose, and the ratio between the dials of its two knobs.
                        let is_over = view.colours_open && *other == Part::Strip
                            || [Part::Ratio, Part::SavePanel].contains(other);
                        if is_over {
                            continue;
                        }
                        let shared = area.intersect(*other_area).area();
                        assert!(shared <= 0.0, "{part:?} and {other:?} at {scale}");
                    }
                }
            }
        }
    }
}
