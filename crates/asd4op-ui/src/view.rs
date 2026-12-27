//! What the screen shows, as plain values.

use crate::envelope::{self, Owner};
use crate::geometry::Point;
use crate::page::{Page, Slider};
use crate::presets::PresetView;
use crate::range::PointedKnob;
use crate::screen_keyboard::KeyboardView;
use crate::theme::{Accent, Colour, LABEL};
use asd4op_engine::algorithm::algorithm;
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::params::{
    self, ENV_BASE, FILTER_ENV, GAIN, OP_BASE, OP_EXTRA_BASE, OP_FEEDBACK, OP_FM, OP_LEVEL_BY_KEY,
    OP_LEVEL_BY_VELOCITY, OP_SYNC, OP_WAVE_BASE,
};
use asd4op_engine::reach::Mover;
use asd4op_engine::{Algorithm, Levels, NUM_OPS, Patch, Phases, Shape, Target};
use std::ops::{Index, IndexMut};

/// Everything the screen needs to know to draw itself.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub patch: Patch,
    /// The levels of each operator's drawn wave, which are part of the sound but no parameters.
    pub drawn: [Levels; NUM_OPS],
    /// The phases of their partials.
    pub phases: [Phases; NUM_OPS],
    /// On the bars of the selected operator's drawn wave.
    pub bar: Option<PointedBar>,
    /// The step of the LFO whose bar the pointer is on or draws, from 0.
    pub step: Option<usize>,
    /// What the point of an envelope that the pointer is on or drags is set to: names and values.
    pub point: Vec<(&'static str, String)>,
    /// The operator that is dragged onto another, to copy it.
    pub copying: Option<Copying>,
    /// The knob the pointer is on, if a source moves it.
    pub pointed: Option<PointedKnob>,
    /// The operator whose envelope, switches and knobs are shown, 0..[`NUM_OPS`].
    pub selected: usize,
    pub display: Display,
    /// The sheet of targets lies over the display, with this one chosen.
    pub targets: Option<Target>,
    /// The id of the parameter that the sheet is open for.
    pub choosing: Option<usize>,
    /// The logo has turned into the choice of accent colours.
    pub colours_open: bool,
    /// The version that stands under the open colours.
    pub version: &'static str,
    /// The address of the downloads stands there in place of the link, for the user to type.
    pub shows_address: bool,
    pub accent: Accent,
    pub readouts: Readouts,
    pub presets: PresetView,
    /// The filter page shows the filter's envelope instead of its response.
    pub filter_envelope: bool,
    /// The keyboard along the bottom, while it is shown.
    pub keyboard: Option<KeyboardView>,
}

impl View {
    pub(crate) fn operator(&self) -> usize {
        self.selected.min(NUM_OPS - 1)
    }

