//! The kick: cut out on every beat that has one, lined up to the sample and averaged, so that
//! what is not the kick fades out. Its pitch is measured from one period to the next.

use super::signal::{db, interpolate, key_of, line, median, power_spectrum};

/// Before the beat's onset, as found in the low end, the cut starts this early.
const BEFORE_S: f64 = 0.04;
/// The longest cut, in seconds; at most a beat.
const LONGEST_S: f64 = 0.6;
/// How far a kick may be moved to line up with the others.
const SHIFT_S: f64 = 0.025;
/// The part of the cut, around the onset, that is lined up: before it and after it.
const MATCH_BEFORE_S: f64 = 0.01;
const MATCH_AFTER_S: f64 = 0.06;
/// The kick starts where it first reaches this share of its peak; back from there to where it
/// leaves zero.
const START_SHARE: f64 = 0.1;
/// The level before and after each sample is compared over this long, to find where the kick
/// comes in.
const JUMP_S: f64 = 0.01;
/// Periods quieter than this, below the peak, are not measured.
const QUIETEST_DB: f64 = -40.0;
/// The kick lasts until it is this far below its peak.
const LENGTH_DB: f64 = -20.0;
/// The start of the pitch is found from the first periods that are at least this many semitones
/// above the end, and at most this many of them.
const FALLING_ST: f64 = 0.5;
const FALLING_PERIODS: usize = 8;
/// A period this much higher than the lowest before it, a semitone, is no longer the kick.
const RISE: f64 = 1.059_463;
/// The pitch is measured over at least this many periods.
const FEWEST_PERIODS: usize = 4;

pub const PITCH_TIMES_MS: [f64; 4] = [5.0, 10.0, 20.0, 40.0];
pub const LEVEL_TIMES_MS: [f64; 5] = [10.0, 25.0, 50.0, 100.0, 200.0];
/// The edges of the bands of [`Kick::bands_db`], in hertz.
pub const BAND_EDGES: [f64; 4] = [60.0, 120.0, 250.0, 1000.0];

/// One period of the averaged kick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Period {
    /// From the start of the kick to the middle of the period.
    pub ms: f64,
    pub hz: f64,
    /// Against the loudest period.
    pub level_db: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kick {
    /// Where the pitch starts, from how it falls in the first periods.
    pub start_hz: f64,
    /// Where it settles.
    pub end_hz: f64,
    pub drop_st: f64,
    /// When it has fallen half of its drop, in semitones.
    pub half_ms: Option<f64>,
    /// When it is less than a semitone from where it ends.
    pub settled_ms: Option<f64>,
    /// At [`PITCH_TIMES_MS`].
    pub pitch_hz: [Option<f64>; 4],
    /// Peak of the averaged kick, in dB of full scale.
    pub peak_dbfs: f64,
    /// At [`LEVEL_TIMES_MS`], against the loudest period.
    pub levels_db: [Option<f64>; 5],
    /// Until [`LENGTH_DB`] below the loudest period, or until the bass comes in.
    pub length_ms: f64,
    /// The share of the kick's energy below, between and above [`BAND_EDGES`], in dB.
    pub bands_db: [f64; 5],
    /// The kicks averaged.
    pub count: usize,
    pub periods: Vec<Period>,
    /// The loudest period's peak, for the level of the bass against it.
    pub(super) peak: f64,
}

/// The kicks, lined up and averaged.
pub(super) struct Averaged {
    /// Below 2 kHz, and all of it.
    low: Vec<f64>,
    raw: Vec<f64>,
    /// Where in the average the kick starts.
    start: f64,
    count: usize,
    /// Where each kick starts in the sound, in samples, for each onset it was cut at.
    pub starts: Vec<f64>,
}

/// The sample at `at`, and silence outside the signal.
fn sample(signal: &[f64], at: isize) -> f64 {
    usize::try_from(at)
        .ok()
        .and_then(|at| signal.get(at))
        .copied()
        .unwrap_or(0.0)
}

