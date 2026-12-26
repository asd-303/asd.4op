//! The waves an operator plays: a sine, noise, the classic waves made of a harmonic series, and a
//! wave made of partials at levels the user sets.
//!
//! All but the sine and noise are read from tables, one for each count of partials in
//! [`PARTIAL_COUNTS`]. A note plays the table with the most partials that all stay below half the
//! sample rate, so none of them folds back as a tone that does not belong to the note.

use std::f64::consts::PI;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// Its number is saved in projects, so the list is append-only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Sine = 0,
    Saw = 1,
    Square = 2,
    Triangle = 3,
    Noise = 4,
    /// Partials at the levels the user has set, see [`DrawnWaves`](crate::DrawnWaves).
    Drawn = 5,
}

impl Shape {
    pub const ALL: [Shape; 6] = [
        Shape::Sine,
        Shape::Saw,
        Shape::Square,
        Shape::Triangle,
        Shape::Noise,
        Shape::Drawn,
    ];

    /// The shape with the nearest number.
    pub fn from_step(step: f64) -> Self {
        Self::ALL[nearest(step, Self::ALL.len())]
    }

    pub fn number(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            Shape::Sine => "sine",
            Shape::Saw => "saw",
            Shape::Square => "square",
            Shape::Triangle => "triangle",
            Shape::Noise => "noise",
            Shape::Drawn => "drawn",
        }
    }

    /// Whether the wave is the classic one of a harmonic series, whose count can be chosen.
    pub fn has_harmonics(self) -> bool {
        matches!(self, Shape::Saw | Shape::Square | Shape::Triangle)
    }
}

/// Which of the partials of a drawn wave sound. Its number is saved in projects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Series {
    #[default]
    All = 0,
    Odd = 1,
    Even = 2,
}

impl Series {
    pub const ALL: [Series; 3] = [Series::All, Series::Odd, Series::Even];

    /// The series with the nearest number.
    pub fn from_step(step: f64) -> Self {
        Self::ALL[nearest(step, Self::ALL.len())]
    }

    pub fn name(self) -> &'static str {
        match self {
            Series::All => "all",
            Series::Odd => "odd",
            Series::Even => "even",
        }
    }

    /// Whether the partial with a number, from 1, is in the series.
    pub fn contains(self, partial: usize) -> bool {
        match self {
            Series::All => true,
            Series::Odd => !partial.is_multiple_of(2),
            Series::Even => partial.is_multiple_of(2),
        }
    }
}

/// The place in a list of `len` that a stepped value stands for.
fn nearest(step: f64, len: usize) -> usize {
    if step.is_nan() {
        return 0;
    }
    (step.round().max(0.0) as usize).min(len - 1)
}

/// The counts of partials that waves can have: each up to 16, then six to an octave up to 512.
/// A count between two of them sounds like the lower one.
pub const PARTIAL_COUNTS: [u16; 46] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 23, 25, 29, 32, 36, 40, 45, 51,
    57, 64, 72, 81, 91, 102, 114, 128, 144, 161, 181, 203, 228, 256, 287, 323, 362, 406, 456, 512,
];

/// The most partials a drawn wave has.
pub const MAX_PARTIALS: usize = 64;

/// How many partials a drawn wave can have.
pub const DRAWN_COUNTS: [u16; 3] = [16, 32, 64];

/// The level of each partial of a drawn wave, 0..=1, from the first.
pub type Levels = [f32; MAX_PARTIALS];

/// The phase of each partial of a drawn wave in degrees, 0..360, from the first: where in its own
/// cycle it is when the wave begins. All 0 are those of a sine.
pub type Phases = [f32; MAX_PARTIALS];

/// The tables of [`PARTIAL_COUNTS`] up to this one are those of drawn waves.
const DRAWN_TABLES: usize = 28;
const _: () = assert!(PARTIAL_COUNTS[DRAWN_TABLES - 1] as usize == MAX_PARTIALS);

