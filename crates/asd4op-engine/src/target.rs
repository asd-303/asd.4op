//! What modulation can move: the one list of targets, shared by every source.

use crate::params::{
    FILTER_FREQUENCY, FILTER_RESONANCE, FILTER_SATURATION, GAIN, LFO_AMOUNT, LFO_AMOUNT_2,
    LFO_RATE, OP_BASE, OP_FEEDBACK, PITCH_AMOUNT, UNISON_DETUNE, UNISON_WIDTH,
};
use crate::unison::MOST_DETUNE;
use crate::{FILTER_HZ_MAX, FILTER_HZ_MIN, OP_A, OP_B, OP_C, OP_D};

/// A target of modulation. Its number is saved in projects, so the list is append-only: never
/// change or reuse a number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    None = 0,
    /// The pitch of all operators.
    Pitch = 1,
    PitchA = 2,
    PitchB = 3,
    PitchC = 4,
    PitchD = 5,
    LevelA = 6,
    LevelB = 7,
    LevelC = 8,
    LevelD = 9,
    /// The feedback of all operators, where the algorithm lets them have any.
    Feedback = 10,
    /// How strongly operators modulate each other, as a factor.
    FmDepth = 11,
    Volume = 12,
    FilterFrequency = 13,
    Resonance = 14,
    LfoRate = 15,
    LfoAmount = 16,
    PitchEnvelopeAmount = 17,
    /// How far apart the pitches of a note's copies are.
    UnisonDetune = 18,
    /// How far apart the copies are between left and right.
    UnisonWidth = 19,
    /// The ratio of one operator, which only goes to whole ratios.
    RatioA = 20,
    RatioB = 21,
    RatioC = 22,
    RatioD = 23,
    /// How much each note is bent after the filter.
    Saturation = 24,
}

/// How far a source at 100 % moves a target.
#[derive(Clone, Copy, Debug, PartialEq)]
enum FullScale {
    Octaves(f32),
    /// In the unit of the target itself.
    Amount(f32),
    /// The same in whole steps, from the whole number under the value.
    Whole(f32),
}

struct Row {
    target: Target,
    name: &'static str,
    full_scale: FullScale,
    /// The lowest and the highest value modulation can lead to, by the first rules.
    limits: (f32, f32),
    /// Whether the engine has what the target moves. The user is offered no others.
    works: bool,
    /// The ids of the parameters whose value it moves. Empty if no single parameter holds what it
    /// moves: a pitch comes from several, and nothing sets the FM depth.
    params: &'static [usize],
}

const fn row(
    target: Target,
    name: &'static str,
    full_scale: FullScale,
    limits: (f32, f32),
    works: bool,
) -> Row {
    Row {
        target,
        name,
        full_scale,
        limits,
        works,
        params: &[],
    }
}

impl Row {
    const fn of(self, params: &'static [usize]) -> Self {
        Self { params, ..self }
    }
}

use FullScale::{Amount, Octaves, Whole};

/// Pitches are in Hz. They have no upper limit here, because each voice keeps its operators
/// below half the sample rate.
const ANY_PITCH: (f32, f32) = (0.0, f32::INFINITY);
const SHARE: (f32, f32) = (0.0, 1.0);
/// As far as Coarse goes, without its half ratio: an operator that stands there stays there when
/// it is moved down.
const RATIOS: (f32, f32) = (1.0, 48.0);
/// As far as it went in asd.4op 0.1.0, by the first rules: `Rules::moved` has the others.
const FIRST_RATIOS: (f32, f32) = (1.0, 16.0);