    pub(crate) fn algorithm(&self) -> &'static Algorithm {
        algorithm(self.patch.algorithm)
    }

    /// The colour of a line, an arc or a bar: the accent is only for what sounds.
    pub(crate) fn ink(&self, sounds: bool) -> Colour {
        if sounds { self.accent.colour() } else { LABEL }
    }

    /// Whether the user can change a knob now.
    pub(crate) fn can_change(&self, knob: Knob) -> bool {
        self.knobs().any(|shown| shown == knob)
    }

    /// Whether a number can be typed for a knob now.
    pub(crate) fn can_type(&self, knob: Knob) -> bool {
        let typed = |slider: &Slider| slider.knob == knob && slider.number.is_some();
        self.can_change(knob) || self.sliders().iter().any(typed)
    }

    /// Whether turning a knob is heard. None is while the part of the sound that has it is off. Copies
    /// take the place of Spread's two voices, a note alone has nothing to detune or to place, an amount
    /// needs a target that leads somewhere, and what shapes a movement needs one that is heard.
    pub(crate) fn is_heard(&self, knob: Knob) -> bool {
        let patch = &self.patch;
        let operator_on = patch.ops[self.operator()].on;
        let in_unison = patch.global.unison.voices > 1;
        match knob {
            Knob::SPREAD => !in_unison,
            Knob::UNISON_DETUNE | Knob::UNISON_WIDTH => in_unison,
            Knob::LFO_AMOUNT => patch.lfo.on && self.leads_somewhere(Mover::Lfo),
            Knob::LFO_AMOUNT_2 => patch.lfo.on && self.leads_somewhere(Mover::LfoSecond),
            Knob::LFO_RATE
            | Knob::LFO_SYNCED_RATE
            | Knob::LFO_PHASE
            | Knob::LFO_FADE_IN
            | Knob::LFO_STEPS => self.lfo_is_heard(),
            Knob::PITCH_ATTACK
            | Knob::PITCH_DECAY
            | Knob::PITCH_SUSTAIN
            | Knob::PITCH_RELEASE
            | Knob::PITCH_BY_VELOCITY
            | Knob::PITCH_BY_KEY
            | Knob::PITCH_INITIAL
            | Knob::PITCH_AMOUNT
            | Knob::PITCH_END
            | Knob::PITCH_TARGET => patch.pitch_envelope.on,
            Knob::FILTER_ATTACK
            | Knob::FILTER_DECAY
            | Knob::FILTER_SUSTAIN
            | Knob::FILTER_RELEASE
            | Knob::FILTER_BY_VELOCITY
            | Knob::FILTER_BY_KEY => self.filter_envelope_is_heard(),
            // Not the saturation, which works without the filter.
            Knob::FILTER_FREQUENCY
            | Knob::FILTER_RESONANCE
            | Knob::FILTER_DRIVE
            | Knob::FILTER_ENVELOPE => patch.filter.on,
            Knob::SHAPER_DRIVE | Knob::SHAPER_MIX => patch.global.shaper.on,
            Knob::OfPage { .. } => true,
            Knob::Sync => operator_on && self.can_restart(),
            _ => operator_on,
        }
    }

    /// Whether the LFO moves anything that is heard.
    fn lfo_is_heard(&self) -> bool {
        let heard = Heard::of(&self.patch);
        [Mover::Lfo, Mover::LfoSecond]
            .into_iter()
            .any(|mover| heard.moves(mover))
    }

    /// Whether the filter's envelope moves the filter. No source can move its amount.
    pub(crate) fn filter_envelope_is_heard(&self) -> bool {
        let filter = &self.patch.filter;
        filter.on && filter.envelope != 0.0
    }

    /// Whether the selected operator modulates another one in the chosen algorithm.
    fn modulates(&self) -> bool {
        let own = 1 << self.operator();
        self.algorithm().mods.iter().any(|mods| mods & own != 0)
    }

    /// Whether the selected operator has a wave to restart, and if one is chosen to do that, whether it
    /// is on.
    fn can_restart(&self) -> bool {
        let x = self.operator();
        let leader = self.patch.leaders()[x];
        let is_off = |leader: usize| self.patch.ops.get(leader).is_some_and(|op| !op.on);
        let op = &self.patch.ops[x];
        op.wave.shape != Shape::Noise && (leader.is_some() || !op.sync.is_some_and(is_off))
    }

    /// Whether some amount of a source is heard in the target it is set to.
    fn leads_somewhere(&self, mover: Mover) -> bool {
        let has_target = mover.route(&self.patch).target != Target::None;
        let obstacle = Heard::of(&self.patch).obstacle(mover);
        // These two go away with another amount.
        let is_free = matches!(
            obstacle,
            None | Some(Obstacle::AtLimit | Obstacle::TooLittle)
        );
        has_target && is_free
    }

    /// The sources whose targets are set above the divider, from left to right.
    pub(crate) fn target_fields(&self) -> &'static [Mover] {
        match self.display {
            Display::Page(page) => page.content().targets,
            _ => &[],
        }
    }

    /// The switches in the large panel whose value it shows as text, too.
    pub(crate) fn switches(&self) -> &'static [Knob] {
        match self.display {
            Display::Page(page) => page.content().switches,
            _ => &[],
        }
    }

    /// The knobs in the large panel.
    pub(crate) fn sliders(&self) -> Vec<Slider> {
        match (self.targets, self.display) {
            (None, Display::Page(page)) => (page.content().sliders)(self),
            (None, Display::Envelope) => envelope::sliders(self, Owner::Operator(self.operator())),
            _ => Vec::new(),
        }
    }

    /// The knobs on the screen, from left to right: the upper row and the lower one. The upper
    /// row may be empty, and then the large panel takes its room.
    pub(crate) fn knob_rows(&self) -> [&'static [Knob]; 2] {
        use Knob::*;
        const ENVELOPE: &[Knob] = &[Attack, Decay, Sustain, Release, ByVelocity, ByKey];
        let op = &self.patch.ops[self.operator()];
        let operator: &[Knob] = if op.fixed {
            &[
                Frequency,
                Multiplier,
                Feedback,
                Level,
                LevelByVelocity,
                LevelByKey,
            ]
        } else {
            &[Coarse, Fine, Feedback, Level, LevelByVelocity, LevelByKey]
        };
        match self.display {
            Display::Page(page) => (page.content().knob_rows)(self),
            Display::Envelope | Display::Algorithms | Display::Presets => [ENVELOPE, operator],
            Display::Wave => {
                // No operator can restart the last one.
                let has_leader = self.operator() + 1 < NUM_OPS;
                let wave: &[Knob] = match (op.wave.shape, has_leader) {
                    (Shape::Saw | Shape::Square | Shape::Triangle, true) => {
                        &[Harmonics, Phase, Sync, Fm]
                    }
                    (Shape::Saw | Shape::Square | Shape::Triangle, false) => {
                        &[Harmonics, Phase, Fm]
                    }
                    (Shape::Drawn, true) => &[Partials, Series, Phase, Sync, Fm],
                    (Shape::Drawn, false) => &[Partials, Series, Phase, Fm],
                    (Shape::Sine | Shape::Noise, true) => &[Phase, Sync, Fm],
                    (Shape::Sine | Shape::Noise, false) => &[Phase, Fm],
                };
                let shown = wave.len() - usize::from(!self.modulates());
                [&wave[..shown], operator]
            }
        }
    }

    /// The knobs on the screen, from left to right and top to bottom.
    pub(crate) fn knobs(&self) -> impl Iterator<Item = Knob> + use<> {
        self.knob_rows().into_iter().flatten().copied()
    }
}

