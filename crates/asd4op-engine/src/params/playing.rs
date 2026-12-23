//! Ways of playing: poly, mono or legato, and glide.

use super::{Kind, ParamDef, switch};
use crate::{Playing, VoiceMode};

// Ids.
pub const VOICE_MODE: usize = 250;
/// How long the pitch takes from one note to the next.
pub const GLIDE_TIME: usize = 251;
/// Glide between every two notes, not only between notes that overlap.
pub const GLIDE_ALWAYS: usize = 252;

// Poly and no glide, so projects from before sound the same.
pub(super) const PARAMS: &[ParamDef] = &[
    p!(250, "Voice Mode", "Playing", 0.0, 2.0, 0.0, VoiceMode),
    p!(251, "Glide Time", "Playing", 0.0, 1.0, 0.0, GlideTime),
    p!(252, "Glide Always", "Playing", 0.0, 1.0, 0.0, Switch),
];

const LONGEST_GLIDE_S: f64 = 2.0;

/// Glide Time knob position (0..=1) to seconds, along a curve so short times get most of the
/// knob.
pub fn glide_seconds(v: f64) -> f64 {
    LONGEST_GLIDE_S * v.clamp(0.0, 1.0).powi(4)
}

/// Seconds to Glide Time knob position (0..=1).
pub fn seconds_to_glide(seconds: f64) -> f64 {
    (seconds.clamp(0.0, LONGEST_GLIDE_S) / LONGEST_GLIDE_S).powf(0.25)
}

pub(super) fn playing(value: impl Fn(usize) -> f64) -> Playing {
    Playing {
        mode: VoiceMode::from_step(value(VOICE_MODE)),
        glide_s: glide_seconds(value(GLIDE_TIME)) as f32,
        glide_always: switch(value(GLIDE_ALWAYS)),
    }
}