/// What an operator plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub shape: Shape,
    /// The most partials of a saw, square or triangle; the higher ones are left out.
    pub harmonics: u16,
    /// The partials of a drawn wave that are used, one of [`DRAWN_COUNTS`].
    pub partials: u16,
    pub series: Series,
}

impl Default for Wave {
    /// A sine, as before there were other waves. Classic waves have all their partials.
    fn default() -> Self {
        Self {
            shape: Shape::Sine,
            harmonics: PARTIAL_COUNTS[PARTIAL_COUNTS.len() - 1],
            partials: DRAWN_COUNTS[DRAWN_COUNTS.len() - 1],
            series: Series::All,
        }
    }
}

/// The levels of a new drawn wave: only the first partial, a sine.
pub const fn sine_levels() -> Levels {
    let mut levels = [0.0; MAX_PARTIALS];
    levels[0] = 1.0;
    levels
}

/// The levels of a shape's partials, to start a drawn wave from. Their phases are left out, so
/// a drawn square or triangle has another outline than the classic one, and the same sound.
pub fn starting_levels(shape: Shape) -> Levels {
    std::array::from_fn(|place| {
        let partial = place + 1;
        let odd = partial % 2 == 1;
        let level = match shape {
            Shape::Sine | Shape::Noise | Shape::Drawn => f64::from(partial == 1),
            Shape::Saw => 1.0 / partial as f64,
            Shape::Square if odd => 1.0 / partial as f64,
            Shape::Triangle if odd => 1.0 / (partial * partial) as f64,
            Shape::Square | Shape::Triangle => 0.0,
        };
        level as f32
    })
}

/// Levels that a drawn wave can have: anything else, from a saved state for example, is limited
/// to 0..=1, and what is not a number is 0.
pub fn limited(levels: &[f32]) -> Levels {
    std::array::from_fn(|place| {
        let level = levels.get(place).copied().unwrap_or(0.0);
        if level.is_nan() {
            0.0
        } else {
            level.clamp(0.0, 1.0)
        }
    })
}

/// Phases that the partials of a drawn wave can have: anything else is brought to 0..360, which is
/// the same phase, and what is not a finite number is 0.
pub fn limited_phases(phases: &[f32]) -> Phases {
    std::array::from_fn(|place| {
        let phase = phases.get(place).copied().unwrap_or(0.0).rem_euclid(360.0);
        // A little below 0 is rounded to all of a turn.
        if phase > 0.0 && phase < 360.0 {
            phase
        } else {
            0.0
        }
    })
}

/// How long the table for a count of partials is. Reading between two samples adds images of
/// each partial, (n / len)² as loud as partial n. At least 32 samples to a cycle of the highest
/// partial keep them 60 dB below it, and at least 512 in all keep those of a saw, a square or a
/// triangle 80 dB below its first partial.
fn table_len(count: u16) -> usize {
    (32 * usize::from(count))
        .next_power_of_two()
        .clamp(512, 4096)
}

/// Where the table for each of [`PARTIAL_COUNTS`] begins in a bank, and where the last ends.
static OFFSETS: LazyLock<[usize; PARTIAL_COUNTS.len() + 1]> = LazyLock::new(|| {
    let mut offsets = [0; PARTIAL_COUNTS.len() + 1];
    for (place, count) in PARTIAL_COUNTS.into_iter().enumerate() {
        offsets[place + 1] = offsets[place] + table_len(count);
    }
    offsets
});

/// Tables for counts of partials, from the first of [`PARTIAL_COUNTS`] on, and after them how much
/// each changes in a cycle where it is steepest. A table is one cycle, held as the bits of `f32`
/// so that another thread may write those of a drawn wave.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bank<'a> {
    samples: &'a [AtomicU32],
    slopes: &'a [AtomicU32],
}