/// What the large panel on the right shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    /// The envelopes of all operators, with the selected one on top.
    #[default]
    Envelope,
    /// The sheet of algorithms to pick from.
    Algorithms,
    /// The sheet of presets.
    Presets,
    /// A page of its own. No operator is selected here.
    Page(Page),
    /// The wave of the selected operator, and its shape to choose.
    Wave,
}

/// The part of the screen's state that is worth coming back to later.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// 0..[`NUM_OPS`].
    pub operator: usize,
    /// The page that is shown, or `None` for the operator's envelope or wave.
    pub page: Option<Page>,
    /// Without a page: the operator's wave is shown rather than its envelope.
    pub wave: bool,
}

/// The bar of a drawn wave's partial that the pointer is on, or whose level is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointedBar {
    /// From 0 for the first partial.
    pub place: usize,
    /// Its level, as exact as the screen sets it, for example "62.4 %".
    pub value: String,
    /// The level being typed in its place.
    pub typing: Option<TextField>,
}

/// An operator on its way to another one, which will take its settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Copying {
    pub from: usize,
    /// The one the pointer is on.
    pub to: Option<usize>,
    /// Where the pointer is.
    pub at: Point,
}

/// A text that is being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextField {
    pub text: String,
    /// All of the text is selected, so the next letter replaces it.
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Attack,
    Decay,
    Sustain,
    Release,
    Coarse,
    Fine,
    /// Takes the place of `Coarse` when the operator's frequency is fixed.
    Frequency,
    /// Takes the place of `Fine` when the operator's frequency is fixed.
    Multiplier,
    Level,
    /// How much the velocity lowers the operator's level.
    LevelByVelocity,
    /// How much the key raises or lowers the operator's level.
    LevelByKey,
    Feedback,
    Phase,
    /// Which operator starts the wave of this one again in each of its cycles.
    Sync,
    /// How the operator acts on those it modulates. A switch rather than a knob.
    Fm,
    /// How much the velocity makes the envelope's times shorter or longer.
    ByVelocity,
    /// How much the key makes the envelope's times shorter or longer.
    ByKey,
    /// How many partials a saw, square or triangle has.
    Harmonics,
    /// How many partials of a drawn wave are used.
    Partials,
    /// Whether all partials of a drawn wave are used, or the odd or the even ones.
    Series,
    /// A knob of a page, whose parameter does not depend on the selected operator.
    OfPage {
        param: usize,
        name: &'static str,
    },
}

