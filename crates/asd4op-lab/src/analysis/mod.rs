//! Measures a sound or a whole track: its tempo and beats, its kick, and the bass between the
//! kicks. What it prints is a few lines of numbers; [`Analysis::report`] has the rest.

mod bass;
mod beats;
mod kick;
mod signal;

pub use bass::LEVEL_TIMES_MS as BASS_LEVEL_TIMES_MS;
pub use bass::{Bass, HARMONICS, Note as BassNote};
pub use kick::{BAND_EDGES, Kick, LEVEL_TIMES_MS as KICK_LEVEL_TIMES_MS, PITCH_TIMES_MS, Period};

use crate::wav::Audio;
use beats::{Onsets, period, track};
use signal::{line, undelayed_low_pass};
use std::fmt::Write;

/// Below this the low end cannot be told apart from the rest.
const LOWEST_SAMPLE_RATE: u32 = 8_000;
/// The tempos that may be given or found in a file name.
pub const TEMPOS: std::ops::RangeInclusive<f64> = 40.0..=300.0;

/// The pitch of the kick is measured below this, so that clicks and hats do not count.
const KICK_LOW_HZ: f64 = 2_000.0;
const BASS_PITCH_HZ: f64 = 250.0;
const BASS_LEVEL_HZ: f64 = 1_000.0;
/// The kick is measured until this long before the first bass note.
const BEFORE_BASS_S: f64 = 0.003;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TempoFrom {
    Measured,
    Given,
    FileName,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    pub tempo: f64,
    pub tempo_from: TempoFrom,
    /// Every beat, in seconds from the start.
    pub beats: Vec<f64>,
    /// Beats with a kick on them.
    pub kick_beats: usize,
    pub kick: Option<Kick>,
    pub bass: Option<Bass>,
    /// Without a kick or a bass, why it could not be measured, in a few words.
    pub why_no_kick: Option<String>,
    pub why_no_bass: Option<String>,
}

/// Measures `audio`. With a `tempo`, only the beats are looked for.
pub fn analyse(audio: &Audio, tempo: Option<f64>) -> Result<Analysis, String> {
    if audio.sample_rate < LOWEST_SAMPLE_RATE {
        return Err(format!(
            "a sample rate of {} Hz is too low to measure: at least {LOWEST_SAMPLE_RATE}",
            audio.sample_rate
        ));
    }
    if let Some(tempo) = tempo
        && !TEMPOS.contains(&tempo)
    {
        return Err(format!(
            "a tempo of {tempo} bpm: it may be from {} to {}",
            TEMPOS.start(),
            TEMPOS.end()
        ));
    }
    let samples = &audio.samples;
    if samples.iter().all(|s| s.abs() < 1e-6) {
        return Err("the sound is silent".into());
    }
    let rate = f64::from(audio.sample_rate);
    let onsets = Onsets::of(samples, rate);
    let hop = onsets.hop as f64;
    let frames = match tempo {
        Some(tempo) => 60.0 * rate / (tempo * hop),
        None => period(&onsets, rate)?,
    };
    let grid = track(&onsets, frames)?;
    let kick_beats = grid.iter().filter(|b| b.kick).count();
    let beat_s = frames * hop / rate;

    // Where the kicks start, to a few milliseconds: lining them up finds it to the sample.
    let onset_samples: Vec<f64> = grid
        .iter()
        .filter(|b| b.kick)
        .map(|b| b.frame * hop)
        .collect();
    // The kicks are lined up below 2 kHz, where clicks and hats do not count; the filtered sound
    // is not kept, as a whole track takes a lot of memory.
    let kick_low = undelayed_low_pass(samples, rate, KICK_LOW_HZ);
    let averaged = kick::average(samples, &kick_low, rate, &onset_samples, beat_s);
    drop(kick_low);
    let starts = averaged
        .as_ref()
        .map_or(onset_samples, |a| a.starts.clone());
    let slots = bass::slots(&onsets, &starts, frames);
    let until = slots.first().map(|slot| slot * beat_s - BEFORE_BASS_S);
    let kick = match averaged {
        Some(averaged) => kick::measure(&averaged, rate, until),
        None if kick_beats == 0 => Err("no beat has a kick".into()),
        None => Err("the kicks are too quiet to line up".into()),
    };

    // Each beat with a kick where the kick starts, the others where the kicks around them say.
    let numbered: Vec<(f64, f64)> = grid
        .iter()
        .enumerate()
        .filter(|(_, beat)| beat.kick)
        .map(|(number, _)| number as f64)
        .zip(starts.iter().copied())
        .collect();
    let fitted = line(&numbered).filter(|(_, slope)| *slope > 0.0);
    let tempo_found = match (tempo, fitted) {
        (Some(tempo), _) => tempo,
        (None, Some((_, slope))) => 60.0 * rate / slope,
        (None, None) => 60.0 * rate / (frames * hop),
    };
    let mut kick_starts = starts.iter();
    let beats = grid
        .iter()
        .enumerate()
        .map(|(number, beat)| {
            let sample = match (beat.kick, fitted) {
                (true, _) => kick_starts.next().copied().unwrap_or(beat.frame * hop),
                (false, Some((start, slope))) => start + number as f64 * slope,
                (false, None) => beat.frame * hop,
            };
            sample / rate
        })
        .collect();

    let bass = match &kick {
        Ok(kick) => {
            let sound = bass::Sound {
                samples,
                pitch_low: &undelayed_low_pass(samples, rate, BASS_PITCH_HZ),
                level_low: &undelayed_low_pass(samples, rate, BASS_LEVEL_HZ),
                sample_rate: rate,
            };
            bass::measure(&sound, &starts, beat_s * rate, &slots, kick.peak)
        }
        Err(_) => Err("there is no kick to measure it against".into()),
    };
    Ok(Analysis {
        tempo: tempo_found,
        tempo_from: if tempo.is_some() {
            TempoFrom::Given
        } else {
            TempoFrom::Measured
        },
        beats,
        kick_beats,
        why_no_kick: kick.as_ref().err().cloned(),
        why_no_bass: bass.as_ref().err().cloned(),
        kick: kick.ok(),
        bass: bass.ok(),
    })
}

