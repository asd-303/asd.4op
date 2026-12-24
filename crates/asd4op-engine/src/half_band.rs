//! The filter on the way to twice the sample rate and back.
//!
//! It is made of all-pass filters in two rows, which is much cheaper than the shaper's, because a
//! voice has one for each copy of its note. It also makes the sound less late. In return the
//! very highest partials come a little later than the others.

/// The all-pass filters of the two rows, an elliptic design. Up to 0.494 of the lower sample rate
/// the two rows agree, and above 0.506 they cancel out, by 80 dB.
const ALL_PASSES: [[f64; 2]; STAGES] = [
    [0.042_301_788, 0.155_753_878],
    [0.308_324_512, 0.466_446_521],
    [0.607_197_576, 0.720_670_127],
    [0.806_292_491, 0.868_124_758],
    [0.911_547_127, 0.941_582_313],
    [0.962_311_203, 0.976_841_584],
    [0.987_494_459, 0.996_046_344],
];
const STAGES: usize = 7;

/// Below this what is held is far below hearing, and numbers that small are slow to calculate
/// with.
const SILENT: f32 = 1e-20;

/// How late a row makes a sound, in samples at the lower rate, but for the very highest partials.
const fn delay(row: usize) -> f64 {
    let (mut samples, mut stage) = (0.0, 0);
    while stage < STAGES {
        let share = ALL_PASSES[stage][row];
        samples += (1.0 - share) / (1.0 + share);
        stage += 1;
    }
    samples
}

/// How late the way to twice the rate makes a sound.
pub(crate) const DELAY_UP: f64 = delay(0);
/// How late the way back does.
pub(crate) const DELAY_DOWN: f64 = delay(1);

/// So many rows, first and second in turn, that are worked out at once.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rows<const R: usize> {
    /// The last input of the first all-pass in each row, and then the last output of each, which is
    /// the last input of the next.
    held: [[f32; R]; STAGES + 1],
}

impl<const R: usize> Default for Rows<R> {
    fn default() -> Self {
        Self {
            held: [[0.0; R]; STAGES + 1],
        }
    }
}

impl<const R: usize> Rows<R> {
    /// The next sample of each row.
    ///
    /// To twice the rate: a sample goes into both rows, and the first gives the earlier one of the
    /// two for it. Back: the later of two samples goes into the first row and the earlier one
    /// into the second, and the sample for them is the mean of what comes out.
    #[inline]
    pub(crate) fn next(&mut self, mut rows: [f32; R]) -> [f32; R] {
        for (stage, shares) in ALL_PASSES.iter().enumerate() {
            let (input, output) = (self.held[stage], self.held[stage + 1]);
            self.held[stage] = rows;
            rows = std::array::from_fn(|row| {
                input[row] + shares[row % 2] as f32 * (rows[row] - output[row])
            });
        }
        self.held[STAGES] = rows;
        rows
    }

    /// Ends what has faded far below hearing.
    pub(crate) fn settle(&mut self) {
        for held in self.held.as_flattened_mut() {
            if held.abs() < SILENT {
                *held = 0.0;
            }
        }
    }
}

/// Delays a sound by the part of a sample that is missing to a whole one, so that a note can start
/// earlier by as many samples as it will be late.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Rest {
    input: f32,
    output: f32,
}

impl Rest {
    /// The whole samples that a delay becomes.
    pub(crate) const fn whole(delay: f64) -> usize {
        delay as usize + 1
    }

    /// What [`Self::next`] needs to know of a delay.
    pub(crate) const fn share(delay: f64) -> f32 {
        let rest = Self::whole(delay) as f64 - delay;
        ((1.0 - rest) / (1.0 + rest)) as f32
    }

    #[inline]
    pub(crate) fn next(&mut self, input: f32, share: f32) -> f32 {
        self.output = self.input + share * (input - self.output);
        self.input = input;
        self.output
    }

    /// Ends what has faded far below hearing.
    pub(crate) fn settle(&mut self) {
        if self.output.abs() < SILENT {
            self.output = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// How loud a wave of so many cycles per sample at twice the rate gets on the way back, and how
    /// many samples at the lower rate it is late.
    fn response(cycles: f64) -> (f64, f64) {
        const SETTLED: usize = 8000;
        const LEN: usize = 8000;
        let mut rows = Rows::<2>::default();
        let (mut re, mut im) = (0.0, 0.0);
        let wave = |n: usize| (TAU * cycles * n as f64).cos() as f32;
        for n in 0..SETTLED + LEN {
            let [late, early] = rows.next([wave(2 * n + 1), wave(2 * n)]);
            if n >= SETTLED {
                let turn = TAU * 2.0 * cycles * n as f64;
                let window = (TAU / 2.0 * (n - SETTLED) as f64 / LEN as f64)
                    .sin()
                    .powi(2);
                let out = 0.5 * f64::from(late + early);
                re += window * out * turn.cos();
                im += window * out * turn.sin();
            }
        }
        let late = im.atan2(re) / (TAU * 2.0 * cycles);
        (4.0 * re.hypot(im) / LEN as f64, late)
    }

    #[test]
    fn the_way_back_keeps_the_band_and_nothing_above_it() {
        let db = |cycles: f64| 20.0 * response(cycles).0.log10();
        // As shares of the lower rate, at which the band ends at a half.
        for share in [0.001, 0.1, 0.3, 0.45, 0.49, 0.494] {
            let kept = db(0.5 * share);
            assert!(kept.abs() < 0.01, "{share}: {kept} dB");
        }
        for share in [0.506, 0.51, 0.55, 0.7, 0.9] {
            let kept = db(0.5 * share);
            assert!(kept < -80.0, "{share}: {kept} dB");
        }
    }

    #[test]
    fn it_is_as_late_as_it_says() {
        let (_, late) = response(0.5 * 0.01);
        assert!((late - DELAY_DOWN).abs() < 1e-3, "{late}");
        // The earlier of two samples stands half a sample before the later one.
        assert!((DELAY_UP - DELAY_DOWN - 0.5).abs() < 1e-3, "{DELAY_UP}");
    }
}