impl Knob {
    pub const VOLUME: Knob = Knob::OfPage {
        param: GAIN,
        name: "volume",
    };
    /// How much the velocity decides how loud a note is.
    pub const VOLUME_BY_VELOCITY: Knob = Knob::OfPage {
        param: params::VOLUME_BY_VELOCITY,
        name: "by velocity",
    };
    /// How long the pitch takes from one note to the next.
    pub const GLIDE: Knob = Knob::OfPage {
        param: params::GLIDE_TIME,
        name: "glide",
    };
    /// Brighter or darker, the whole sound.
    pub const TONE: Knob = Knob::OfPage {
        param: params::TONE,
        name: "tone",
    };
    /// Two voices for each note, detuned and apart.
    pub const SPREAD: Knob = Knob::OfPage {
        param: params::SPREAD,
        name: "spread",
    };
    pub const TRANSPOSE: Knob = Knob::OfPage {
        param: params::TRANSPOSE,
        name: "transpose",
    };
    /// How many notes sound at once.
    pub const VOICES: Knob = Knob::OfPage {
        param: params::VOICES,
        name: "voices",
    };
    pub const PAN: Knob = Knob::OfPage {
        param: params::PAN,
        name: "pan",
    };
    /// How far up the keyboard moves a note to the right.
    pub const KEY_PAN: Knob = Knob::OfPage {
        param: params::KEY_PAN,
        name: "pan by key",
    };
    /// How far each note may stand from the pan, at random.
    pub const RANDOM_PAN: Knob = Knob::OfPage {
        param: params::RANDOM_PAN,
        name: "random pan",
    };
    /// How many copies each note has.
    pub const UNISON_VOICES: Knob = Knob::OfPage {
        param: params::UNISON_VOICES,
        name: "unison",
    };
    pub const UNISON_DETUNE: Knob = Knob::OfPage {
        param: params::UNISON_DETUNE,
        name: "detune",
    };
    pub const UNISON_WIDTH: Knob = Knob::OfPage {
        param: params::UNISON_WIDTH,
        name: "width",
    };
    pub const SHAPER_DRIVE: Knob = Knob::OfPage {
        param: params::SHAPER_DRIVE,
        name: "drive",
    };
    /// How much of the shaped sound is heard.
    pub const SHAPER_MIX: Knob = Knob::OfPage {
        param: params::SHAPER_MIX,
        name: "dry/wet",
    };
    pub const LFO_RATE: Knob = Knob::OfPage {
        param: params::LFO_RATE,
        name: "rate",
    };
    /// Takes the place of `LFO_RATE` while the LFO follows the song.
    pub const LFO_SYNCED_RATE: Knob = Knob::OfPage {
        param: params::LFO_SYNCED_RATE,
        name: "rate",
    };
    /// How many steps play before the first comes again.
    pub const LFO_STEPS: Knob = Knob::OfPage {
        param: params::LFO_STEP_COUNT,
        name: "steps",
    };
    pub const LFO_AMOUNT: Knob = Knob::OfPage {
        param: params::LFO_AMOUNT,
        name: "amount",
    };
    /// How far the LFO moves its second target.
    pub const LFO_AMOUNT_2: Knob = Knob::OfPage {
        param: params::LFO_AMOUNT_2,
        name: "amount 2",
    };
    pub const LFO_PHASE: Knob = Knob::OfPage {
        param: params::LFO_PHASE,
        name: "phase",
    };
    pub const LFO_FADE_IN: Knob = Knob::OfPage {
        param: params::LFO_FADE_IN,
        name: "fade in",
    };
    pub const PITCH_AMOUNT: Knob = Knob::OfPage {
        param: params::PITCH_AMOUNT,
        name: "amount",
    };
    pub const PITCH_ATTACK: Knob = Knob::OfPage {
        param: params::PITCH_ATTACK,
        name: "attack",
    };
    pub const PITCH_DECAY: Knob = Knob::OfPage {
        param: params::PITCH_DECAY,
        name: "decay",
    };
    pub const PITCH_SUSTAIN: Knob = Knob::OfPage {
        param: params::PITCH_SUSTAIN,
        name: "sustain",
    };
    pub const PITCH_RELEASE: Knob = Knob::OfPage {
        param: params::PITCH_RELEASE,
        name: "release",
    };
    pub const PITCH_BY_VELOCITY: Knob = Knob::OfPage {
        param: params::PITCH_TIME_BY_VELOCITY,
        name: "by velocity",
    };
    pub const PITCH_BY_KEY: Knob = Knob::OfPage {
        param: params::PITCH_TIME_BY_KEY,
        name: "by key",
    };
    pub const PITCH_INITIAL: Knob = Knob::OfPage {
        param: params::PITCH_INITIAL,
        name: "initial",
    };
    pub const PITCH_END: Knob = Knob::OfPage {
        param: params::PITCH_END,
        name: "end",
    };
    pub const PITCH_TARGET: Knob = Knob::OfPage {
        param: params::PITCH_TARGET,
        name: "target",
    };
    pub const FILTER_FREQUENCY: Knob = Knob::OfPage {
        param: params::FILTER_FREQUENCY,
        name: "frequency",
    };
    pub const FILTER_RESONANCE: Knob = Knob::OfPage {
        param: params::FILTER_RESONANCE,
        name: "resonance",
    };
    pub const FILTER_DRIVE: Knob = Knob::OfPage {
        param: params::FILTER_DRIVE,
        name: "drive",
    };
    /// How much each note is bent after the filter, whether that is on or not.
    pub const FILTER_SATURATION: Knob = Knob::OfPage {
        param: params::FILTER_SATURATION,
        name: "saturation",
    };
    /// The poles of the ladder, and the curve of the saturation. Both are switches rather than knobs.
    pub const FILTER_LADDER: Knob = Knob::OfPage {
        param: params::FILTER_LADDER,
        name: "ladder",
    };
    pub const FILTER_SATURATION_CURVE: Knob = Knob::OfPage {
        param: params::FILTER_SATURATION_CURVE,
        name: "curve",
    };
    /// How far the filter's envelope moves the frequency.
    pub const FILTER_ENVELOPE: Knob = Knob::OfPage {
        param: params::FILTER_ENVELOPE,
        name: "envelope",
    };
    pub const FILTER_ATTACK: Knob = Knob::OfPage {
        param: params::FILTER_ATTACK,
        name: "attack",
    };
    pub const FILTER_DECAY: Knob = Knob::OfPage {
        param: params::FILTER_DECAY,
        name: "decay",
    };
    pub const FILTER_SUSTAIN: Knob = Knob::OfPage {
        param: params::FILTER_SUSTAIN,
        name: "sustain",
    };
    pub const FILTER_RELEASE: Knob = Knob::OfPage {
        param: params::FILTER_RELEASE,
        name: "release",
    };
    pub const FILTER_BY_VELOCITY: Knob = Knob::OfPage {
        param: ENV_BASE[FILTER_ENV] + 9,
        name: "by velocity",
    };
    pub const FILTER_BY_KEY: Knob = Knob::OfPage {
        param: ENV_BASE[FILTER_ENV] + 10,
        name: "by key",
    };
    /// Multiplies the times of every envelope.
    pub const ENVELOPE_TIME: Knob = Knob::OfPage {
        param: params::ENVELOPE_TIME,
        name: "time",
    };

