//! Small pieces of signal processing that the measurements share.

use std::f64::consts::PI;

/// A second-order low-pass (Butterworth sections), run in f64 so that a long file does not
/// gather rounding noise.
#[derive(Clone, Copy)]
struct Section {
    b: [f64; 3],
    a: [f64; 2],
}

impl Section {
    fn low_pass(sample_rate: f64, hz: f64, q: f64) -> Self {
        // Kept below Nyquist, where the filter would not be stable.
        let hz = hz.min(0.45 * sample_rate);
        let w = 2.0 * PI * hz / sample_rate;
        let alpha = w.sin() / (2.0 * q);
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        let b1 = (1.0 - cos) / a0;
        Self {
            b: [b1 / 2.0, b1, b1 / 2.0],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
        }
    }

    fn run(&self, samples: &mut [f64]) {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        for sample in samples {
            let x = *sample;
            let y =
                self.b[0] * x + self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2;
            (x2, x1, y2, y1) = (x1, x, y1, y);
            *sample = y;
        }
    }
}

/// A fourth-order Butterworth low-pass: 24 dB an octave above `hz`.
pub fn low_pass(samples: &[f32], sample_rate: f64, hz: f64) -> Vec<f64> {
    let mut out: Vec<f64> = samples.iter().map(|&s| f64::from(s)).collect();
    for q in [0.541_196, 1.306_563] {
        Section::low_pass(sample_rate, hz, q).run(&mut out);
    }
    out
}

/// [`low_pass`] run forwards and then backwards, so that nothing is delayed: crossings and
/// onsets stay where they are.
pub fn undelayed_low_pass(samples: &[f32], sample_rate: f64, hz: f64) -> Vec<f64> {
    let mut out = low_pass(samples, sample_rate, hz);
    out.reverse();
    for q in [0.541_196, 1.306_563] {
        Section::low_pass(sample_rate, hz, q).run(&mut out);
    }
    out.reverse();
    out
}

/// The straight line through the points, as where it meets x = 0 and how steep it is; `None`
/// for fewer than two different x.
pub fn line(points: &[(f64, f64)]) -> Option<(f64, f64)> {
    let count = points.len() as f64;
    let mean_x = points.iter().map(|p| p.0).sum::<f64>() / count;
    let mean_y = points.iter().map(|p| p.1).sum::<f64>() / count;
    let spread: f64 = points.iter().map(|p| (p.0 - mean_x).powi(2)).sum();
    if spread.is_nan() || spread <= 0.0 {
        return None;
    }
    let slope = points
        .iter()
        .map(|p| (p.0 - mean_x) * (p.1 - mean_y))
        .sum::<f64>()
        / spread;
    slope
        .is_finite()
        .then_some((mean_y - slope * mean_x, slope))
}

pub fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    })
}

/// The power of each frequency, 0 to half the sample rate in `len / 2 + 1` steps, where `len` is
/// the power of two at or above the number of samples (the rest is silence).
pub fn power_spectrum(samples: &[f64], window: bool) -> Vec<f64> {
    let len = samples.len().max(2).next_power_of_two();
    let mut re = vec![0.0; len];
    let mut im = vec![0.0; len];
    let count = samples.len() as f64;
    for (n, (out, sample)) in re.iter_mut().zip(samples).enumerate() {
        let weight = if window {
            0.5 - 0.5 * (2.0 * PI * n as f64 / count).cos()
        } else {
            1.0
        };
        *out = sample * weight;
    }
    fft(&mut re, &mut im);
    re.iter()
        .zip(&im)
        .take(len / 2 + 1)
        .map(|(r, i)| r * r + i * i)
        .collect()
}

/// In place; the length is a power of two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let len = re.len();
    let mut j = 0;
    for i in 1..len {
        let mut bit = len >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= len {
        let angle = -2.0 * PI / size as f64;
        let (step_re, step_im) = (angle.cos(), angle.sin());
        for start in (0..len).step_by(size) {
            let (mut w_re, mut w_im) = (1.0, 0.0);
            for k in 0..size / 2 {
                let (a, b) = (start + k, start + k + size / 2);
                let t_re = re[b] * w_re - im[b] * w_im;
                let t_im = re[b] * w_im + im[b] * w_re;
                re[b] = re[a] - t_re;
                im[b] = im[a] - t_im;
                re[a] += t_re;
                im[a] += t_im;
                (w_re, w_im) = (
                    w_re * step_re - w_im * step_im,
                    w_re * step_im + w_im * step_re,
                );
            }
        }
        size *= 2;
    }
}

/// The key of a frequency, where 69 is A4 at 440 Hz; not rounded.
pub fn key_of(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

pub fn db(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-12).log10()
}

/// Linear between the points, which are in the order of their x; `None` outside them.
pub fn interpolate(points: &[(f64, f64)], x: f64) -> Option<f64> {
    let after = points.iter().position(|p| p.0 >= x)?;
    let (x1, y1) = points[after];
    if after == 0 {
        return (x1 == x).then_some(y1);
    }
    let (x0, y0) = points[after - 1];
    Some(if x1 > x0 {
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    } else {
        y1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spectrum_of_a_sine_peaks_at_its_frequency() {
        let samples: Vec<f64> = (0..1024)
            .map(|n| (2.0 * PI * 64.0 * n as f64 / 1024.0).sin())
            .collect();
        let power = power_spectrum(&samples, false);
        let peak = (0..power.len()).max_by(|&a, &b| power[a].total_cmp(&power[b]));
        assert_eq!(peak, Some(64));
    }

    #[test]
    fn a_line_goes_through_its_points() {
        assert_eq!(
            line(&[(1.0, 3.0), (2.0, 5.0), (3.0, 7.0)]),
            Some((1.0, 2.0))
        );
        assert_eq!(line(&[(1.0, 3.0), (1.0, 5.0)]), None);
        assert_eq!(line(&[]), None);
    }
}