impl<'a> Bank<'a> {
    fn new(data: &'a [AtomicU32], tables: usize) -> Self {
        let (samples, slopes) = data.split_at(OFFSETS[tables]);
        Self { samples, slopes }
    }

    /// Of one series of a drawn wave, from [`drawn_tables`].
    pub(crate) fn drawn(data: &'a [AtomicU32], series: Series) -> Self {
        let len = OFFSETS[DRAWN_TABLES] + DRAWN_TABLES;
        let start = series as usize * len;
        Self::new(&data[start..start + len], DRAWN_TABLES)
    }

    /// The place of the table with the most partials, up to `most`. The first has one.
    pub(crate) fn place(&self, most: usize) -> usize {
        let counts = &PARTIAL_COUNTS[..self.slopes.len()];
        counts
            .partition_point(|count| usize::from(*count) <= most)
            .max(1)
            - 1
    }

    /// The same for a count that changes all the time: between two places, by how far it is from the
    /// count of one to that of the other, so that no partial comes or goes at once.
    pub(crate) fn place_between(&self, most: f64) -> f32 {
        let place = self.place(most as usize);
        let count = |place: usize| f64::from(PARTIAL_COUNTS[place]);
        if place + 1 < self.slopes.len() {
            let (fewer, more) = (count(place), count(place + 1));
            let share = (most - fewer) / (more - fewer);
            place as f32 + share.clamp(0.0, 1.0) as f32
        } else {
            place as f32
        }
    }

    /// The table at a place. The last one is also at every place after it.
    #[inline]
    pub(crate) fn table(&self, place: usize) -> &'a [AtomicU32] {
        let place = place.min(self.slopes.len() - 1);
        &self.samples[OFFSETS[place]..OFFSETS[place + 1]]
    }

    /// How much the table at a place changes in a cycle where it is steepest: 2π for a sine.
    pub(crate) fn slope(&self, place: usize) -> f32 {
        f32::from_bits(self.slopes[place].load(Ordering::Relaxed))
    }
}

/// The highest partial of a wave whose first goes so many cycles per sample, that stays below
/// half the sample rate. At least the first, which may itself be above it.
pub(crate) fn highest_partial(increment: f64) -> usize {
    if increment > 0.0 {
        // Partial n sounds at n × increment, which has to stay below 0.5.
        ((0.5 / increment).ceil() as usize).saturating_sub(1).max(1)
    } else {
        usize::MAX
    }
}

/// The value of a table `cycles` into it, -1..=1 for most waves, read between two samples.
#[inline]
pub(crate) fn read(table: &[AtomicU32], cycles: f64) -> f32 {
    // Tables are a power of two long, so the place wraps around by masking, also below 0.
    let last = table.len() - 1;
    let place = cycles * table.len() as f64;
    // Rounded down by hand: `floor` is a call on processors without an instruction for it, and
    // eight copies of a note read here eight times as often.
    let towards_zero = place as i64;
    let before = towards_zero.wrapping_sub(i64::from(towards_zero as f64 > place));
    let between = (place - before as f64) as f32;
    let before = before as usize;
    let sample = |at: usize| f32::from_bits(table[at & last].load(Ordering::Relaxed));
    let first = sample(before);
    first + (sample(before.wrapping_add(1)) - first) * between
}

/// The sine and the cosine of an angle in degrees. Exact at each quarter of a turn, where those of
/// the angle in radians are a little off.
fn sine_and_cosine(degrees: f64) -> (f64, f64) {
    let quarters = (degrees / 90.0).round();
    let (sine, cosine) = (degrees - 90.0 * quarters).to_radians().sin_cos();
    match quarters.rem_euclid(4.0) as u8 {
        0 => (sine, cosine),
        1 => (cosine, -sine),
        2 => (-sine, -cosine),
        _ => (-cosine, sine),
    }
}

