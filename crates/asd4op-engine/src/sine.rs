//! The sine that the copies of a note play.

use std::f32::consts::FRAC_1_PI;

/// The sine of an angle, in radians, for one of the `N` copies that are worked out together.
///
/// One or two are the system's, as a note alone and Spread have always had them, so that projects
/// from before sound the same. More of them are worked out together, a few in one step of the
/// processor, or eight copies of a note would cost eight times as much. The two differ in the last
/// bits only.
#[inline]
pub(crate) fn sine_of_copy<const N: usize>(angle: f32) -> f32 {
    if N <= 2 { angle.sin() } else { sine(angle) }
}

/// Without a branch or a call, so the compiler can work out several at once. For angles of up to
/// some thousand turns, far more than modulation and feedback add up to.
#[inline]
fn sine(angle: f32) -> f32 {
    // Pi in three parts. The first two have so few bits that a multiple of them is exact.
    const PI: [f32; 3] = [3.140_625, 9.675_026e-4, 1.509_958e-7];
    // A number this large has no bits left for fractions, so adding it rounds.
    const ROUND: f32 = 12_582_912.0;
    let rounded = angle * FRAC_1_PI + ROUND;
    let half_turns = rounded - ROUND;
    let x = angle - half_turns * PI[0] - half_turns * PI[1] - half_turns * PI[2];
    // The series of the sine, which at a quarter of a turn is off by less than a bit.
    let square = x * x;
    let series = -1.0 / 39_916_800.0;
    let series = series * square + 1.0 / 362_880.0;
    let series = series * square - 1.0 / 5_040.0;
    let series = series * square + 1.0 / 120.0;
    let series = series * square - 1.0 / 6.0;
    let sine = x + x * square * series;
    // Every other half turn is upside down.
    f32::from_bits(sine.to_bits() ^ (rounded.to_bits() << 31))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sine_of_many_copies_is_that_of_the_system() {
        let farthest = (-100_000..=100_000).map(|n| {
            let angle = n as f32 * 2.003e-3;
            (sine_of_copy::<8>(angle) - f64::from(angle).sin() as f32).abs()
        });
        let farthest = farthest.fold(0.0, f32::max);
        // The last bit of a sample near 1 is worth 6e-8.
        assert!(farthest < 2.5e-7, "{farthest}");
        assert_eq!(sine_of_copy::<1>(1.0), 1f32.sin());
        assert_eq!(sine_of_copy::<2>(1.0), 1f32.sin());
        assert!(sine_of_copy::<4>(f32::NAN).is_nan());
    }
}
