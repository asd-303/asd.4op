//! The bass between the kicks: where in the beat its notes start, found from the low end's
//! onsets averaged over the beats, and each note measured by itself.

use super::beats::Onsets;
use super::signal::{db, interpolate, key_of, median, power_spectrum};

/// A note starts where the averaged onsets rise at least this much against the kick's.
const NOTE_SHARE: f64 = 0.1;
/// Bass notes start after this part of the beat, and before this one.
const FIRST_PLACE: f64 = 0.12;
const LAST_PLACE: f64 = 0.95;
/// The pitches looked for, in hertz.
const LOWEST_HZ: f64 = 30.0;
const HIGHEST_HZ: f64 = 300.0;
/// How like itself a period later a sound must be to have a pitch, from 0 to 1 (exactly).
const LIKENESS: f64 = 0.8;
/// The pitch is the shortest lag that is this share as like as the most alike.
const NEARLY: f64 = 0.9;
/// A note quieter than this against the kick is no note.
const QUIETEST_DB: f64 = -40.0;
/// A note lasts until it is this far below its peak.
const LENGTH_DB: f64 = -20.0;
/// Most notes measured. More only take longer.
const MOST_NOTES: usize = 1024;

pub const LEVEL_TIMES_MS: [f64; 4] = [10.0, 25.0, 50.0, 75.0];
/// The harmonics of [`Bass::harmonics_db`].
pub const HARMONICS: std::ops::RangeInclusive<usize> = 2..=8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// Where the note starts, in seconds.
    pub at_s: f64,
    pub hz: f64,
    /// Peak, in dB of full scale.
    pub peak_dbfs: f64,
    pub length_ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bass {
    /// Where its notes start in a beat, from 0 (the beat) to 1 (the next).
    pub slots: Vec<f64>,
    /// The median pitch.
    pub hz: f64,
    /// The key that most notes are nearest to, and the share of notes on it.
    pub key: u8,
    pub key_share: f64,
    pub length_ms: f64,
    /// Peak against the kick's.
    pub level_db: f64,
    /// At [`LEVEL_TIMES_MS`] from the start, against the note's peak.
    pub levels_db: [Option<f64>; 4],
    /// [`HARMONICS`], against the first.
    pub harmonics_db: [f64; 7],
    /// The harmonic that the power is centred on: 1 for a sine, more for a brighter sound.
    pub brightness: f64,
    pub notes: Vec<Note>,
}

/// Where in a beat the bass notes start: the places where the low end rises again after the
/// kick, on average over the beats. `starts` are where the kicks start, in samples, and `period`
/// is the beat's length in frames of the onsets.
///
/// The rise over a window is measured, not from one frame to the next: a low note held makes
/// its level ripple from frame to frame, and a frame's ripple would be taken for a note.
pub(super) fn slots(onsets: &Onsets, starts: &[f64], period: f64) -> Vec<f64> {
    let length = period.round() as usize;
    let window = onsets.window;
    let mut profile = vec![0.0; length + window];
    let mut count = 0.0;
    for start in starts {
        let start = (start / onsets.hop as f64).floor() as usize;
        if let Some(frames) = onsets.rise.get(start..start + length + window) {
            for (sum, s) in profile.iter_mut().zip(frames) {
                *sum += s;
            }
            count += 1.0;
        }
    }
    if count == 0.0 {
        return Vec::new();
    }
    // The rise over a window is largest a window after the note starts.
    let first = ((FIRST_PLACE * period).round() as usize).min(length) + window;
    let last = ((LAST_PLACE * period).round() as usize).min(length) + window;
    let kick = profile[..first].iter().fold(0.0, |m: f64, s| m.max(*s));
    let reach = ((period / 16.0).round() as usize).max(1);
    (first..last)
        .filter(|&n| {
            let around = n.saturating_sub(reach)..(n + reach + 1).min(profile.len());
            profile[n] >= NOTE_SHARE * kick
                && profile[n] > 0.0
                && around.clone().all(|m| match m.cmp(&n) {
                    std::cmp::Ordering::Less => profile[m] < profile[n],
                    _ => profile[m] <= profile[n],
                })
        })
        .map(|n| (n - window) as f64 / period)
        .collect()
}

/// The sound, and the parts of it that the bass is measured in: `pitch_low` is the sound below
/// 250 Hz and `level_low` below 1 kHz, neither delayed.
pub(super) struct Sound<'a> {
    pub samples: &'a [f32],
    pub pitch_low: &'a [f64],
    pub level_low: &'a [f64],
    pub sample_rate: f64,
}

