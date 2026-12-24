//! The spectrum of a sound.

use std::f64::consts::PI;

/// The amplitude in each bin of a sound whose length is a power of two, through a plain FFT.
pub fn spectrum(sound: &[f32]) -> Vec<f64> {
    let n = sound.len();
    assert!(n.is_power_of_two());
    let bits = n.trailing_zeros();
    let mut re = vec![0.0; n];
    let mut im = vec![0.0; n];
    for (i, sample) in sound.iter().enumerate() {
        re[i.reverse_bits() >> (usize::BITS - bits)] = f64::from(*sample);
    }
    let mut len = 2;
    while len <= n {
        let (step_re, step_im) = (
            (-2.0 * PI / len as f64).cos(),
            (-2.0 * PI / len as f64).sin(),
        );
        for start in (0..n).step_by(len) {
            let (mut w_re, mut w_im) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let t_re = re[b] * w_re - im[b] * w_im;
                let t_im = re[b] * w_im + im[b] * w_re;
                (re[b], im[b]) = (re[a] - t_re, im[a] - t_im);
                re[a] += t_re;
                im[a] += t_im;
                (w_re, w_im) = (
                    w_re * step_re - w_im * step_im,
                    w_re * step_im + w_im * step_re,
                );
            }
        }
        len *= 2;
    }
    (0..=n / 2)
        .map(|k| 2.0 * re[k].hypot(im[k]) / n as f64)
        .collect()
}
