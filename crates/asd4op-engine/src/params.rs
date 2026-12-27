//! asd.4op's parameters: one table, shared by every plugin format, the screen and saved state,
//! and the texts of their values.
//!
//! Each parameter carries its id, which is saved in projects. The table is append-only: never
//! remove an entry or change its id, or saved projects will load the wrong values. Ids may
//! leave gaps, so an id is not a place in the table; [`position`] finds the one for the other.

use crate::env::EnvParams;
use crate::filter::{FILTER_HZ_MAX, FILTER_HZ_MIN};
use crate::wave::{DRAWN_COUNTS, PARTIAL_COUNTS};
use crate::{
    FilterType, FmKind, LfoShape, Looping, MatrixSource, OpPatch, Patch, Random, Rules,
    SaturationCurve, Series, Shape, ShaperCurve, Target, VoiceMode,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Decibels, mapped to linear gain.
    Db,
    /// Coarse ratio, stepped 0..=48; 0 means 0.5.
    Coarse,
    /// By how many thousandths of itself the coarse ratio is raised: 498 makes x1 to x1.498, and x2
    /// to x2.996.
    Fine,
    /// 0..=1 shown as a percentage.
    Percent,
    /// -1..=1 shown as a percentage, with a plus sign too.
    SignedPercent,
    /// 0..=1 shown in decibels; 0 is -∞ dB.
    Level,
    /// 0..=1 mapped to 0..=60 s along a curve, so short times get most of the knob; by the first rules
    /// to 0..=20 s. See [`Rules::time_to_ms`].
    Time,
    /// The 1-based number of a routing algorithm, stepped.
    Algorithm,
    /// Off (0) or on (1), stepped.
    Switch,
    /// 0..=1 mapped to 1 Hz..=1 kHz on a log curve, so each decade gets a third of the knob.
    Hz,
    /// Stepped 0..=4: x0.1, x1, x10, x100, x1000.
    Multiplier,
    /// The number of a shape of the LFO, stepped.
    LfoShape,
    /// Off (0) or the number of a [`Random`], stepped, 0..=[`LAST_RANDOM`]. Not all of them have random
    /// levels, see [`choices`].
    Random,
    /// 0..=1 mapped to 0.02 Hz..=20 Hz on a log curve.
    LfoRate,
    /// The place of a note length, stepped, from the longest to the shortest.
    NoteLength,
    /// 0..=360 degrees.
    Degrees,
    /// Semitones up or down.
    Semitones,
    /// The number of the [`Target`](crate::Target) that is the pitch of all operators or of one
    /// of them, stepped 1..=5.
    Pitches,
    /// The number of a [`Target`], stepped, 0..=[`LAST_TARGET`].
    Target,
    /// 0..=1 mapped to 20 Hz..=20 kHz on a log curve, so each decade gets a third of the knob.
    Cutoff,
    /// The number of a [`FilterType`], stepped.
    FilterType,
    /// The number of a [`VoiceMode`](crate::VoiceMode), stepped.
    VoiceMode,
    /// 0..=1 mapped to 0..=2 s along a curve, so short times get most of the knob.
    GlideTime,
    /// Whole semitones up or down, stepped.
    Transpose,
    /// -1 (left) ..= 1 (right), written as how far to which side.
    Pan,
    /// The number of a [`ShaperCurve`](crate::ShaperCurve), stepped.
    ShaperCurve,
    /// How many notes sound at once, how many copies of each, or how many steps the LFO has,
    /// stepped.
    Voices,
    /// Hundredths of a semitone.
    Cents,
    /// The number of a way an envelope loops, see [`Looping`](crate::Looping), stepped.
    Loop,
    /// 0..=1 mapped to 1/16..=16 beats on a log curve.
    Beats,
    /// 0..=1 mapped to a factor of 1 %..=1000 % on a log curve, so each decade gets a third of
    /// the knob.
    EnvelopeTime,
    /// The number of an operator's [`Shape`](crate::Shape), stepped.
    Shape,
    /// The place of a count of partials in [`PARTIAL_COUNTS`](crate::wave::PARTIAL_COUNTS),
    /// stepped.
    Harmonics,
    /// The place of a count of partials in [`DRAWN_COUNTS`](crate::wave::DRAWN_COUNTS),
    /// stepped.
    Partials,
    /// The number of a [`Series`](crate::Series), stepped.
    Series,
    /// Off (0) or the operator that restarts another one, from 1 for A, stepped. Of these only some
    /// have a meaning for each operator, see [`choices`].
    Sync,
    /// The number of a [`FmKind`](crate::FmKind), stepped, 0..=[`LAST_FM_KIND`]. Not all of them have a
    /// kind, see [`choices`].
    Fm,
    /// Off (0) or the poles of the ladder, stepped, 0..=[`LAST_LADDER`]. Not all of them have a meaning, see
    /// [`choices`].
    Ladder,
    /// The number of a [`SaturationCurve`](crate::SaturationCurve), stepped,
    /// 0..=[`LAST_SATURATION_CURVE`]. Not all of them have a curve, see [`choices`].
    SaturationCurve,
}