/// Builds the tables of [`PARTIAL_COUNTS`], up to so many, from the amplitudes of the sine and of
/// the cosine that make up each partial. Each table holds the partials up to its count. The
/// steepest change of each follows after the last, as [`Bank`] has it.
fn build(tables: usize, amplitudes: impl Fn(usize) -> [f64; 2]) -> Vec<f32> {
    const SINE_LEN: usize = 4096;
    let sine: Vec<f64> = (0..SINE_LEN)
        .map(|n| (2.0 * PI * n as f64 / SINE_LEN as f64).sin())
        .collect();
    let mut out = Vec::with_capacity(OFFSETS[tables] + tables);
    let mut slopes = Vec::with_capacity(tables);
    let mut sum: Vec<f64> = Vec::new();
    let mut added = 0;
    for count in PARTIAL_COUNTS.into_iter().take(tables) {
        let len = table_len(count);
        // A longer table starts again from nothing; the shorter one cannot be read into it.
        if len != sum.len() {
            sum = vec![0.0; len];
            added = 0;
        }
        let step = SINE_LEN / len;
        for partial in added + 1..=usize::from(count) {
            // The cosine is a quarter of a cycle ahead.
            for (a, ahead) in amplitudes(partial).into_iter().zip([0, SINE_LEN / 4]) {
                if a == 0.0 {
                    continue;
                }
                // Reading between two samples turns a partial down by sinc²; this makes up for it.
                let x = PI * partial as f64 / len as f64;
                let a = a * (x / x.sin()).powi(2);
                for (n, value) in sum.iter_mut().enumerate() {
                    *value += a * sine[(partial * n * step + ahead) % SINE_LEN];
                }
            }
        }
        added = usize::from(count);
        out.extend(sum.iter().map(|value| *value as f32));
        let next = sum.iter().cycle().skip(1);
        let steps = sum.iter().zip(next).map(|(value, next)| next - value);
        let steepest = steps.fold(0.0, |steepest: f64, step| steepest.max(step.abs()));
        slopes.push((steepest * len as f64) as f32);
    }
    out.extend(slopes);
    out
}

/// The amplitude of a partial of a classic wave, which rises from 0 where a sine does.
fn classic_amplitude(shape: Shape, partial: usize) -> f64 {
    let n = partial as f64;
    let odd = partial % 2 == 1;
    match shape {
        Shape::Saw => 2.0 / PI / n,
        Shape::Square if odd => 4.0 / PI / n,
        Shape::Triangle if odd => {
            let sign = if partial % 4 == 1 { 1.0 } else { -1.0 };
            sign * 8.0 / (PI * PI) / (n * n)
        }
        _ => 0.0,
    }
}

/// The tables of the saw, the square and the triangle, made once for all.
static CLASSIC: LazyLock<[Box<[AtomicU32]>; 3]> = LazyLock::new(|| {
    [Shape::Saw, Shape::Square, Shape::Triangle].map(|shape| {
        let tables = build(PARTIAL_COUNTS.len(), |n| [classic_amplitude(shape, n), 0.0]);
        tables
            .into_iter()
            .map(|v| AtomicU32::new(v.to_bits()))
            .collect()
    })
});

/// The bank of a classic shape.
pub(crate) fn classic(shape: Shape) -> Option<Bank<'static>> {
    let place = match shape {
        Shape::Saw => 0,
        Shape::Square => 1,
        Shape::Triangle => 2,
        Shape::Sine | Shape::Noise | Shape::Drawn => return None,
    };
    Some(Bank::new(&CLASSIC[place], PARTIAL_COUNTS.len()))
}

/// Makes the tables that are made once, so that the audio thread does not have to.
pub(crate) fn prepare() {
    LazyLock::force(&CLASSIC);
}