/// In the order of the numbers.
static ROWS: [Row; Target::COUNT] = [
    row(Target::None, "none", Amount(0.0), SHARE, true),
    row(Target::Pitch, "pitch", Octaves(1.0), ANY_PITCH, true),
    row(Target::PitchA, "A pitch", Octaves(1.0), ANY_PITCH, true),
    row(Target::PitchB, "B pitch", Octaves(1.0), ANY_PITCH, true),
    row(Target::PitchC, "C pitch", Octaves(1.0), ANY_PITCH, true),
    row(Target::PitchD, "D pitch", Octaves(1.0), ANY_PITCH, true),
    row(Target::LevelA, "A level", Amount(1.0), SHARE, true).of(&[OP_BASE[OP_A] + 2]),
    row(Target::LevelB, "B level", Amount(1.0), SHARE, true).of(&[OP_BASE[OP_B] + 2]),
    row(Target::LevelC, "C level", Amount(1.0), SHARE, true).of(&[OP_BASE[OP_C] + 2]),
    row(Target::LevelD, "D level", Amount(1.0), SHARE, true).of(&[OP_BASE[OP_D] + 2]),
    row(Target::Feedback, "feedback", Amount(1.0), SHARE, true).of(&OP_FEEDBACK),
    // Unmoved it is 1. So -100 % leaves no modulation, and 100 % doubles it.
    row(Target::FmDepth, "fm depth", Amount(1.0), (0.0, 2.0), true),
    // The linear gain, so -100 % is silence and not only the low end of the knob. By the first rules:
    // `Rules::moved` has the others.
    row(Target::Volume, "volume", Amount(1.0), SHARE, true).of(&[GAIN]),
    // Hz.
    row(
        Target::FilterFrequency,
        "filter freq",
        Octaves(5.0),
        (FILTER_HZ_MIN, FILTER_HZ_MAX),
        true,
    )
    .of(&[FILTER_FREQUENCY]),
    row(Target::Resonance, "resonance", Amount(1.0), SHARE, true).of(&[FILTER_RESONANCE]),
    // Hz.
    row(
        Target::LfoRate,
        "lfo rate",
        Octaves(5.0),
        (0.02, 20.0),
        true,
    )
    .of(&[LFO_RATE]),
    // Both amounts, by the same. The whole range, as for the pitch envelope, so a source can turn the
    // shape upside down.
    row(
        Target::LfoAmount,
        "lfo amount",
        Amount(2.0),
        (-1.0, 1.0),
        true,
    )
    .of(&[LFO_AMOUNT, LFO_AMOUNT_2]),
    // Semitones.
    row(
        Target::PitchEnvelopeAmount,
        "pitch amount",
        Amount(120.0),
        (-60.0, 60.0),
        true,
    )
    .of(&[PITCH_AMOUNT]),
    // Cents.
    row(
        Target::UnisonDetune,
        "unison detune",
        Amount(MOST_DETUNE),
        (0.0, MOST_DETUNE),
        true,
    )
    .of(&[UNISON_DETUNE]),
    row(
        Target::UnisonWidth,
        "unison width",
        Amount(1.0),
        SHARE,
        true,
    )
    .of(&[UNISON_WIDTH]),
    row(Target::RatioA, "A ratio", Whole(16.0), FIRST_RATIOS, true).of(&[OP_BASE[OP_A]]),
    row(Target::RatioB, "B ratio", Whole(16.0), FIRST_RATIOS, true).of(&[OP_BASE[OP_B]]),
    row(Target::RatioC, "C ratio", Whole(16.0), FIRST_RATIOS, true).of(&[OP_BASE[OP_C]]),
    row(Target::RatioD, "D ratio", Whole(16.0), FIRST_RATIOS, true).of(&[OP_BASE[OP_D]]),
    row(Target::Saturation, "saturation", Amount(1.0), SHARE, true).of(&[FILTER_SATURATION]),
];

impl Target {
    pub const COUNT: usize = Target::Saturation as usize + 1;

    fn row(self) -> &'static Row {
        &ROWS[self as usize]
    }

    pub fn works(self) -> bool {
        self.row().works
    }

    /// Whether it moves in whole ratios, from one to another without a way between them.
    pub(crate) fn is_ratio(self) -> bool {
        matches!(self.row().full_scale, Whole(_))
    }

    /// The targets that work, with `None` first.
    pub fn working() -> impl Iterator<Item = Target> {
        ROWS.iter().filter(|row| row.works).map(|row| row.target)
    }

    /// The number that projects are saved with.
    pub fn number(self) -> u8 {
        self as u8
    }

    /// The target with a number, or `None` for a number this asd.4op does not know.
    pub fn from_number(number: u8) -> Target {
        ROWS.get(usize::from(number))
            .map_or(Target::None, |row| row.target)
    }

    pub fn name(self) -> &'static str {
        self.row().name
    }

    /// Where an offset moves the target's value `base`, within the target's limits by the first
    /// rules, or up to `base` if that is set beyond them. An offset of 1 is a source at 100 %. Without
    /// an offset the value stays exactly as it is.
    #[inline]
    pub fn moved(self, base: f32, offset: f32) -> f32 {
        // On its own, because operators ask this with every sample.
        if offset == 0.0 {
            base
        } else {
            self.led(base, offset, self.row().limits)
        }
    }

    /// The same for a ratio that goes as far as Coarse does now, see [`Rules::moved`].
    ///
    /// [`Rules::moved`]: crate::Rules::moved
    pub(crate) fn moved_ratio(self, base: f32, offset: f32) -> f32 {
        if offset == 0.0 {
            base
        } else {
            self.led(base, offset, RATIOS)
        }
    }

    fn led(self, base: f32, offset: f32, (lowest, highest): (f32, f32)) -> f32 {
        // The knobs of the volume and of the ratios go further than their first limits, and what is set
        // there is not pulled back.
        match self.row().full_scale {
            Octaves(octaves) => (base * (offset * octaves).exp2()).clamp(lowest, highest),
            Amount(amount) => (base + offset * amount).clamp(lowest, highest.max(base)),
            Whole(amount) => {
                let step = whole(base);
                let to = step + (offset * amount).round();
                to.clamp(lowest.min(base), highest.max(step))
            }
        }
    }

    /// The offset that moves the value `base` to another one, the other way of [`Self::moved`].
    pub(crate) fn offset_between(self, base: f64, to: f64) -> f64 {
        let steps = |value: f64| f64::from(whole(value as f32));
        match self.row().full_scale {
            Octaves(octaves) => (to / base).log2() / f64::from(octaves),
            Amount(amount) => (to - base) / f64::from(amount),
            Whole(amount) => (steps(to) - steps(base)) / f64::from(amount),
        }
    }

    /// The target that moves the value of the parameter with an id, if there is one.
    pub fn of_param(id: usize) -> Option<Target> {
        let mut rows = ROWS.iter();
        rows.find(|row| row.params.contains(&id))
            .map(|row| row.target)
    }
}

/// Which step of Coarse a ratio is on: the half one is step 0. Rounded, because a ratio may have
/// come out of a division.
fn whole(ratio: f32) -> f32 {
    if ratio < 0.75 { 0.0 } else { ratio.round() }
}