impl Kind {
    /// Stepped parameters only take whole values; hosts show them as a list or a notched knob.
    pub fn is_stepped(self) -> bool {
        matches!(
            self,
            Kind::Coarse
                | Kind::Algorithm
                | Kind::Switch
                | Kind::Multiplier
                | Kind::Pitches
                | Kind::Target
                | Kind::LfoShape
                | Kind::Random
                | Kind::NoteLength
                | Kind::FilterType
                | Kind::VoiceMode
                | Kind::Transpose
                | Kind::ShaperCurve
                | Kind::Voices
                | Kind::Loop
                | Kind::Shape
                | Kind::Harmonics
                | Kind::Partials
                | Kind::Series
                | Kind::Sync
                | Kind::Fm
                | Kind::Ladder
                | Kind::SaturationCurve
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ParamDef {
    /// Saved in projects and known to hosts, so it never changes.
    pub id: usize,
    pub name: &'static str,
    pub module: &'static str,
    pub min: f64,
    pub max: f64,
    /// The value for a sound that was saved without this parameter, which leaves the sound as it was.
    /// So it never changes. What a new sound has may be another one: see [`Self::in_new_sound`].
    pub default: f64,
    /// What a value means. Like the range, it never changes: saved projects depend on it.
    pub kind: Kind,
    /// How a value is written, for [`format_value`] and [`parse_value`]. Nearly always `kind`.
    pub shown_as: Kind,
}

impl ParamDef {
    /// Clamps into the range; a non-finite value becomes the default.
    pub fn sanitize(&self, value: f64) -> f64 {
        if value.is_finite() {
            value.clamp(self.min, self.max)
        } else {
            self.default
        }
    }

    /// The value in a new sound, and the one that hosts and the screen go back to.
    pub fn in_new_sound(&self) -> f64 {
        let mut own = NEW_SOUND.iter();
        own.find(|(id, _)| *id == self.id)
            .map_or(self.default, |(_, value)| *value)
    }
}

/// How far the bend wheel moves the pitch of a new sound: 2 semitones, as a share of the octave that
/// 100 % are.
const BEND_AMOUNT: f64 = 2.0 / 12.0;

/// The parameters that a new sound has another value for than their default, by their ids. A sound
/// that was saved without them has the default, so a value may be put here at any time and old sounds
/// stay as they are.
const NEW_SOUND: &[(usize, f64)] = &[
    (
        matrix_target(MatrixSource::Bend, 0),
        Target::Pitch as u8 as f64,
    ),
    (matrix_amount(MatrixSource::Bend, 0), BEND_AMOUNT),
];

// Checked while compiling: each of them is a parameter and in its range.
const _: () = {
    let mut n = 0;
    while n < NEW_SOUND.len() {
        let (id, value) = NEW_SOUND[n];
        let mut place = 0;
        while TABLE[place].id != id {
            place += 1;
        }
        assert!(TABLE[place].min <= value && value <= TABLE[place].max);
        n += 1;
    }
};

/// What a value means and how it is written goes by the rules of its sound. The functions here with
/// the same names, but without rules, go by those of a new one.
impl Rules {
    /// The engine's patch for the parameter values of a sound with these rules, looked up by id. Does
    /// not allocate or lock, so the audio thread may call it.
    pub fn patch(self, value: impl Fn(usize) -> f64) -> Patch {
        patch_by(self, value)
    }

    /// A value as a text.
    pub fn format_value(self, kind: Kind, v: f64) -> String {
        format_by(self, kind, v)
    }

    /// The value a text stands for, or `None` if it is not one of this kind. It may lie outside
    /// the parameter's range. Understands what [`Self::format_value`] writes, what the screen shows
    /// (a true minus sign, `×`), units in any case, and a number without its unit. A level may be in
    /// decibels or percent.
    pub fn parse_value(self, kind: Kind, text: &str) -> Option<f64> {
        parse_by(self, kind, text)
    }
}

pub fn coarse_ratio(coarse: f64) -> f64 {
    let c = coarse.round();
    if c < 1.0 { 0.5 } else { c }
}

const MAX_FIXED_HZ: f64 = 1000.0;

/// Fixed Freq knob position (0..=1) to Hz.
pub fn fixed_hz(v: f64) -> f64 {
    MAX_FIXED_HZ.powf(v.clamp(0.0, 1.0))
}

/// Hz to Fixed Freq knob position (0..=1).
pub fn hz_to_fixed(hz: f64) -> f64 {
    (hz.ln() / MAX_FIXED_HZ.ln()).clamp(0.0, 1.0)
}

const SLOWEST_LFO_HZ: f64 = 0.02;
const FASTEST_LFO_HZ: f64 = 20.0;

/// LFO Rate knob position (0..=1) to Hz.
pub fn lfo_hz(v: f64) -> f64 {
    SLOWEST_LFO_HZ * (FASTEST_LFO_HZ / SLOWEST_LFO_HZ).powf(v.clamp(0.0, 1.0))
}

/// Hz to LFO Rate knob position (0..=1).
pub fn hz_to_lfo(hz: f64) -> f64 {
    ((hz / SLOWEST_LFO_HZ).ln() / (FASTEST_LFO_HZ / SLOWEST_LFO_HZ).ln()).clamp(0.0, 1.0)
}

/// The filter's knob position (0..=1) to Hz.
pub fn cutoff_hz(v: f64) -> f64 {
    let (lowest, highest) = CUTOFF_RANGE;
    lowest * (highest / lowest).powf(v.clamp(0.0, 1.0))
}

/// Hz to the filter's knob position (0..=1).
pub fn hz_to_cutoff(hz: f64) -> f64 {
    let (lowest, highest) = CUTOFF_RANGE;
    ((hz / lowest).ln() / (highest / lowest).ln()).clamp(0.0, 1.0)
}

const CUTOFF_RANGE: (f64, f64) = (FILTER_HZ_MIN as f64, FILTER_HZ_MAX as f64);

/// Decibels to the linear gain.
pub fn db_to_gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// What the engine goes by for a parameter's value, for the kinds that modulation can move:
/// Hz for a frequency, the linear gain for decibels.
pub(crate) fn engine_value(kind: Kind, value: f64) -> f64 {
    match kind {
        Kind::Db => db_to_gain(value),
        Kind::Coarse => coarse_ratio(value),
        Kind::Cutoff => cutoff_hz(value),
        Kind::LfoRate => lfo_hz(value),
        _ => value,
    }
}

/// The parameter's value for what the engine goes by, the other way of [`engine_value`]. It may
/// be out of the parameter's range: silence is -∞ dB.
pub(crate) fn param_value(kind: Kind, value: f64) -> f64 {
    match kind {
        Kind::Db => 20.0 * value.log10(),
        // The half ratio is at the start of the knob.
        Kind::Coarse => value.floor(),
        Kind::Cutoff => hz_to_cutoff(value),
        Kind::LfoRate => hz_to_lfo(value),
        _ => value,
    }
}

/// Fixed Multi step (0..=4) to its factor.
pub fn multiplier(step: f64) -> f64 {
    10f64.powi(step.round().clamp(0.0, 4.0) as i32 - 1)
}

fn switch(v: f64) -> bool {
    v >= 0.5
}

/// The end of the range of every parameter that holds a target. Hosts may record automation as
/// a share of the range, so a range that grew with the list of targets would turn recorded
/// targets into others. The numbers without a target yet are room for that list to grow.
pub const LAST_TARGET: f64 = 31.0;
const _: () = assert!(Target::COUNT <= LAST_TARGET as usize + 1);

/// The target a value stands for, or `None` for a number whose target does not work (yet). The
/// parameter keeps such a number, so a project from a newer asd.4op does not lose it here.
pub fn target(v: f64) -> Target {
    // Hosts may send fractional values to a stepped parameter.
    let target = Target::from_number(v.round() as u8);
    if target.works() { target } else { Target::None }
}

/// The numbers that a parameter for a target can hold.
fn target_numbers() -> impl Iterator<Item = f64> {
    (0..=LAST_TARGET as u8).map(f64::from)
}

macro_rules! p {
    ($id:literal, $name:literal, $module:literal, $min:expr, $max:expr, $default:expr,
     $kind:ident) => {
        p!($id, $name, $module, $min, $max, $default, $kind as $kind)
    };
    ($id:literal, $name:literal, $module:literal, $min:expr, $max:expr, $default:expr,
     $kind:ident as $shown_as:ident) => {
        ParamDef {
            id: $id,
            name: $name,
            module: $module,
            min: $min,
            max: $max,
            default: $default,
            kind: Kind::$kind,
            shown_as: Kind::$shown_as,
        }
    };
}

// After the macro, which it uses.
mod envelope;
mod filter;
mod global;
mod lfo;
mod matrix;
mod note_length;
mod operators;
mod pitch_envelope;
mod playing;
mod time;
mod wave;

pub use envelope::{
    ENV_BASE, ENV_PARAMS, ENVELOPE_TIME, FILTER_ENV, beats_to_loop, factor_to_time, loop_beats,
    time_factor,
};
pub use filter::{
    FILTER_ATTACK, FILTER_DECAY, FILTER_DRIVE, FILTER_ENVELOPE, FILTER_FREQUENCY, FILTER_LADDER,
    FILTER_ON, FILTER_RELEASE, FILTER_RESONANCE, FILTER_SATURATION, FILTER_SATURATION_CURVE,
    FILTER_STEEP, FILTER_SUSTAIN, FILTER_TYPE, LAST_LADDER, LAST_SATURATION_CURVE,
};
use filter::{ladder_name, poles, saturation_curve};
pub use global::{
    KEY_PAN, PAN, RANDOM_PAN, SHAPER_CURVE, SHAPER_DRIVE, SHAPER_MIX, SHAPER_ON, SOFT_TOP, SPREAD,
    TONE, TRANSPOSE, UNISON_DETUNE, UNISON_FIXED_START, UNISON_VOICES, UNISON_WIDTH, VOICES,
    VOLUME_BY_VELOCITY,
};
pub use lfo::{
    LAST_RANDOM, LFO_AMOUNT, LFO_AMOUNT_2, LFO_FADE_IN, LFO_ON, LFO_PHASE, LFO_RANDOM, LFO_RATE,
    LFO_SHAPE, LFO_STEP_BASE, LFO_STEP_COUNT, LFO_STEPS_ON, LFO_SYNC, LFO_SYNCED_RATE, LFO_TARGET,
    LFO_TARGET_2,
};
pub use matrix::{matrix_amount, matrix_target};
use note_length::NOTE_LENGTHS;
pub use note_length::note_beats;
pub use operators::{
    ALGORITHM, GAIN, LAST_FM_KIND, OP_BASE, OP_EXTRA_BASE, OP_EXTRA_PARAMS, OP_FEEDBACK, OP_FM,
    OP_LEVEL_BY_KEY, OP_LEVEL_BY_VELOCITY, OP_PARAMS, OP_SYNC, choices,
};
use operators::{SYNCS, fm_kind, leader};
pub use pitch_envelope::{
    PITCH_AMOUNT, PITCH_ATTACK, PITCH_ATTACK_CURVE, PITCH_DECAY, PITCH_DECAY_CURVE, PITCH_END,
    PITCH_INITIAL, PITCH_LOOP, PITCH_LOOP_BEATS, PITCH_LOOP_STEP, PITCH_ON, PITCH_RELEASE,
    PITCH_RELEASE_CURVE, PITCH_SUSTAIN, PITCH_TARGET, PITCH_TIME_BY_KEY, PITCH_TIME_BY_VELOCITY,
};
pub use playing::{GLIDE_ALWAYS, GLIDE_TIME, VOICE_MODE, glide_seconds, seconds_to_glide};
pub use time::{ms_to_time, time_to_ms};
pub use wave::{OP_WAVE_BASE, OP_WAVE_PARAMS, harmonics_count, partials_count};

/// The parameters by the part of the sound they belong to. Every part has a file of its own and
/// a range of ids to grow in: 0 to 99 are the operators and what came with them, and 100 to 119
/// the pitch envelope's, 120 to 149 the LFO's, 150 to 199 the filter's, 200 to 249 the
/// modulation matrix's, 250 to 269 those of playing, 270 to 299 the operators' waves, 300 to
/// 399 the envelopes' levels, curves, loops and times, and 400 to 429 those that shape the whole
/// sound. In the order of their ids. The LFO has used all of its range, so anything more of it needs
/// another one.
const PARTS: &[&[ParamDef]] = &[
    operators::PARAMS,
    pitch_envelope::PARAMS,
    lfo::PARAMS,
    filter::PARAMS,
    matrix::PARAMS,
    playing::PARAMS,
    wave::PARAMS,
    envelope::PARAMS,
    global::PARAMS,
];

const COUNT: usize = {
    let (mut count, mut part) = (0, 0);
    while part < PARTS.len() {
        count += PARTS[part].len();
        part += 1;
    }
    count
};

static TABLE: [ParamDef; COUNT] = {
    let mut table = [PARTS[0][0]; COUNT];
    let (mut count, mut part) = (0, 0);
    while part < PARTS.len() {
        let mut row = 0;
        while row < PARTS[part].len() {
            table[count] = PARTS[part][row];
            // Checked while compiling: `position` relies on it.
            assert!(count == 0 || table[count - 1].id < table[count].id);
            count += 1;
            row += 1;
        }
        part += 1;
    }
    table
};

/// Every parameter, in the order of the ids. This is also the order hosts list them in.
pub static PARAMS: &[ParamDef] = &TABLE;

/// Where the parameter with an id is in a table that is in the order of the ids.
pub fn position(table: &[ParamDef], id: usize) -> Option<usize> {
    table.binary_search_by_key(&id, |def| def.id).ok()
}

/// The parameter with an id from the constants here. An id from outside may be unknown and
/// belongs in [`position`].
///
/// # Panics
/// If there is no such parameter.
pub fn param(id: usize) -> &'static ParamDef {
    let place = position(PARAMS, id);
    &PARAMS[place.unwrap_or_else(|| panic!("no parameter has the id {id}"))]
}

/// The ids of everything an operator is set to, in the same order for each of them. The levels of
/// its drawn wave are no parameters.
pub fn operator_params(x: usize) -> impl Iterator<Item = usize> {
    let first = OP_BASE[x]..OP_BASE[x] + OP_PARAMS;
    let further = OP_EXTRA_BASE[x]..OP_EXTRA_BASE[x] + OP_EXTRA_PARAMS;
    let wave = OP_WAVE_BASE[x]..OP_WAVE_BASE[x] + OP_WAVE_PARAMS;
    let envelope = ENV_BASE[x]..ENV_BASE[x] + ENV_PARAMS;
    let single = [
        OP_FEEDBACK[x],
        OP_LEVEL_BY_VELOCITY[x],
        OP_LEVEL_BY_KEY[x],
        OP_SYNC[x],
        OP_FM[x],
    ];
    let rest = single.into_iter().chain(wave).chain(envelope);
    first.chain(further).chain(rest)
}

/// What the LFO's random levels are called while it plays none.
const NO_RANDOM: &str = "off";

/// What the pitches are called, from number 1.
const PITCHES: [&str; 5] = ["all", "A", "B", "C", "D"];

fn pitches_place(number: f64) -> usize {
    number.round().clamp(1.0, 5.0) as usize - 1
}

/// Levels below this are written as -∞ dB. Values are kept as `f32`, whose smallest numbers,
/// from about -760 dB, are too coarse to give back the text that was typed.
const QUIETEST_DB: f64 = -700.0;

/// Three significant digits, or fewer below 0.1.
fn three_digits(value: f64) -> String {
    // The thresholds sit just below each decade so a value that rounds up to the next decade
    // shows, and parses back, in that decade's form.
    let decimals = if value < 0.9995 {
        3
    } else if value < 9.995 {
        2
    } else if value < 99.95 {
        1
    } else {
        0
    };
    format!("{value:.decimals$}")
}

/// Milliseconds below a second, seconds from one on.
fn duration(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{:.2} s", ms / 1000.0)
    }
}

/// [`Rules::format_value`] by the rules of a new sound.
pub fn format_value(kind: Kind, v: f64) -> String {
    format_by(Rules::NEWEST, kind, v)
}

fn format_by(rules: Rules, kind: Kind, v: f64) -> String {
    match kind {
        Kind::Db => format!("{v:.1} dB"),
        Kind::Coarse => format!("x{}", coarse_ratio(v)),
        Kind::Fine => format!("+{v:.0}"),
        Kind::Percent => format!("{:.0} %", v * 100.0),
        Kind::SignedPercent => {
            let percent = (v * 100.0).round();
            // Adding 0 takes the sign off a value just below 0.
            let sign = if percent > 0.0 { "+" } else { "" };
            format!("{sign}{:.0} %", percent + 0.0)
        }
        Kind::Level => {
            let tenths = (200.0 * v.max(0.0).log10()).round();
            if tenths < 10.0 * QUIETEST_DB {
                "-∞ dB".to_string()
            } else {
                // Adding 0 takes the sign off a level just below 0 dB.
                format!("{:.1} dB", tenths / 10.0 + 0.0)
            }
        }
        Kind::Time => duration(rules.time_to_ms(v)),
        Kind::Algorithm => format!("{:.0}", v.round()),
        Kind::Switch => (if switch(v) { "On" } else { "Off" }).to_string(),
        Kind::Hz => format!("{} Hz", three_digits(fixed_hz(v))),
        Kind::Multiplier => format!("x{}", multiplier(v)),
        Kind::LfoShape => LfoShape::from_number(v.round() as u8).name().to_string(),
        Kind::Random => {
            // Every number needs a text of its own, to be found again by it.
            match (Random::from_number(v.round() as u8), v.round()) {
                (Some(random), _) => random.name().to_string(),
                (None, 0.0) => NO_RANDOM.to_string(),
                (None, number) => format!("{NO_RANDOM} ({number:.0})"),
            }
        }
        Kind::LfoRate => format!("{} Hz", three_digits(lfo_hz(v))),
        Kind::NoteLength => note_length::note_name(v).to_string(),
        Kind::Degrees => format!("{v:.0}°"),
        Kind::Semitones => {
            let tenths = (v * 10.0).round();
            if tenths == 0.0 {
                "0.0 st".to_string()
            } else {
                format!("{:+.1} st", tenths / 10.0)
            }
        }
        Kind::Pitches => PITCHES[pitches_place(v)].to_string(),
        Kind::Target => match (target(v), v.round()) {
            // Every number needs a text of its own, to be found again by it.
            (Target::None, number) if number > 0.0 && number <= LAST_TARGET => {
                format!("{} ({number})", Target::None.name())
            }
            (target, _) => target.name().to_string(),
        },
        Kind::Cutoff => match cutoff_hz(v) {
            // What rounds up to 1000 Hz is 1 kHz.
            hz if hz < 999.5 => format!("{} Hz", three_digits(hz)),
            hz => format!("{} kHz", three_digits(hz / 1000.0)),
        },
        Kind::FilterType => FilterType::from_step(v).name().to_string(),
        Kind::VoiceMode => VoiceMode::from_step(v).name().to_string(),
        Kind::GlideTime => duration(glide_seconds(v) * 1000.0),
        Kind::Transpose => {
            let semitones = v.round();
            if semitones == 0.0 {
                "0 st".to_string()
            } else {
                format!("{semitones:+.0} st")
            }
        }
        Kind::Pan => global::pan_text(v),
        Kind::ShaperCurve => ShaperCurve::from_step(v).name().to_string(),
        Kind::Voices => format!("{:.0}", v.round()),
        Kind::Cents => format!("{v:.1} ct"),
        Kind::Loop => Looping::NAMES[loop_place(v)].to_string(),
        Kind::Beats => match loop_beats(v) {
            // What rounds to 1.00 is one beat.
            beats if (0.9995..1.005).contains(&beats) => "1 beat".to_string(),
            beats => format!("{} beats", three_digits(beats)),
        },
        Kind::EnvelopeTime => format!("{} %", three_digits(time_factor(v) * 100.0)),
        Kind::Shape => Shape::from_step(v).name().to_string(),
        Kind::Harmonics => harmonics_count(v).to_string(),
        Kind::Partials => partials_count(v).to_string(),
        Kind::Series => Series::from_step(v).name().to_string(),
        Kind::Sync => SYNCS[leader(v).map_or(0, |x| x + 1)].to_string(),
        // Every number needs a text of its own, to be found again by it.
        Kind::Fm => match fm_kind(v) {
            Some(kind) => kind.name().to_string(),
            None => format!("{} ({:.0})", FmKind::default().name(), v.round()),
        },
        Kind::Ladder => match poles(v) {
            Some(poles) => ladder_name(poles).to_string(),
            None => format!("{} ({:.0})", ladder_name(0), v.round()),
        },
        Kind::SaturationCurve => match saturation_curve(v) {
            Some(curve) => curve.name().to_string(),
            None => format!("{} ({:.0})", SaturationCurve::default().name(), v.round()),
        },
    }
}

fn loop_place(number: f64) -> usize {
    number.round().clamp(0.0, (Looping::NAMES.len() - 1) as f64) as usize
}

/// The number that a text is, with a point or a comma before its decimals.
pub fn parse_number(text: &str) -> Option<f64> {
    // Rust also reads "nan" and "inf" as numbers, and too large ones as infinite.
    let number: f64 = text.trim().replace(',', ".").parse().ok()?;
    number.is_finite().then_some(number)
}

/// [`Rules::parse_value`] by the rules of a new sound.
pub fn parse_value(kind: Kind, text: &str) -> Option<f64> {
    parse_by(Rules::NEWEST, kind, text)
}

fn parse_by(rules: Rules, kind: Kind, text: &str) -> Option<f64> {
    let text = text
        .trim()
        .to_lowercase()
        .replace('−', "-")
        .replace('×', "x");
    let number = parse_number;
    let with_unit = |unit: &str| number(text.strip_suffix(unit).unwrap_or(&text));
    let factor = || number(text.strip_prefix('x').unwrap_or(&text));
    let milliseconds = || {
        if let Some(ms) = text.strip_suffix("ms") {
            number(ms)
        } else if let Some(s) = text.strip_suffix('s') {
            number(s).map(|s| s * 1000.0)
        } else {
            number(&text) // bare number = ms
        }
    };
    let hertz = || {
        let hz = match text.strip_suffix("khz").or_else(|| text.strip_suffix('k')) {
            Some(khz) => number(khz)? * 1000.0,
            None => with_unit("hz")?, // bare number = Hz
        };
        (hz > 0.0).then_some(hz)
    };
    match kind {
        Kind::Db => with_unit("db"),
        // Coarse 0 shows as x0.5; any ratio below 1 means that step.
        Kind::Coarse => factor().map(|r| if r < 1.0 { 0.0 } else { r }),
        Kind::Fine | Kind::Algorithm => number(&text),
        Kind::Percent | Kind::SignedPercent => with_unit("%").map(|p| p / 100.0),
        Kind::Level => {
            if let Some(percent) = text.strip_suffix('%') {
                return number(percent).map(|p| p / 100.0);
            }
            match text.strip_suffix("db").unwrap_or(&text).trim() {
                "-∞" | "-inf" => Some(0.0),
                // Stops at 0 dB here, because a huge number would become an infinite level.
                db => number(db).map(|db| 10f64.powf(db.min(0.0) / 20.0)),
            }
        }
        Kind::Time => milliseconds().map(|ms| rules.ms_to_time(ms)),
        Kind::Switch => match text.as_str() {
            "on" | "1" => Some(1.0),
            "off" | "0" => Some(0.0),
            _ => None,
        },
        Kind::Hz => hertz().map(hz_to_fixed),
        Kind::Multiplier => factor()
            .filter(|&m| m > 0.0)
            .map(|m| (m.log10() + 1.0).round()),
        Kind::LfoShape => {
            let mut shapes = LfoShape::ALL.into_iter();
            let shape = shapes.find(|shape| shape.name() == text)?;
            Some(shape.number().into())
        }
        Kind::Random => (0..=LAST_RANDOM as u8)
            .map(f64::from)
            .find(|number| format_value(kind, *number) == text),
        Kind::LfoRate => hertz().map(hz_to_lfo),
        Kind::NoteLength => note_length::note_named(&text),
        Kind::Degrees => with_unit("°").or_else(|| with_unit("deg")),
        Kind::Semitones => with_unit("st"),
        Kind::Pitches => {
            let place = PITCHES
                .iter()
                .position(|name| name.to_lowercase() == text)?;
            Some((place + 1) as f64)
        }
        Kind::Target => target_numbers()
            .find(|number| format_value(Kind::Target, *number).to_lowercase() == text),
        Kind::Cutoff => hertz().map(hz_to_cutoff),
        Kind::FilterType => {
            let mut types = FilterType::ALL.iter();
            types.position(|t| t.name() == text).map(|n| n as f64)
        }
        Kind::VoiceMode => {
            let mut modes = VoiceMode::ALL.iter();
            modes.position(|m| m.name() == text).map(|n| n as f64)
        }
        Kind::GlideTime => milliseconds().map(|ms| seconds_to_glide(ms / 1000.0)),
        Kind::Transpose => with_unit("st").map(f64::round),
        Kind::Pan => global::pan_value(&text),
        Kind::ShaperCurve => {
            let mut curves = ShaperCurve::ALL.iter();
            curves.position(|c| c.name() == text).map(|n| n as f64)
        }
        Kind::Voices => number(&text).map(f64::round),
        Kind::Cents => {
            let mut units = ["cents", "cent", "ct"].into_iter();
            number(
                units
                    .find_map(|unit| text.strip_suffix(unit))
                    .unwrap_or(&text),
            )
        }
        Kind::Loop => {
            let mut names = Looping::NAMES.iter();
            names.position(|name| *name == text).map(|n| n as f64)
        }
        Kind::Beats => {
            let beats = text
                .strip_suffix("beats")
                .or_else(|| text.strip_suffix("beat"));
            let beats = number(beats.unwrap_or(&text))?;
            (beats > 0.0).then(|| beats_to_loop(beats))
        }
        Kind::EnvelopeTime => {
            let percent = with_unit("%")?;
            (percent > 0.0).then(|| factor_to_time(percent / 100.0))
        }
        Kind::Shape => {
            let mut shapes = Shape::ALL.iter();
            shapes.position(|s| s.name() == text).map(|n| n as f64)
        }
        // A count between two that there are is the nearer one.
        Kind::Harmonics => wave::nearest_count(&PARTIAL_COUNTS, number(&text)?),
        Kind::Partials => wave::nearest_count(&DRAWN_COUNTS, number(&text)?),
        Kind::Series => {
            let mut series = Series::ALL.iter();
            series.position(|s| s.name() == text).map(|n| n as f64)
        }
        Kind::Sync => {
            let mut names = SYNCS.iter();
            let place = names.position(|name| name.to_lowercase() == text)?;
            Some(place as f64)
        }
        Kind::Fm => (0..=LAST_FM_KIND as u8)
            .map(f64::from)
            .find(|number| format_value(Kind::Fm, *number) == text),
        // The number of poles alone is enough.
        Kind::Ladder => (0..=LAST_LADDER as u8).map(f64::from).find(|number| {
            let name = format_value(kind, *number);
            name == text || poles(*number).is_some() && number.to_string() == text
        }),
        Kind::SaturationCurve => (0..=LAST_SATURATION_CURVE as u8)
            .map(f64::from)
            .find(|number| format_value(kind, *number) == text),
    }
}

/// [`Rules::patch`] by the rules of a new sound.
pub fn patch(value: impl Fn(usize) -> f64) -> Patch {
    patch_by(Rules::NEWEST, value)
}

fn patch_by(rules: Rules, value: impl Fn(usize) -> f64) -> Patch {
    let op = |x: usize| {
        let [coarse, fine, level, env @ ..]: [f64; OP_PARAMS] =
            std::array::from_fn(|n| value(OP_BASE[x] + n));
        let [on, fixed, fixed_freq, fixed_multi, phase, retrigger] =
            std::array::from_fn(|n| value(OP_EXTRA_BASE[x] + n));
        let fine = 1.0 + fine / 1000.0;
        OpPatch {
            ratio: (coarse_ratio(coarse) * fine) as f32,
            fine: fine as f32,
            level: level as f32,
            level_by_velocity: value(OP_LEVEL_BY_VELOCITY[x]) as f32,
            level_by_key: value(OP_LEVEL_BY_KEY[x]) as f32,
            env: envelope(rules, env),
            env_shape: envelope::shape(&value, ENV_BASE[x]),
            fixed: switch(fixed),
            fixed_hz: fixed_hz(fixed_freq) as f32,
            fixed_multi: multiplier(fixed_multi) as f32,
            phase: phase as f32,
            retrigger: switch(retrigger),
            on: switch(on),
            feedback: value(OP_FEEDBACK[x]) as f32,
            wave: wave::wave(&value, x),
            sync: leader(value(OP_SYNC[x])),
            fm: fm_kind(value(OP_FM[x])).unwrap_or_default(),
        }
    };
    Patch {
        ops: std::array::from_fn(op),
        // Hosts may send fractional values to a stepped parameter; the engine clamps the
        // number into its table.
        algorithm: value(ALGORITHM).round() as u8,
        gain: db_to_gain(value(GAIN)) as f32,
        pitch_envelope: pitch_envelope::pitch_envelope(rules, &value),
        matrix: matrix::matrix(&value),
        lfo: lfo::lfo(rules, &value),
        filter: filter::patch(rules, &value),
        playing: playing::playing(&value),
        global: global::global(&value),
        envelope_time: time_factor(value(ENVELOPE_TIME)) as f32,
        rules,
    }
}

/// An envelope for the values of its knobs: attack, decay, sustain and release.
fn envelope(rules: Rules, [attack, decay, sustain, release]: [f64; 4]) -> EnvParams {
    let seconds = |knob: f64| (rules.time_to_ms(knob) / 1000.0) as f32;
    EnvParams {
        attack_s: seconds(attack),
        decay_s: seconds(decay),
        sustain: sustain as f32,
        release_s: seconds(release),
    }
}
