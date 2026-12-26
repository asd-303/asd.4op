//! The spectrum of a sound, and what of it belongs to no partial of its note.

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

/// How many bins on each side of a partial belong to it in a [`windowed_spectrum`].
pub const REACH: usize = 4;

/// The spectrum through a four-term Blackman-Harris window, whose side lobes are 92 dB down,
/// [`REACH`] bins out: for a sound whose partials are not quite in the middle of their bins.
pub fn windowed_spectrum(sound: &[f32]) -> Vec<f64> {
    let len = sound.len() as f64;
    let windowed: Vec<f32> = sound
        .iter()
        .enumerate()
        .map(|(n, s)| {
            let x = 2.0 * PI * n as f64 / len;
            let w =
                0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos() - 0.01168 * (3.0 * x).cos();
            (f64::from(*s) * w) as f32
        })
        .collect();
    spectrum(&windowed)
}

/// Whether a bin is away from every multiple of `bin`.
pub fn is_off_partials(k: usize, bin: usize) -> bool {
    (k % bin).min(bin - k % bin) > REACH
}

#[allow(dead_code)] // Not every test that shares this file needs it.
/// The energy of a sound that is away from every multiple of `bin`, in decibels below all of it.
pub fn energy_off_partials(sound: &[f32], bin: usize) -> f64 {
    let bins = windowed_spectrum(sound);
    let energy =
        |bins: &mut dyn Iterator<Item = (usize, &f64)>| bins.map(|(_, a)| a * a).sum::<f64>();
    let all = energy(&mut bins.iter().enumerate());
    let off = energy(
        &mut bins
            .iter()
            .enumerate()
            .filter(|(k, _)| is_off_partials(*k, bin)),
    );
    10.0 * (off / all).log10()
}
