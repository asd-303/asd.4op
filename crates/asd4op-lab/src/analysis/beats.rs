//! The tempo and the beats, from where the low end rises: the kick, in the music this is for.

use super::signal::low_pass;

/// The low end, below this, is where kick and bass are.
const LOW_END_HZ: f64 = 200.0;
/// Onsets are measured this many times a second.
const FRAMES_A_SECOND: f64 = 400.0;
/// The level is measured over this long.
const LEVEL_WINDOW_S: f64 = 0.02;
/// The tempos looked for. Half or double of one is outside, so neither is taken by mistake.
const SLOWEST: f64 = 90.0;
const FASTEST: f64 = 180.0;
/// A beat is moved to the strongest onset within this part of a beat around where it is due.
const REACH: f64 = 1.0 / 8.0;
/// A beat has a kick if its onset is this strong, against the onsets of the steadiest beats.
const KICK_SHARE: f64 = 0.3;

/// How much the low end rises in each frame of [`Onsets::hop`] samples, and over the length of
/// [`LEVEL_WINDOW_S`] up to each frame.
pub(super) struct Onsets {
    pub hop: usize,
    pub strength: Vec<f64>,
    pub rise: Vec<f64>,
    /// [`LEVEL_WINDOW_S`] in frames.
    pub window: usize,
}

impl Onsets {
    pub fn of(samples: &[f32], sample_rate: f64) -> Self {
        let hop = (sample_rate / FRAMES_A_SECOND).round().max(1.0) as usize;
        let low = low_pass(samples, sample_rate, LOW_END_HZ);
        let energy: Vec<f64> = low
            .chunks(hop)
            .map(|frame| frame.iter().map(|s| s * s).sum::<f64>())
            .collect();
        // The level over the frames of a window as long as a period of the lowest notes, so that
        // it does not rise and fall with the wave itself.
        let window = (LEVEL_WINDOW_S * FRAMES_A_SECOND).round() as usize;
        let mut sum = 0.0;
        let level: Vec<f64> = (0..energy.len())
            .map(|n| {
                sum += energy[n];
                if n >= window {
                    sum -= energy[n - window];
                }
                (sum.max(0.0) / (window * hop) as f64).sqrt()
            })
            .collect();
        let mut strength = vec![0.0; level.len()];
        for (n, pair) in level.windows(2).enumerate() {
            strength[n + 1] = (pair[1] - pair[0]).max(0.0);
        }
        let rise = (0..level.len())
            .map(|n| (level[n] - n.checked_sub(window).map_or(0.0, |m| level[m])).max(0.0))
            .collect();
        Self {
            hop,
            strength,
            rise,
            window,
        }
    }

    fn near(&self, frame: f64) -> f64 {
        let at = frame.round() as usize;
        let lo = at.saturating_sub(1);
        let hi = (at + 2).min(self.rise.len());
        self.rise
            .get(lo..hi)
            .map_or(0.0, |s| s.iter().copied().fold(0.0, f64::max))
    }
}

/// The beat's length in frames, from how alike the onsets are to themselves a beat later.
pub(super) fn period(onsets: &Onsets, sample_rate: f64) -> Result<f64, String> {
    let frames_a_beat = |tempo: f64| 60.0 * sample_rate / (tempo * onsets.hop as f64);
    let shortest = frames_a_beat(FASTEST).floor().max(2.0) as usize;
    let longest = frames_a_beat(SLOWEST).ceil() as usize;
    let s = &onsets.strength;
    if s.len() < 4 * longest {
        return Err("too short to find the tempo: at least four beats are needed".into());
    }
    let mean = s.iter().sum::<f64>() / s.len() as f64;
    let likeness = |lag: usize| {
        let sum: f64 = s
            .iter()
            .zip(&s[lag..])
            .map(|(a, b)| (a - mean) * (b - mean))
            .sum();
        sum / (s.len() - lag) as f64
    };
    let likenesses: Vec<f64> = (shortest - 1..=longest + 1).map(likeness).collect();
    let best = (1..likenesses.len() - 1)
        .max_by(|&a, &b| likenesses[a].total_cmp(&likenesses[b]))
        .ok_or("no beat found")?;
    if likenesses[best] <= 0.0 {
        return Err("no beat found: nothing in the low end repeats".into());
    }
    // Between frames, where a parabola through the best three has its top.
    let (a, b, c) = (likenesses[best - 1], likenesses[best], likenesses[best + 1]);
    let curve = a - 2.0 * b + c;
    let shift = if curve < 0.0 {
        0.5 * (a - c) / curve
    } else {
        0.0
    };
    Ok((shortest - 1 + best) as f64 + shift.clamp(-0.5, 0.5))
}

/// One beat: its frame, and whether a kick was found on it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Beat {
    pub frame: f64,
    pub kick: bool,
}

/// Every beat, in order, a `period` of frames apart where no kick moves it.
///
/// It starts from the eight beats in a row with the strongest kicks, and goes from there both
/// ways. Where a kick is near the next beat, the beat is put on it, so that a tempo that is a
/// little off does not drift away from a long track.
pub(super) fn track(onsets: &Onsets, period: f64) -> Result<Vec<Beat>, String> {
    let n = onsets.strength.len();
    if period < 2.0 || (n as f64) < 2.0 * period {
        return Err("too short to find the beats: at least two are needed".into());
    }
    let row = (((n - 1) as f64 / period).floor() as usize + 1).min(8);
    let last_start = (n - 1) as f64 - (row - 1) as f64 * period;
    let comb = |start: f64| {
        (0..row)
            .map(|k| onsets.near(start + k as f64 * period))
            .sum::<f64>()
    };
    let anchor = (0..=last_start.floor() as usize)
        .max_by(|&a, &b| comb(a as f64).total_cmp(&comb(b as f64)))
        .unwrap_or(0);
    let threshold = KICK_SHARE * comb(anchor as f64) / row as f64;
    if threshold <= 0.0 {
        return Err("no beat found: the low end never rises".into());
    }

    let snap = |due: f64| {
        let lo = (due - REACH * period).round().max(0.0) as usize;
        let hi = ((due + REACH * period).round() as usize).min(n - 1);
        let strongest = (lo..=hi).max_by(|&a, &b| onsets.rise[a].total_cmp(&onsets.rise[b]));
        match strongest {
            Some(at) if onsets.rise[at] >= threshold => Beat {
                frame: at as f64,
                kick: true,
            },
            _ => Beat {
                frame: due,
                kick: false,
            },
        }
    };
    let first = snap(anchor as f64);
    let mut beats = vec![first];
    let mut at = first.frame;
    while at - period >= 0.0 {
        let beat = snap(at - period);
        beats.push(beat);
        at = beat.frame;
    }
    beats.reverse();
    let mut at = first.frame;
    while at + period < n as f64 {
        let beat = snap(at + period);
        beats.push(beat);
        at = beat.frame;
    }
    // The rise over a window is largest a window after the onset.
    let window = onsets.window as f64;
    Ok(beats
        .into_iter()
        .map(|beat| Beat {
            frame: beat.frame - window,
            ..beat
        })
        .collect())
}