    /// The id of the parameter the knob changes while `operator` is selected.
    pub(crate) fn param(self, operator: usize) -> usize {
        let (base, extra) = (OP_BASE[operator], OP_EXTRA_BASE[operator]);
        match self {
            Knob::Coarse => base,
            Knob::Fine => base + 1,
            Knob::Level => base + 2,
            Knob::Attack => base + 3,
            Knob::Decay => base + 4,
            Knob::Sustain => base + 5,
            Knob::Release => base + 6,
            Knob::Frequency => extra + 2,
            Knob::Multiplier => extra + 3,
            Knob::Phase => extra + 4,
            Knob::Sync => OP_SYNC[operator],
            Knob::Fm => OP_FM[operator],
            Knob::ByVelocity => ENV_BASE[operator] + 9,
            Knob::ByKey => ENV_BASE[operator] + 10,
            Knob::LevelByVelocity => OP_LEVEL_BY_VELOCITY[operator],
            Knob::LevelByKey => OP_LEVEL_BY_KEY[operator],
            Knob::Feedback => OP_FEEDBACK[operator],
            Knob::Harmonics => OP_WAVE_BASE[operator] + 1,
            Knob::Partials => OP_WAVE_BASE[operator] + 2,
            Knob::Series => OP_WAVE_BASE[operator] + 3,
            Knob::OfPage { param, .. } => param,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Knob::Attack => "attack",
            Knob::Decay => "decay",
            Knob::Sustain => "sustain",
            Knob::Release => "release",
            Knob::Coarse => "coarse",
            Knob::Fine => "fine",
            Knob::Frequency => "frequency",
            Knob::Multiplier => "multiplier",
            Knob::Level => "level",
            Knob::Feedback => "feedback",
            Knob::Phase => "phase",
            Knob::Sync => "sync",
            Knob::Fm => "fm",
            Knob::ByVelocity | Knob::LevelByVelocity => "by velocity",
            Knob::ByKey | Knob::LevelByKey => "by key",
            Knob::Harmonics => "harmonics",
            Knob::Partials => "partials",
            Knob::Series => "series",
            Knob::OfPage { name, .. } => name,
        }
    }
}