/// The tempo in a file name such as `loop 145bpm.wav` or `Loop_138.5_BPM`.
pub fn tempo_in_name(name: &str) -> Option<f64> {
    let lower = name.to_lowercase();
    lower.match_indices("bpm").find_map(|(at, _)| {
        let before = lower[..at].trim_end_matches([' ', '_', '-']);
        let digits = before.len()
            - before
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .count();
        let tempo: f64 = before[digits..].trim_start_matches('.').parse().ok()?;
        TEMPOS.contains(&tempo).then_some(tempo)
    })
}

/// A number, or `-` where there is none.
fn or_dash(value: Option<f64>, decimals: usize) -> String {
    value.map_or("-".into(), |v| format!("{v:.decimals$}"))
}

fn times(times: &[f64]) -> String {
    times
        .iter()
        .map(|t| format!("{t:.0}"))
        .collect::<Vec<_>>()
        .join("/")
}

fn several(values: impl IntoIterator<Item = Option<f64>>, decimals: usize) -> String {
    let all: Vec<String> = values.into_iter().map(|v| or_dash(v, decimals)).collect();
    all.join(" ")
}

/// Why something is missing, or nothing where it is not known.
fn why(reason: &Option<String>) -> &str {
    reason.as_deref().unwrap_or("not measured")
}

/// The name of a key, where 60 is C4.
pub fn key_name(key: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(key % 12)],
        i32::from(key / 12) - 1
    )
}

impl Analysis {
    /// A few short lines of numbers.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        let from = match self.tempo_from {
            TempoFrom::Measured => "measured",
            TempoFrom::Given => "given",
            TempoFrom::FileName => "from the file name",
        };
        let first = self.beats.first().copied().unwrap_or(0.0);
        let _ = writeln!(
            out,
            "tempo {:.2} bpm ({from}), {} beats, {} with a kick, the first at {first:.3} s",
            self.tempo,
            self.beats.len(),
            self.kick_beats
        );
        match &self.kick {
            Some(k) => {
                let _ = writeln!(
                    out,
                    "kick pitch {:.1} -> {:.1} Hz, drop {:.1} st, half in {} ms, within 1 st at {} ms",
                    k.start_hz,
                    k.end_hz,
                    k.drop_st,
                    or_dash(k.half_ms, 1),
                    or_dash(k.settled_ms, 1)
                );
                let _ = writeln!(
                    out,
                    "kick pitch at {} ms: {} Hz",
                    times(&PITCH_TIMES_MS),
                    several(k.pitch_hz, 1)
                );
                let _ = writeln!(
                    out,
                    "kick peak {:.1} dBFS, length {:.0} ms, level at {} ms: {} dB",
                    k.peak_dbfs,
                    k.length_ms,
                    times(&KICK_LEVEL_TIMES_MS),
                    several(k.levels_db, 1)
                );
                let _ = writeln!(
                    out,
                    "kick energy <60/60-120/120-250/250-1k/>1k Hz: {} dB",
                    several(k.bands_db.map(Some), 1)
                );
            }
            None => {
                let _ = writeln!(out, "kick none found: {}", why(&self.why_no_kick));
            }
        }
        match &self.bass {
            Some(b) => {
                let _ = writeln!(
                    out,
                    "bass {} a beat at {}, {:.1} Hz ({} in {:.0} %), length {:.0} ms, {:.1} dB to the kick",
                    b.slots.len(),
                    several(b.slots.iter().map(|s| Some(*s)), 2),
                    b.hz,
                    key_name(b.key),
                    100.0 * b.key_share,
                    b.length_ms,
                    b.level_db
                );
                let _ = writeln!(
                    out,
                    "bass level at {} ms: {} dB; harmonics 2-8: {} dB; brightness {:.2}",
                    times(&BASS_LEVEL_TIMES_MS),
                    several(b.levels_db, 1),
                    several(b.harmonics_db.map(Some), 0),
                    b.brightness
                );
            }
            None => {
                let _ = writeln!(out, "bass none found: {}", why(&self.why_no_bass));
            }
        }
        out
    }

    /// The summary, then every beat, the kick's pitch and level period by period, and every
    /// bass note.
    pub fn report(&self) -> String {
        let mut out = self.summary();
        out.push_str("\nbeats, in seconds\n");
        for beat in &self.beats {
            let _ = writeln!(out, "{beat:.4}");
        }
        if let Some(kick) = &self.kick {
            let _ = writeln!(out, "\nkick, {} averaged: ms, Hz, dB", kick.count);
            for p in &kick.periods {
                let _ = writeln!(out, "{:.2} {:.2} {:.1}", p.ms, p.hz, p.level_db);
            }
        }
        if let Some(bass) = &self.bass {
            out.push_str("\nbass notes: s, Hz, peak dBFS, length ms\n");
            for n in &bass.notes {
                let _ = writeln!(
                    out,
                    "{:.4} {:.2} {:.1} {:.0}",
                    n.at_s, n.hz, n.peak_dbfs, n.length_ms
                );
            }
        }
        out
    }
}