/// `onsets` are the samples near which the kicks start; `low` is the sound below 2 kHz, not
/// delayed.
pub(super) fn average(
    samples: &[f32],
    low: &[f64],
    sample_rate: f64,
    onsets: &[f64],
    beat_s: f64,
) -> Option<Averaged> {
    let seconds = |s: f64| (s * sample_rate).round() as isize;
    let before = seconds(BEFORE_S);
    let length = (seconds(LONGEST_S.min(beat_s)).max(before + 1)) as usize;
    let reach = seconds(SHIFT_S);
    let matched = (before - seconds(MATCH_BEFORE_S)).max(0) as usize
        ..((before + seconds(MATCH_AFTER_S)) as usize).min(length);
    let cuts: Vec<isize> = onsets
        .iter()
        .map(|&onset| onset.round() as isize - before)
        .collect();
    let middle = *cuts.get(cuts.len() / 2)?;

    let mut reference: Vec<f64> = (0..length)
        .map(|n| sample(low, middle + n as isize))
        .collect();
    let mut shifts = vec![0isize; cuts.len()];
    // Coarse steps of an eighth of a millisecond find each kick; the second time round, against
    // the average, each one is moved to the sample.
    let coarse = seconds(0.000_125).max(1);
    for (around, reach, step) in [(false, reach, coarse), (true, coarse, 1)] {
        for (by, &cut) in shifts.iter_mut().zip(&cuts) {
            let from = if around { *by } else { 0 };
            *by = best_shift(&reference, low, cut, &matched, from, reach, step);
        }
        reference = sum(|at| sample(low, at), &cuts, &shifts, length);
    }
    let raw = |at: isize| {
        let at = usize::try_from(at).ok();
        at.and_then(|at| samples.get(at))
            .map_or(0.0, |s| f64::from(*s))
    };
    let raw = sum(raw, &cuts, &shifts, length);
    let start = start_of(&raw, sample_rate, 2 * before as usize)?;
    let starts = cuts
        .iter()
        .zip(&shifts)
        .map(|(&cut, &by)| (cut + by) as f64 + start)
        .collect();
    Some(Averaged {
        low: reference,
        raw,
        start,
        count: cuts.len(),
        starts,
    })
}