/// The tables of a drawn wave, one bank for each [`Series`]. Each level is the amplitude of its
/// partial, as 1 is that of a sine: what the user sets is what sounds, so nothing is turned down
/// when the partials together peak above 1.
pub(crate) fn drawn_tables(levels: &Levels, phases: &Phases) -> Vec<f32> {
    let mut all = Vec::with_capacity(Series::ALL.len() * (OFFSETS[DRAWN_TABLES] + DRAWN_TABLES));
    for series in Series::ALL {
        let amplitudes = |partial: usize| {
            if !series.contains(partial) {
                return [0.0; 2];
            }
            let level = f64::from(levels[partial - 1]);
            // sin(x + phase) = cos(phase) × sin(x) + sin(phase) × cos(x)
            let (sine, cosine) = sine_and_cosine(phases[partial - 1].into());
            [level * cosine, level * sine]
        };
        all.extend(build(DRAWN_TABLES, amplitudes));
    }
    all
}

/// One cycle of a wave, for a picture of it: its values at `points` places from the start of
/// the cycle, as a low note plays it. Noise is a fixed row of values that look like it.
pub fn outline(wave: &Wave, levels: &Levels, phases: &Phases, points: usize) -> Vec<f32> {
    // More would not show.
    const MOST: usize = 128;
    let amplitudes: Vec<f64> = (1..=MOST)
        .map(|partial| match wave.shape {
            Shape::Sine => f64::from(u8::from(partial == 1)),
            Shape::Saw | Shape::Square | Shape::Triangle
                if partial <= usize::from(wave.harmonics) =>
            {
                classic_amplitude(wave.shape, partial)
            }
            Shape::Drawn
                if wave.series.contains(partial) && partial <= usize::from(wave.partials) =>
            {
                f64::from(levels.get(partial - 1).copied().unwrap_or(0.0))
            }
            _ => 0.0,
        })
        .collect();
    let phase = |place: usize| match (wave.shape, phases.get(place)) {
        (Shape::Drawn, Some(phase)) => f64::from(*phase).to_radians(),
        _ => 0.0,
    };
    let phases: Vec<f64> = (0..MOST).map(phase).collect();
    let mut noise = 0x1234_5678u32;
    (0..points)
        .map(|n| {
            if wave.shape == Shape::Noise {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                return f64::from(noise >> 8) / f64::from(1u32 << 23) - 1.0;
            }
            let x = 2.0 * PI * n as f64 / points as f64;
            let partials = amplitudes.iter().enumerate();
            partials
                .map(|(place, a)| a * (x * (place + 1) as f64 + phases[place]).sin())
                .sum()
        })
        .map(|v: f64| v as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counts_rise_and_every_table_has_room_for_its_partials() {
        assert!(PARTIAL_COUNTS.is_sorted_by(|a, b| a < b));
        for count in PARTIAL_COUNTS {
            assert!(table_len(count) >= 8 * usize::from(count), "{count}");
            assert!(table_len(count).is_power_of_two());
        }
        for count in DRAWN_COUNTS {
            assert!(PARTIAL_COUNTS[..DRAWN_TABLES].contains(&count));
        }
    }

    #[test]
    fn the_highest_partial_stays_below_half_the_sample_rate() {
        // Every key at every rate, moved up and down by up to four octaves, and every ratio.
        for rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            for key in 0..=127u8 {
                for octaves in [-4.0, -1.0, -0.01, 0.0, 0.01, 1.0, 4.0] {
                    for ratio in [0.5, 1.0, 1.001, 3.0, 16.999] {
                        let hz = crate::key_to_hz(key) as f64 * ratio * 2f64.powf(octaves);
                        let increment = (hz / rate).clamp(0.0, 0.499_999);
                        let highest = highest_partial(increment);
                        let bank_count = PARTIAL_COUNTS
                            [PARTIAL_COUNTS.partition_point(|c| usize::from(*c) <= highest) - 1];
                        if highest > 1 {
                            assert!(f64::from(bank_count) * increment < 0.5, "{hz} at {rate}");
                        }
                    }
                }
            }
        }
        assert_eq!(highest_partial(0.25), 1);
        assert_eq!(highest_partial(0.2499), 2);
        assert_eq!(highest_partial(0.1), 4);
    }

    #[test]
    fn a_bank_gives_the_table_with_the_most_partials_up_to_a_count() {
        let data: Vec<AtomicU32> = (0..OFFSETS[DRAWN_TABLES] + DRAWN_TABLES)
            .map(|_| AtomicU32::new(0))
            .collect();
        let bank = Bank::new(&data, DRAWN_TABLES);
        let start = |most| bank.table(bank.place(most)).as_ptr();
        assert_eq!(start(0), data[OFFSETS[0]..].as_ptr());
        assert_eq!(start(1), data[OFFSETS[0]..].as_ptr());
        assert_eq!(start(17), data[OFFSETS[15]..].as_ptr());
        assert_eq!(start(18), data[OFFSETS[16]..].as_ptr());
        // A drawn wave has no more than 64.
        assert_eq!(
            start(usize::MAX),
            data[OFFSETS[DRAWN_TABLES - 1]..].as_ptr()
        );
        assert_eq!(bank.table(bank.place(usize::MAX)).len(), table_len(64));
        assert_eq!(bank.table(usize::MAX).len(), table_len(64));
    }

    #[test]
    fn a_bank_knows_how_steep_each_of_its_tables_is() {
        for shape in [Shape::Saw, Shape::Square] {
            let bank = classic(shape).unwrap();
            for (place, count) in PARTIAL_COUNTS.into_iter().enumerate() {
                // At its jump the slopes of all partials add up.
                let slopes = (1..=usize::from(count))
                    .map(|n| 2.0 * PI * n as f64 * classic_amplitude(shape, n));
                let share = f64::from(bank.slope(place)) / slopes.sum::<f64>();
                assert!((0.95..1.05).contains(&share), "{shape:?} {place}: {share}");
            }
        }
        // It goes up by 2 in half a cycle, with a ripple.
        let triangle = classic(Shape::Triangle).unwrap();
        for place in 0..PARTIAL_COUNTS.len() {
            let slope = triangle.slope(place);
            assert!((4.0..5.4).contains(&slope), "{place}: {slope}");
        }
    }

    #[test]
    fn without_phases_a_drawn_table_is_the_sum_of_sines_to_the_bit() {
        let levels = starting_levels(Shape::Saw);
        let data: Vec<AtomicU32> = drawn_tables(&levels, &[0.0; MAX_PARTIALS])
            .into_iter()
            .map(|value| AtomicU32::new(value.to_bits()))
            .collect();
        let bank = Bank::drawn(&data, Series::All);
        let table = bank.table(bank.place(16));
        let len = table.len();
        for (n, value) in table.iter().enumerate() {
            let mut sum = 0.0;
            for partial in 1..=16 {
                let x = PI * partial as f64 / len as f64;
                let amplitude = f64::from(levels[partial - 1]) * (x / x.sin()).powi(2);
                // In whole steps of a sine of 4096.
                let step = (partial * n * (4096 / len)) % 4096;
                sum += amplitude * (2.0 * PI * step as f64 / 4096.0).sin();
            }
            assert_eq!(value.load(Ordering::Relaxed), (sum as f32).to_bits(), "{n}");
        }
    }

    #[test]
    fn starting_levels_and_limits() {
        assert_eq!(starting_levels(Shape::Sine), sine_levels());
        assert_eq!(starting_levels(Shape::Saw)[3], 0.25);
        assert_eq!(starting_levels(Shape::Square)[1], 0.0);
        assert_eq!(starting_levels(Shape::Triangle)[2], 1.0 / 9.0);
        let wild = limited(&[f32::NAN, -1.0, 2.0, f32::INFINITY, 0.5]);
        assert_eq!(wild[..6], [0.0, 0.0, 1.0, 1.0, 0.5, 0.0]);
    }
}
