//! A low-pass at the very end of the band, for notes in which waves are restarted.
//!
//! A wave that starts again in the middle has partials far above the band. The way back from twice the
//! sample rate takes them away, but for those within 0.6 % above half the sample rate, which come back
//! just below it. This takes that last bit of the band away, where nobody hears, and nothing below it.

use crate::unison::MAX_UNISON;

/// Two sections of a fourth-order Chebyshev filter of the second kind, 50 dB down from 0.494 of the
/// sample rate on and flat within 0.02 dB up to 0.47: the first and last, and the middle share of the
/// inputs, and those of the outputs before.
const SECTIONS: [[f32; 4]; 2] = [
    [0.964_516_5, 1.927_863, 1.923_89, 0.933_006_05],
    [0.920_873_8, 1.841_556, 1.837_761_7, 0.845_541_85],
];

/// How late it makes a sound, in samples, but for the very highest partials.
pub(crate) const DELAY: f64 = 0.0593;

/// Below this what is held is far below hearing, and numbers that small are slow to calculate with.
const SILENT: f32 = 1e-20;

/// The filter of each copy of a note.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BandEdge {
    held: [[[f32; MAX_UNISON]; 2]; 2],
}

impl BandEdge {
    /// The next sample of the first `N` copies.
    #[inline]
    pub(crate) fn next<const N: usize>(&mut self, mut signal: [f32; N]) -> [f32; N] {
        for ([end, middle, last, before], [first, second]) in SECTIONS.iter().zip(&mut self.held) {
            for copy in 0..N {
                let input = signal[copy];
                let output = end * input + first[copy];
                first[copy] = middle * input - last * output + second[copy];
                second[copy] = end * input - before * output;
                signal[copy] = output;
            }
        }
        signal
    }

    /// Gives the second copy what the first one holds.
    pub(crate) fn split(&mut self) {
        for held in self.held.as_flattened_mut() {
            held[1] = held[0];
        }
    }

    /// Ends what has faded far below hearing.
    pub(crate) fn settle(&mut self) {
        for held in self.held.as_flattened_mut().as_flattened_mut() {
            if held.abs() < SILENT {
                *held = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// How loud a wave of so many cycles per sample leaves it, in decibels, and how many samples late.
    fn response(cycles: f64) -> (f64, f64) {
        const SETTLED: usize = 8000;
        const LEN: usize = 8000;
        let mut edge = BandEdge::default();
        let (mut re, mut im) = (0.0, 0.0);
        for n in 0..SETTLED + LEN {
            let turn = TAU * cycles * n as f64;
            let [out] = edge.next([turn.cos() as f32]).map(f64::from);
            if n >= SETTLED {
                let window = (0.5 * TAU * (n - SETTLED) as f64 / LEN as f64)
                    .sin()
                    .powi(2);
                re += window * out * turn.cos();
                im += window * out * turn.sin();
            }
        }
        let height = 4.0 * re.hypot(im) / LEN as f64;
        (20.0 * height.log10(), im.atan2(re) / (TAU * cycles))
    }

    #[test]
    fn it_takes_away_the_end_of_the_band_and_nothing_else() {
        for cycles in [0.001, 0.1, 0.3, 0.4, 0.4535, 0.47] {
            let (kept, _) = response(cycles);
            assert!(kept.abs() < 0.03, "{cycles}: {kept} dB");
        }
        for cycles in [0.494, 0.496, 0.498, 0.499] {
            let (kept, _) = response(cycles);
            assert!(kept < -49.0, "{cycles}: {kept} dB");
        }
    }

    #[test]
    fn it_is_as_late_as_it_says() {
        let (_, late) = response(0.01);
        assert!((late - DELAY).abs() < 1e-3, "{late}");
    }
}