/// `starts` are where the kicks start, in samples, `period` is the beat in samples, `slots` come
/// from [`slots`] and `kick` is the peak of the kick. Without a bass, why there is none.
pub(super) fn measure(
    sound: &Sound,
    starts: &[f64],
    period: f64,
    slots: &[f64],
    kick: f64,
) -> Result<Bass, String> {
    if slots.is_empty() {
        return Err("nothing starts between the kicks".into());
    }
    let rate = sound.sample_rate;
    let every = (starts.len() * slots.len()).div_ceil(MOST_NOTES).max(1);
    let mut notes = Vec::new();
    let mut harmonics: Vec<Vec<f64>> = vec![Vec::new(); HARMONICS.count()];
    let mut levels: Vec<Vec<f64>> = vec![Vec::new(); LEVEL_TIMES_MS.len()];
    let mut peaks = Vec::new();
    let mut missed = Vec::new();
    for &start in starts.iter().step_by(every) {
        for (place, slot) in slots.iter().enumerate() {
            let end_place = slots.get(place + 1).copied().unwrap_or(1.0);
            let from = (start + slot * period).round() as usize;
            let to = (start + end_place * period - 0.002 * rate).round() as usize;
            if to <= from || to > sound.samples.len() {
                continue;
            }
            let measured = match note(sound, from, to, kick) {
                Ok(measured) => measured,
                Err(why) => {
                    missed.push(why);
                    continue;
                }
            };
            for (all, level) in levels.iter_mut().zip(measured.levels) {
                all.extend(level);
            }
            for (all, h) in harmonics.iter_mut().zip(measured.harmonics) {
                all.push(h);
            }
            peaks.push(measured.peak);
            notes.push(Note {
                at_s: from as f64 / rate,
                hz: measured.hz,
                peak_dbfs: db(measured.peak),
                length_ms: measured.length_ms,
            });
        }
    }
    if notes.is_empty() {
        let most = [Missed::Short, Missed::NoPitch, Missed::Quiet]
            .into_iter()
            .max_by_key(|m| missed.iter().filter(|n| *n == m).count())
            .filter(|m| missed.contains(m));
        return Err(most.map_or(NO_NOTE.into(), Missed::reason));
    }
    let mut keys: Vec<u8> = notes
        .iter()
        .map(|n| key_of(n.hz).round().clamp(0.0, 127.0) as u8)
        .collect();
    keys.sort_unstable();
    let (key, on_key) = keys
        .chunk_by(|a, b| a == b)
        .map(|run| (run[0], run.len()))
        .max_by_key(|&(_, count)| count)
        .ok_or(NO_NOTE)?;
    let harmonics_db: [f64; 7] =
        std::array::from_fn(|n| median(&mut harmonics[n]).unwrap_or(f64::NEG_INFINITY));
    let brightness = {
        let powers: Vec<f64> = std::iter::once(1.0)
            .chain(harmonics_db.iter().map(|d| 10f64.powf(d / 10.0)))
            .collect();
        let total: f64 = powers.iter().sum();
        powers
            .iter()
            .enumerate()
            .map(|(n, p)| (n + 1) as f64 * p)
            .sum::<f64>()
            / total
    };
    Ok(Bass {
        slots: slots.to_vec(),
        hz: median(&mut notes.iter().map(|n| n.hz).collect::<Vec<_>>()).ok_or(NO_NOTE)?,
        key,
        key_share: on_key as f64 / notes.len() as f64,
        length_ms: median(&mut notes.iter().map(|n| n.length_ms).collect::<Vec<_>>())
            .ok_or(NO_NOTE)?,
        level_db: db(median(&mut peaks).ok_or(NO_NOTE)? / kick),
        levels_db: std::array::from_fn(|n| median(&mut levels[n])),
        harmonics_db,
        brightness,
        notes,
    })
}

/// Why a bass is missing when no note could be measured at all.
const NO_NOTE: &str = "no whole note between the kicks";

/// Why a note was not measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Missed {
    /// Shorter than two periods of the lowest pitch.
    Short,
    NoPitch,
    /// More than [`QUIETEST_DB`] below the kick.
    Quiet,
}

impl Missed {
    fn reason(self) -> String {
        match self {
            Self::Short => "the notes between the kicks are too short to have a pitch".into(),
            Self::NoPitch => "the notes between the kicks have no clear pitch".into(),
            Self::Quiet => format!(
                "the notes between the kicks are more than {:.0} dB below the kick",
                -QUIETEST_DB
            ),
        }
    }
}

struct Measured {
    hz: f64,
    peak: f64,
    length_ms: f64,
    levels: [Option<f64>; 4],
    harmonics: [f64; 7],
}