/// Where a knob stands and the text under it. Both come from the caller, because the
/// parameter table there decides how values map to knobs and to text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Readout {
    /// 0..=1 from the knob's left end to its right end.
    pub position: f32,
    pub text: String,
}

/// A text that is being typed in place of a knob's number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typing {
    pub knob: Knob,
    pub text: String,
    /// All of the text is selected, so the next letter replaces it.
    pub selected: bool,
}

/// The readouts of the knobs on the screen. Any other knob reads as an empty one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Readouts {
    knobs: Vec<(Knob, Readout)>,
    pub typing: Option<Typing>,
}

impl Readouts {
    pub(crate) fn typing_at(&self, knob: Knob) -> Option<&Typing> {
        self.typing.as_ref().filter(|typing| typing.knob == knob)
    }

    fn place(&self, knob: Knob) -> Option<usize> {
        self.knobs.iter().position(|(own, _)| *own == knob)
    }
}

impl Index<Knob> for Readouts {
    type Output = Readout;

    fn index(&self, knob: Knob) -> &Readout {
        static EMPTY: Readout = Readout {
            position: 0.0,
            text: String::new(),
        };
        self.place(knob)
            .map_or(&EMPTY, |place| &self.knobs[place].1)
    }
}

impl IndexMut<Knob> for Readouts {
    fn index_mut(&mut self, knob: Knob) -> &mut Readout {
        let place = self.place(knob).unwrap_or_else(|| {
            self.knobs.push((knob, Readout::default()));
            self.knobs.len() - 1
        });
        &mut self.knobs[place].1
    }
}

/// `value` limited to 0..=1. Not a number counts as 0, so no value can break the drawing.
pub(crate) fn unit(value: f32) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        f64::from(value.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use asd4op_engine::OP_B;

    #[test]
    fn the_sync_knob_is_grey_while_nothing_restarts_the_wave() {
        let new = |id: usize| params::param(id).in_new_sound();
        let mut view = Controls::new(Accent::Acid).view(&new);
        assert!(view.is_heard(Knob::Sync), "turning it up is heard");
        view.patch.ops[0].sync = Some(OP_B);
        assert!(view.is_heard(Knob::Sync));
        view.patch.ops[OP_B].on = false;
        assert!(!view.is_heard(Knob::Sync));
        view.patch.ops[OP_B].on = true;
        view.patch.ops[0].wave.shape = Shape::Noise;
        assert!(!view.is_heard(Knob::Sync));
    }
}