/// How far to move the cut at `cut` so that it is most like `reference`: within `reach` of
/// `around`, first in steps of `step`, then to the sample.
fn best_shift(
    reference: &[f64],
    low: &[f64],
    cut: isize,
    matched: &std::ops::Range<usize>,
    around: isize,
    reach: isize,
    step: isize,
) -> isize {
    let likeness = |by: isize| -> f64 {
        matched
            .clone()
            .map(|n| reference[n] * sample(low, cut + by + n as isize))
            .sum()
    };
    let best_of = |range: &mut dyn Iterator<Item = isize>| {
        range
            .map(|by| (by, likeness(by)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(around, |(by, _)| by)
    };
    let (lo, hi) = (around - reach, around + reach);
    let coarse = best_of(&mut (lo..=hi).step_by(step.max(1) as usize));
    best_of(&mut ((coarse - step).max(lo)..=(coarse + step).min(hi)))
}

/// The mean of the cuts of a signal, given by the sample at each place, each cut moved by its
/// shift.
fn sum(signal: impl Fn(isize) -> f64, cuts: &[isize], shifts: &[isize], length: usize) -> Vec<f64> {
    let mut total = vec![0.0; length];
    for (&cut, &by) in cuts.iter().zip(shifts) {
        for (n, sum) in total.iter_mut().enumerate() {
            *sum += signal(cut + by + n as isize);
        }
    }
    let count = cuts.len().max(1) as f64;
    total.iter().map(|sum| sum / count).collect()
}

/// Where the kick starts, between two samples, searched up to `latest`: where the level jumps
/// most. Out of silence it leaves zero there: before it first reaches [`START_SHARE`] of its peak,
/// where it last crosses zero or stops growing. Over another sound, such as a bass note held
/// into the beat, it starts where the level jumps.
fn start_of(raw: &[f64], sample_rate: f64, latest: usize) -> Option<f64> {
    let loudest = raw.iter().fold(0.0, |m: f64, s| m.max(s.abs()));
    if loudest < 1e-6 {
        return None;
    }
    let width = (JUMP_S * sample_rate).round().max(1.0) as usize;
    let jump = jump_of(raw, width, latest)?;
    let before = &raw[jump.saturating_sub(2 * width)..jump - width];
    if before.iter().any(|s| s.abs() >= START_SHARE * loudest) {
        return Some(jump as f64);
    }
    let from = jump - width;
    let mut at = from
        + raw[from..]
            .iter()
            .position(|s| s.abs() >= START_SHARE * loudest)?;
    while at > from && raw[at - 1] * raw[at] > 0.0 && raw[at - 1].abs() < raw[at].abs() {
        at -= 1;
    }
    Some(match at.checked_sub(1) {
        Some(before) if raw[before] * raw[at] <= 0.0 => {
            let (a, b) = (raw[before].abs(), raw[at].abs());
            before as f64 + if a + b > 0.0 { a / (a + b) } else { 0.0 }
        }
        _ => at as f64,
    })
}

/// The sample where the energy of the `width` samples from it is most above that of the `width`
/// before it, up to `latest`.
fn jump_of(raw: &[f64], width: usize, latest: usize) -> Option<usize> {
    let mut total = vec![0.0; raw.len() + 1];
    for (n, s) in raw.iter().enumerate() {
        total[n + 1] = total[n] + s * s;
    }
    let energy = |from: usize, to: usize| total[to] - total[from];
    (width..latest.min(raw.len().saturating_sub(width)))
        .map(|n| (n, energy(n, n + width) - energy(n - width, n)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n)
}

/// A period of the averaged kick, from one crossing of zero to the next but one, in
/// milliseconds from the start.
#[derive(Clone, Copy)]
struct Span {
    from: f64,
    to: f64,
    hz: f64,
    peak: f64,
}

/// The kick in `averaged`, measured up to `until_s` after its start, where the bass comes in;
/// or why it cannot be.
pub(super) fn measure(
    averaged: &Averaged,
    sample_rate: f64,
    until_s: Option<f64>,
) -> Result<Kick, String> {
    let (low, raw, start) = (&averaged.low, &averaged.raw, averaged.start);
    let ms = |sample: f64| (sample - start) / sample_rate * 1000.0;
    let first = start.ceil() as usize;
    let end = until_s.map_or(low.len(), |s| {
        ((start + s * sample_rate) as usize).clamp(first + 1, low.len())
    });

    // The kick leaves zero at its start, so that is its first crossing.
    let mut crossings = vec![start];
    for n in first..end.saturating_sub(1) {
        let (a, b) = (low[n], low[n + 1]);
        if (a < 0.0 && b >= 0.0) || (a > 0.0 && b <= 0.0) {
            let at = n as f64 + a / (a - b);
            if at > start + 0.5 {
                crossings.push(at);
            }
        }
    }
    // Full periods, which a lopsided wave does not make shorter or longer.
    let mut spans: Vec<Span> = crossings
        .windows(3)
        .map(|c| {
            let period = low.get(c[0].ceil() as usize..=c[2].floor() as usize);
            Span {
                from: ms(c[0]),
                to: ms(c[2]),
                hz: sample_rate / (c[2] - c[0]),
                peak: period.map_or(0.0, |p| p.iter().fold(0.0, |m: f64, s| m.max(s.abs()))),
            }
        })
        .collect();
    let peak = spans.iter().fold(0.0, |m: f64, s| m.max(s.peak));
    let quietest = peak * 10f64.powf(QUIETEST_DB / 20.0);
    let heard = spans.iter().position(|s| s.peak < quietest);
    spans.truncate(heard.unwrap_or(spans.len()));
    // A kick only falls. A period higher than one before it is something else, louder than what
    // is left of the kick.
    let mut lowest = f64::INFINITY;
    let rising = spans.iter().position(|s| {
        lowest = lowest.min(s.hz);
        s.hz > lowest * RISE
    });
    spans.truncate(rising.unwrap_or(spans.len()));
    if spans.len() < FEWEST_PERIODS {
        let cut_short = heard.is_none() && rising.is_none();
        return Err(match until_s {
            Some(until) if cut_short => format!(
                "the bass comes in {:.0} ms after it starts, too soon to measure its pitch",
                until * 1000.0
            ),
            _ => format!("its pitch does not fall steadily for {FEWEST_PERIODS} periods"),
        });
    }
    let middle = |s: &Span| (s.from + s.to) / 2.0;

    let mut last: Vec<f64> = spans[spans.len() - 3..].iter().map(|s| s.hz).collect();
    let end_hz = median(&mut last).ok_or("it has no pitch")?;
    let end_key = key_of(end_hz);
    let drop = start_distance(&spans, end_hz).max(0.0);
    // How far from the end, in semitones, over time, from the start on.
    let mut distance = vec![(0.0, drop)];
    distance.extend(spans.iter().map(|s| (middle(s), key_of(s.hz) - end_key)));
    let first_below = |level: f64| {
        let after = distance.iter().position(|p| p.1 <= level)?;
        let (x1, y1) = distance[after];
        let (x0, y0) = distance[after.checked_sub(1)?];
        Some(if y0 > y1 {
            x0 + (x1 - x0) * (y0 - level) / (y0 - y1)
        } else {
            x1
        })
    };
    let half_ms = (drop > 2.0 * FALLING_ST)
        .then(|| first_below(drop / 2.0))
        .flatten();
    let settled_ms = (drop > 1.0).then(|| first_below(1.0)).flatten();

    let pitches: Vec<(f64, f64)> = spans.iter().map(|s| (middle(s), s.hz)).collect();
    let levels: Vec<(f64, f64)> = spans.iter().map(|s| (middle(s), s.peak)).collect();
    let loudest_at = levels.iter().position(|p| p.1 == peak).unwrap_or(0);
    let length_ms = match levels[loudest_at..]
        .iter()
        .find(|p| db(p.1 / peak) < LENGTH_DB)
    {
        Some(p) => p.0,
        None => ms(end as f64),
    };

    let kick_end = (start + length_ms.max(20.0) / 1000.0 * sample_rate) as usize;
    let body = &raw[first.min(raw.len() - 1)..kick_end.clamp(first + 1, raw.len())];
    let power = power_spectrum(body, false);
    let bin_hz = sample_rate / (2 * (power.len() - 1)) as f64;
    let mut bands = [0.0; 5];
    for (n, p) in power.iter().enumerate() {
        let hz = n as f64 * bin_hz;
        bands[BAND_EDGES.iter().filter(|&&edge| hz >= edge).count()] += p;
    }
    let total: f64 = bands.iter().sum::<f64>().max(1e-30);

    Ok(Kick {
        start_hz: end_hz * 2f64.powf(drop / 12.0),
        end_hz,
        drop_st: drop,
        half_ms,
        settled_ms,
        pitch_hz: PITCH_TIMES_MS.map(|t| interpolate(&pitches, t)),
        peak_dbfs: db(raw.iter().fold(0.0, |m: f64, s| m.max(s.abs()))),
        levels_db: LEVEL_TIMES_MS.map(|t| interpolate(&levels, t).map(|l| db(l / peak))),
        length_ms,
        bands_db: bands.map(|b| 10.0 * (b / total).max(1e-12).log10()),
        count: averaged.count,
        periods: spans
            .iter()
            .map(|s| Period {
                ms: middle(s),
                hz: s.hz,
                level_db: db(s.peak / peak),
            })
            .collect(),
        peak,
    })
}

/// How many semitones above `end_hz` the pitch starts.
///
/// A pitch envelope falls exponentially, so the logarithm of the distance falls on a straight
/// line; where that line meets the start is where the pitch starts. A period measures the mean
/// pitch over its length, not the pitch in its middle, so each period is put at the moment
/// where the line has its mean pitch, and the line is fitted again.
fn start_distance(spans: &[Span], end_hz: f64) -> f64 {
    let falling: Vec<(Span, f64)> = spans
        .iter()
        .map(|s| (*s, 12.0 * (s.hz / end_hz).log2()))
        .take_while(|(_, distance)| *distance > FALLING_ST)
        .take(FALLING_PERIODS)
        .collect();
    let first = spans.first().map_or(0.0, |s| 12.0 * (s.hz / end_hz).log2());
    if falling.len() < 2 {
        return first;
    }
    let mut times: Vec<f64> = falling.iter().map(|(s, _)| (s.from + s.to) / 2.0).collect();
    let mut found = first;
    for _ in 0..4 {
        let points: Vec<(f64, f64)> = times
            .iter()
            .zip(&falling)
            .map(|(t, (_, distance))| (*t, distance.ln()))
            .collect();
        let Some((at_start, slope)) = line(&points) else {
            return found;
        };
        if slope >= 0.0 {
            return found;
        }
        found = at_start.exp();
        let model = |t: f64| found * (slope * t).exp();
        for (time, (span, _)) in times.iter_mut().zip(&falling) {
            // The mean of the frequency over the period, as a ratio to the end.
            const STEPS: usize = 16;
            let mean = (0..STEPS)
                .map(|n| {
                    let t = span.from + (span.to - span.from) * (n as f64 + 0.5) / STEPS as f64;
                    2f64.powf(model(t) / 12.0)
                })
                .sum::<f64>()
                / STEPS as f64;
            let at = (12.0 * mean.log2() / found).ln() / slope;
            if at.is_finite() {
                *time = at;
            }
        }
    }
    found
}