fn note(sound: &Sound, from: usize, to: usize, kick: f64) -> Result<Measured, Missed> {
    let rate = sound.sample_rate;
    let step = ((rate / 2000.0).floor() as usize).max(1);
    let low: Vec<f64> = sound.pitch_low[from..to]
        .iter()
        .step_by(step)
        .copied()
        .collect();
    let hz = pitch(&low, rate / step as f64)?;
    let level = &sound.level_low[from..to];
    let peak = level.iter().fold(0.0, |m: f64, s| m.max(s.abs()));
    if db(peak / kick) < QUIETEST_DB {
        return Err(Missed::Quiet);
    }
    // The level of one period around each millisecond.
    let period = (rate / hz).round() as usize;
    let half = period / 2;
    let millisecond = (rate / 1000.0).max(1.0);
    let mut envelope = Vec::new();
    let mut at = half as f64;
    while (at as usize) + half < level.len() {
        let middle = at as usize;
        let window = &level[middle - half..middle + half.max(1)];
        let rms = (window.iter().map(|s| s * s).sum::<f64>() / window.len() as f64).sqrt();
        envelope.push((at / rate * 1000.0, rms));
        at += millisecond;
    }
    let loudest = envelope.iter().fold(0.0, |m: f64, p| m.max(p.1));
    if loudest <= 0.0 {
        return Err(Missed::Quiet);
    }
    let loudest_at = envelope.iter().position(|p| p.1 == loudest).unwrap_or(0);
    let length_ms = envelope[loudest_at..]
        .iter()
        .find(|p| db(p.1 / loudest) < LENGTH_DB)
        .map_or((to - from) as f64 / rate * 1000.0, |p| p.0);

    let raw: Vec<f64> = sound.samples[from..to]
        .iter()
        .map(|&s| f64::from(s))
        .collect();
    let power = power_spectrum(&raw, true);
    let bin_hz = rate / (2 * (power.len() - 1)) as f64;
    let reach = ((0.3 * hz / bin_hz).round() as usize).max(1);
    let harmonic = |h: usize| {
        let centre = (h as f64 * hz / bin_hz).round() as usize;
        power
            .get(centre.saturating_sub(reach)..(centre + reach + 1).min(power.len()))
            .map_or(0.0, |bins| bins.iter().fold(0.0, |m: f64, p| m.max(*p)))
    };
    let first = harmonic(1).max(1e-30);
    let mut harmonics = [0.0; 7];
    for (out, h) in harmonics.iter_mut().zip(HARMONICS) {
        *out = 10.0 * (harmonic(h) / first).max(1e-12).log10();
    }
    Ok(Measured {
        hz,
        peak,
        length_ms,
        levels: LEVEL_TIMES_MS.map(|t| interpolate(&envelope, t).map(|l| db(l / loudest))),
        harmonics,
    })
}

/// The pitch of a short sound: the shortest lag at which it is nearly as like itself as it gets.
/// Each lag is compared in proportion to the level, so that a note that fades is still like
/// itself, and the shortest is taken so that a pitch is not taken for the octave below it. A
/// note's sound changes as it goes, so the pitch is taken where it is most like itself over the
/// length of the lowest pitch.
fn pitch(samples: &[f64], rate: f64) -> Result<f64, Missed> {
    let shortest = (rate / HIGHEST_HZ).floor().max(1.0) as usize;
    let longest = (rate / LOWEST_HZ).ceil() as usize;
    let width = longest;
    let last_start = samples
        .len()
        .checked_sub(width + longest + 2)
        .ok_or(Missed::Short)?;
    let energy = |from: usize| {
        samples[from..from + width]
            .iter()
            .map(|s| s * s)
            .sum::<f64>()
    };
    let likeness_from = |start: usize| -> Vec<f64> {
        let first = energy(start);
        (0..=longest + 1)
            .map(|lag| {
                let product: f64 = (start..start + width)
                    .map(|n| samples[n] * samples[n + lag])
                    .sum();
                let scale = (first * energy(start + lag)).sqrt();
                if scale > 0.0 { product / scale } else { 0.0 }
            })
            .collect()
    };
    let most_alike = |likeness: &[f64]| {
        likeness[shortest..=longest]
            .iter()
            .fold(0.0, |m: f64, l| m.max(*l))
    };
    let likeness = (0..=last_start)
        .step_by((longest / 4).max(1))
        .map(likeness_from)
        .max_by(|a, b| most_alike(a).total_cmp(&most_alike(b)))
        .ok_or(Missed::Short)?;
    let best = most_alike(&likeness);
    if best < LIKENESS {
        return Err(Missed::NoPitch);
    }
    let lag = (shortest..=longest)
        .find(|&lag| {
            likeness[lag] >= NEARLY * best
                && likeness[lag] >= likeness[lag - 1]
                && likeness[lag] >= likeness[lag + 1]
        })
        .ok_or(Missed::NoPitch)?;
    let (a, b, c) = (likeness[lag - 1], likeness[lag], likeness[lag + 1]);
    let curve = a - 2.0 * b + c;
    let shift = if curve < 0.0 {
        0.5 * (a - c) / curve
    } else {
        0.0
    };
    Ok(rate / (lag as f64 + shift.clamp(-0.5, 0.5)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pitch_of_a_fading_note_with_a_strong_second_harmonic() {
        let rate = 2000.0;
        let samples: Vec<f64> = (0..200)
            .map(|n| {
                let t = n as f64 / rate;
                let fade = (-t / 0.02).exp();
                fade * ((std::f64::consts::TAU * 55.0 * t).sin()
                    + 0.8 * (std::f64::consts::TAU * 110.0 * t).sin())
            })
            .collect();
        let hz = pitch(&samples, rate).unwrap();
        assert!((hz - 55.0).abs() < 0.3, "{hz}");
    }
}
