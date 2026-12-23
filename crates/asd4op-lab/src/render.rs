//! Plays an asd.4op sound into samples the way the plugin plays it in a host: the same engine, fed
//! in blocks of [`BLOCK`] frames, with the song's tempo and position at the start of each block
//! and every note on its own frame.

use crate::wav::LONGEST_FRAMES;
use asd4op_clap::params::Params;
use asd4op_engine::{Engine, Transport};
use std::sync::Arc;

/// Frames in a block, as many hosts use.
pub const BLOCK: usize = 512;

/// The tempos a score may have, in beats per minute.
pub const TEMPOS: std::ops::RangeInclusive<f64> = 20.0..=999.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// The key, where 60 is C4 (middle C) and 69 is A4 (440 Hz).
    pub key: u8,
    /// In beats from the start.
    pub start: f64,
    /// In beats.
    pub length: f64,
    /// 0..=1.
    pub velocity: f32,
}

impl Note {
    /// A note from `KEY:START:LENGTH` or `KEY:START:LENGTH:VELOCITY`, where the key is a number or
    /// a name like `A1`, `C#2` or `Bb0`, and the start and length are in beats.
    pub fn parse(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split(':').collect();
        let [key, start, length, velocity @ ..] = parts.as_slice() else {
            return Err(format!("`{text}` is not KEY:START:LENGTH[:VELOCITY]"));
        };
        let number = |part: &str, what: &str| {
            part.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("`{part}` is not a {what} in `{text}`"))
        };
        let velocity = match velocity {
            [] => 1.0,
            [velocity] => number(velocity, "velocity")?,
            _ => return Err(format!("`{text}` has too many parts")),
        };
        let note = Self {
            key: key_number(key)?,
            start: number(start, "start")?,
            length: number(length, "length")?,
            velocity: velocity as f32,
        };
        if note.start < 0.0 || note.length <= 0.0 || !(0.0..=1.0).contains(&velocity) {
            return Err(format!(
                "`{text}`: the start may not be negative, the length must be more than 0 and \
                 the velocity from 0 to 1"
            ));
        }
        Ok(note)
    }
}

/// A key from its number, 0 to 127, or its name, where C4 is 60.
pub fn key_number(text: &str) -> Result<u8, String> {
    let text = text.trim();
    let wrong =
        || format!("`{text}` is not a key: a number from 0 to 127 or a name like A1 or C#2");
    if let Ok(number) = text.parse::<u8>() {
        return (number <= 127).then_some(number).ok_or_else(wrong);
    }
    let mut chars = text.chars();
    let step = match chars.next().map(|c| c.to_ascii_uppercase()) {
        Some('C') => 0,
        Some('D') => 2,
        Some('E') => 4,
        Some('F') => 5,
        Some('G') => 7,
        Some('A') => 9,
        Some('B') => 11,
        _ => return Err(wrong()),
    };
    let rest = chars.as_str();
    let (shift, octave) = match rest.strip_prefix('#') {
        Some(octave) => (1, octave),
        None => match rest.strip_prefix('b') {
            Some(octave) => (-1, octave),
            None => (0, rest),
        },
    };
    let octave: i32 = octave.parse().map_err(|_| wrong())?;
    let key = (octave + 1)
        .checked_mul(12)
        .map(|c| c + step + shift)
        .ok_or_else(wrong)?;
    u8::try_from(key)
        .ok()
        .filter(|&k| k <= 127)
        .ok_or_else(wrong)
}

