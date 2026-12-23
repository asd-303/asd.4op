//! Sounds that asd.4op makes in the tests, with settings whose result is known.

use asd4op_clap::params::Params;
use asd4op_lab::render::{Note, Score, render};
use asd4op_lab::sound;
use asd4op_lab::wav::Audio;

pub const RATE: u32 = 48_000;

/// The key of 55 Hz.
pub const A1: u8 = 33;
/// The key of 49 Hz.
pub const G1: u8 = 31;

pub fn sound(settings: &[&str]) -> Params {
    let params = sound::new();
    for setting in settings {
        sound::set(&params, setting).unwrap();
    }
    params
}

/// A sine that starts `drop` semitones above its note and falls back in `decay_ms` (to -60 dB of
/// the distance), the way a kick does.
pub fn kick(drop: f64, decay_ms: f64) -> Params {
    let drop = format!("Pitch Amount={drop} st");
    let decay = format!("Pitch Decay={decay_ms} ms");
    sound(&[
        "B Level=-inf",
        "A Attack=0",
        "A Decay=300 ms",
        "A Sustain=0",
        "A Release=40 ms",
        "Gain=-3 dB",
        &drop,
        &decay,
    ])
}

/// A short FM bass: B modulates A and both fall quickly.
pub fn bass() -> Params {
    sound(&[
        "B Coarse=1",
        "B Level=-10 dB",
        "B Decay=60 ms",
        "B Sustain=0",
        "A Attack=1 ms",
        "A Decay=120 ms",
        "A Sustain=0",
        "A Release=15 ms",
        "Gain=-6 dB",
    ])
}

/// `notes` (beat in the bar, length in beats) on `key`, every beat for `beats` beats.
pub fn pattern(tempo: f64, beats: usize, key: u8, notes: &[(f64, f64)]) -> Score {
    let mut all = Vec::new();
    for beat in 0..beats {
        for &(start, length) in notes {
            all.push(Note {
                key,
                start: beat as f64 + start,
                length,
                velocity: 1.0,
            });
        }
    }
    Score {
        tempo,
        notes: all,
        beats: beats as f64 + 1.0,
    }
}

pub const KICK_NOTES: &[(f64, f64)] = &[(0.0, 0.2)];
pub const BASS_NOTES: &[(f64, f64)] = &[(0.25, 0.18), (0.5, 0.18), (0.75, 0.18)];

/// A kick on every beat, and a bass on the other sixteenths if `bass_key` is given.
pub fn track(tempo: f64, rate: u32, beats: usize, kick: &Params, bass_key: Option<u8>) -> Audio {
    let mut samples = render(kick, &pattern(tempo, beats, A1, KICK_NOTES), rate as f32);
    if let Some(key) = bass_key {
        let bass = render(
            &bass(),
            &pattern(tempo, beats, key, BASS_NOTES),
            rate as f32,
        );
        for (sample, b) in samples.iter_mut().zip(bass) {
            *sample += b;
        }
    }
    Audio {
        sample_rate: rate,
        samples,
    }
}
