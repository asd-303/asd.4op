//! What shapes the whole sound: spread, tone, transpose, pan, the shaper, the voices and unison.

use super::{Kind, ParamDef, switch};
use crate::unison::MOST_DETUNE;
use crate::{DEFAULT_VOICES, Global, MAX_UNISON, MAX_VOICES, Shaper, ShaperCurve, Unison};

// Ids.
/// Two voices for each note, detuned and apart.
pub const SPREAD: usize = 400;
pub const TONE: usize = 401;
pub const TRANSPOSE: usize = 402;
pub const PAN: usize = 403;
/// How far up the keyboard moves a note to the right.
pub const KEY_PAN: usize = 404;
/// How far each note may stand from the pan, at random.
pub const RANDOM_PAN: usize = 405;
pub const SHAPER_ON: usize = 406;
pub const SHAPER_CURVE: usize = 407;
pub const SHAPER_DRIVE: usize = 408;
/// How much of the shaped sound is heard.
pub const SHAPER_MIX: usize = 409;
/// How many notes sound at once.
pub const VOICES: usize = 410;
/// How many copies each note has. 1 is off.
pub const UNISON_VOICES: usize = 411;
/// How far apart the pitches of the lowest and the highest copy are.
pub const UNISON_DETUNE: usize = 412;
/// How far apart the copies are between left and right.
pub const UNISON_WIDTH: usize = 413;
/// How much the velocity of a note decides how loud it is.
pub const VOLUME_BY_VELOCITY: usize = 414;
/// Whether the highest partials of the waves are rounded off.
pub const SOFT_TOP: usize = 415;
/// Whether the copies start at the same points of their waves on every note.
pub const UNISON_FIXED_START: usize = 416;

/// The most semitones Transpose moves by, either way.
const FARTHEST_TRANSPOSE: f64 = 48.0;

// All of them leave the sound as it was before they came, so projects from before sound the
// same. The shaper is off; turned on, it starts halfway there and all shaped.
pub(super) const PARAMS: &[ParamDef] = &[
    p!(400, "Spread", "Global", 0.0, 1.0, 0.0, Percent),
    p!(401, "Tone", "Global", -1.0, 1.0, 0.0, SignedPercent),
    p!(
        402,
        "Transpose",
        "Global",
        -FARTHEST_TRANSPOSE,
        FARTHEST_TRANSPOSE,
        0.0,
        Transpose
    ),
    p!(403, "Pan", "Global", -1.0, 1.0, 0.0, Pan),
    p!(404, "Pan by Key", "Global", -1.0, 1.0, 0.0, SignedPercent),
    p!(405, "Random Pan", "Global", 0.0, 1.0, 0.0, Percent),
    p!(406, "Shaper On", "Global", 0.0, 1.0, 0.0, Switch),
    p!(407, "Shaper Curve", "Global", 0.0, 2.0, 0.0, ShaperCurve),
    p!(408, "Shaper Drive", "Global", 0.0, 1.0, 0.5, Percent),
    p!(409, "Shaper Dry/Wet", "Global", 0.0, 1.0, 1.0, Percent),
    p!(
        410,
        "Voices",
        "Global",
        1.0,
        MAX_VOICES as f64,
        DEFAULT_VOICES as f64,
        Voices
    ),
    p!(
        411,
        "Unison Voices",
        "Global",
        1.0,
        MAX_UNISON as f64,
        1.0,
        Voices
    ),
    p!(
        412,
        "Unison Detune",
        "Global",
        0.0,
        MOST_DETUNE as f64,
        20.0,
        Cents
    ),
    p!(413, "Unison Width", "Global", 0.0, 1.0, 1.0, Percent),
    p!(414, "Volume by Velocity", "Global", 0.0, 1.0, 1.0, Percent),
    p!(415, "Soft Top", "Global", 0.0, 1.0, 0.0, Switch),
    p!(416, "Unison Fixed Start", "Global", 0.0, 1.0, 0.0, Switch),
];

pub(super) fn global(value: impl Fn(usize) -> f64) -> Global {
    Global {
        spread: value(SPREAD) as f32,
        tone: value(TONE) as f32,
        // Hosts may send fractional values to a stepped parameter.
        transpose: value(TRANSPOSE).round() as f32,
        pan: value(PAN) as f32,
        key_pan: value(KEY_PAN) as f32,
        random_pan: value(RANDOM_PAN) as f32,
        shaper: Shaper {
            on: switch(value(SHAPER_ON)),
            curve: ShaperCurve::from_step(value(SHAPER_CURVE)),
            drive: value(SHAPER_DRIVE) as f32,
            mix: value(SHAPER_MIX) as f32,
        },
        voices: value(VOICES).round().clamp(1.0, MAX_VOICES as f64) as u8,
        unison: Unison {
            voices: value(UNISON_VOICES).round().clamp(1.0, MAX_UNISON as f64) as u8,
            detune: value(UNISON_DETUNE) as f32,
            width: value(UNISON_WIDTH) as f32,
            fixed_start: switch(value(UNISON_FIXED_START)),
        },
        volume_by_velocity: value(VOLUME_BY_VELOCITY) as f32,
        soft_top: switch(value(SOFT_TOP)),
    }
}

/// The text of a place between left and right, -1..=1: "C" in the middle, else how far to
/// which side in percent, as in "40 L".
pub(super) fn pan_text(v: f64) -> String {
    let percent = (v * 100.0).round();
    match percent {
        p if p < 0.0 => format!("{:.0} L", -p),
        p if p > 0.0 => format!("{p:.0} R"),
        _ => "C".to_string(),
    }
}

/// The place a text stands for: "C" or "centre", a side's letter with how far in percent before
/// or after it, or a number in percent, below 0 for the left.
pub(super) fn pan_value(text: &str) -> Option<f64> {
    let number = |s: &str| {
        let s = s.trim();
        let s = s.strip_suffix('%').unwrap_or(s).trim();
        s.parse::<f64>().ok().filter(|v| v.is_finite())
    };
    match text {
        "c" | "centre" | "center" => return Some(0.0),
        _ => {}
    }
    let side = |letter: char| {
        let rest = text
            .strip_suffix(letter)
            .or_else(|| text.strip_prefix(letter))?;
        number(rest).filter(|p| *p >= 0.0)
    };
    if let Some(left) = side('l') {
        return Some(-left / 100.0);
    }
    if let Some(right) = side('r') {
        return Some(right / 100.0);
    }
    number(text).map(|p| p / 100.0)
}