/// Notes at a tempo, and how long it all lasts.
#[derive(Clone, Debug, PartialEq)]
pub struct Score {
    /// Beats per minute.
    pub tempo: f64,
    pub notes: Vec<Note>,
    /// The length of the render, in beats.
    pub beats: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    On { key: u8, velocity: f32 },
    Off { key: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timed {
    pub frame: usize,
    pub event: Event,
}

impl Score {
    fn frame(&self, beats: f64, sample_rate: f64) -> usize {
        (beats * 60.0 / self.tempo * sample_rate).round() as usize
    }

    /// The frames of the render.
    pub fn frames(&self, sample_rate: f64) -> usize {
        self.frame(self.beats, sample_rate)
    }

    /// Every note's start and end, in the order of their frames. Where a note ends on the frame
    /// another starts, the end comes first, so that a key played again is played again.
    pub fn events(&self, sample_rate: f64) -> Vec<Timed> {
        let mut events: Vec<Timed> = self
            .notes
            .iter()
            .flat_map(|note| {
                let on = Timed {
                    frame: self.frame(note.start, sample_rate),
                    event: Event::On {
                        key: note.key,
                        velocity: note.velocity,
                    },
                };
                let off = Timed {
                    frame: self.frame(note.start + note.length, sample_rate),
                    event: Event::Off { key: note.key },
                };
                [on, off]
            })
            .collect();
        events.sort_by_key(|e| (e.frame, matches!(e.event, Event::On { .. })));
        events
    }

    /// Whether it can be rendered at `sample_rate`: a known tempo and not too long.
    pub fn check(&self, sample_rate: f64) -> Result<(), String> {
        if !TEMPOS.contains(&self.tempo) {
            return Err(format!(
                "a tempo of {} bpm: it goes from {} to {}",
                self.tempo,
                TEMPOS.start(),
                TEMPOS.end()
            ));
        }
        let rates = crate::wav::SAMPLE_RATES;
        if !(f64::from(*rates.start())..=f64::from(*rates.end())).contains(&sample_rate) {
            return Err(format!("a sample rate of {sample_rate} Hz"));
        }
        // As long as a file that the analysis reads.
        let frames = self.beats * 60.0 / self.tempo * sample_rate;
        if !(1.0..=LONGEST_FRAMES as f64).contains(&frames) {
            return Err(format!(
                "{} beats: a render lasts up to {LONGEST_FRAMES} frames, {:.0} s at this rate",
                self.beats,
                LONGEST_FRAMES as f64 / sample_rate
            ));
        }
        Ok(())
    }
}

/// `sound` playing `score`, one channel: the plugin gives the same in each of its two.
pub fn render(sound: &Params, score: &Score, sample_rate: f32) -> Vec<f32> {
    let rate = f64::from(sample_rate);
    let patch = sound.patch();
    let events = score.events(rate);
    let mut events = events.iter().peekable();
    // With the sound's drawn waves, which are no parameters.
    let mut engine = Engine::with_drawn_waves(sample_rate, Arc::clone(sound.drawn_waves()));
    let mut out = vec![0.0; score.frames(rate)];
    let mut block_start = 0;
    while block_start < out.len() {
        let block_end = (block_start + BLOCK).min(out.len());
        engine.set_patch(&patch);
        engine.set_transport(&Transport {
            tempo: Some(score.tempo),
            tempo_step: 0.0,
            beats: Some(host_position(
                block_start as f64 * score.tempo / 60.0 / rate,
            )),
        });
        // As the plugin takes a host's events: those of a frame, then the patch again, then the
        // samples up to the next event.
        let mut at = block_start;
        loop {
            while let Some(timed) = events.next_if(|e| e.frame <= at) {
                match timed.event {
                    Event::On { key, velocity } => engine.note_on(key, velocity),
                    Event::Off { key } => engine.note_off(key),
                }
            }
            engine.set_patch(&patch);
            let until = events
                .peek()
                .map_or(block_end, |e| e.frame.clamp(at + 1, block_end));
            engine.render(&mut out[at..until]);
            if until == block_end {
                break;
            }
            at = until;
        }
        block_start = block_end;
    }
    out
}

/// A host tells the song's position in CLAP's fixed point, in steps of 2^-31 beats.
fn host_position(beats: f64) -> f64 {
    const STEPS: f64 = (1u64 << 31) as f64;
    (beats * STEPS).round() / STEPS
}
