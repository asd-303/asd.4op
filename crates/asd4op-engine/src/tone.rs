//! Tone: tilts the whole sound around a middle frequency, the lows down and the highs up for a
//! brighter sound, the other way for a darker one.

/// The frequency that tone leaves as it was.
const MIDDLE_HZ: f32 = 1000.0;
/// How much louder the highs get, and how much quieter the lows, at either end.
const TILT_DB: f32 = 6.0;

/// The tone of one channel.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tilt {
    /// What is below the middle frequency. It follows the sound even at no tilt, so that a
    /// tilt can start at any time without a jump.
    low: f32,
    /// The tone at the end of the last block, which the next one moves on from.
    tone: f32,
}

/// The gains of the lows and of the highs.
fn gains(tone: f32) -> (f32, f32) {
    let high = 10f32.powf(tone * TILT_DB / 20.0);
    (1.0 / high, high)
}

impl Tilt {
    /// `tone` is -1..=1. `after_silence` says that nothing sounded in the block before, so the
    /// tone can be where it is set at once.
    pub(crate) fn run(
        &mut self,
        out: &mut [f32],
        tone: f32,
        sample_rate: f32,
        after_silence: bool,
    ) {
        let tone = if tone.is_finite() {
            tone.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        if after_silence {
            self.tone = tone;
        }
        let follow = 1.0 - (-std::f32::consts::TAU * MIDDLE_HZ / sample_rate).exp();
        if tone == 0.0 && self.tone == 0.0 {
            for sample in out.iter() {
                self.low += follow * (sample - self.low);
            }
        } else {
            let (mut low_gain, mut high_gain) = gains(self.tone);
            let (low_end, high_end) = gains(tone);
            let share = 1.0 / out.len().max(1) as f32;
            let (low_step, high_step) =
                ((low_end - low_gain) * share, (high_end - high_gain) * share);
            for sample in out.iter_mut() {
                low_gain += low_step;
                high_gain += high_step;
                self.low += follow * (*sample - self.low);
                *sample = low_gain * self.low + high_gain * (*sample - self.low);
            }
        }
        self.tone = tone;
        // Numbers that small are slow to calculate with.
        if self.low.abs() < 1e-20 {
            self.low = 0.0;
        }
    }
}
