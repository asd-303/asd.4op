//! The shaper: bends the sound after the filter along a curve, harder with more drive.
//!
//! Bending makes partials far above the highest one that a sample rate holds, and they would
//! come back as tones that belong to no note. Each sample is therefore the average of the curve
//! between the input before and the input now, worked out from the curve's antiderivative,
//! which leaves out most of them.

/// The curve the shaper bends along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShaperCurve {
    /// Rounds the loud parts off and flattens them towards full height.
    #[default]
    Soft,
    /// Cuts everything above full height off.
    Hard,
    /// Folds what goes above full height back down, again and again.
    Fold,
}

impl ShaperCurve {
    pub const ALL: [ShaperCurve; 3] = [ShaperCurve::Soft, ShaperCurve::Hard, ShaperCurve::Fold];

    /// The curve a number stands for. Hosts may send fractional or out-of-range values.
    pub fn from_step(step: f64) -> Self {
        Self::ALL[step.round().clamp(0.0, 2.0) as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            ShaperCurve::Soft => "soft",
            ShaperCurve::Hard => "hard",
            ShaperCurve::Fold => "fold",
        }
    }

    /// Where the curve takes an input. Never beyond -1..=1.
    pub fn shape(self, x: f64) -> f64 {
        match self {
            ShaperCurve::Soft => x.tanh(),
            ShaperCurve::Hard => x.clamp(-1.0, 1.0),
            ShaperCurve::Fold => x.sin(),
        }
    }

    /// An antiderivative of [`Self::shape`].
    fn integral(self, x: f64) -> f64 {
        match self {
            // ln cosh x, written so that it does not overflow for large x.
            ShaperCurve::Soft => x.abs() + (-2.0 * x.abs()).exp().ln_1p() - std::f64::consts::LN_2,
            ShaperCurve::Hard if x.abs() <= 1.0 => 0.5 * x * x,
            ShaperCurve::Hard => x.abs() - 0.5,
            ShaperCurve::Fold => -x.cos(),
        }
    }
}

/// The shaper as the sound has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaper {
    pub on: bool,
    pub curve: ShaperCurve,
    /// 0..=1: how much louder the sound goes into the curve, up to +24 dB.
    pub drive: f32,
    /// 0..=1: how much of the bent sound is heard; the rest is the sound as it came in.
    pub mix: f32,
}

impl Default for Shaper {
    /// Off, so sounds from before it sound the same. Turned on, halfway there and all bent.
    fn default() -> Self {
        Self {
            on: false,
            curve: ShaperCurve::Soft,
            drive: 0.5,
            mix: 1.0,
        }
    }
}

/// What full drive adds to the sound going into the curve.
const HIGHEST_DRIVE_DB: f32 = 24.0;

impl Shaper {
    /// What the sound is multiplied by going into the curve.
    pub fn gain(&self) -> f32 {
        let drive = if self.drive.is_finite() {
            self.drive.clamp(0.0, 1.0)
        } else {
            0.0
        };
        10f32.powf(drive * HIGHEST_DRIVE_DB / 20.0)
    }

    fn mix(&self) -> f32 {
        if self.mix.is_finite() {
            self.mix.clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

/// Below this step between two inputs, the average of the curve between them is taken at the
/// middle, where dividing by the step would lose the digits.
const SMALLEST_STEP: f64 = 1e-6;

/// How far the shaper's sound comes behind the sound that goes in, in samples: the time the
/// way to twice the sample rate and back takes. The part of the sound that is not bent comes
/// as late, so that the two blend without a comb.
pub const SHAPER_DELAY: usize = CENTRE;

/// The length of the filter that halves the band on the way to twice the sample rate and on the
/// way back. Its centre is odd, so that its taps that are not 0 fall on every other sample.
const TAPS: usize = 47;
/// Half way along the filter, at twice the sample rate: as far behind as the filter puts the
/// sound each way, so as far as both ways put it at the sample rate.
const CENTRE: usize = (TAPS - 1) / 2;
/// The taps on every other sample, from the first tap: all but the centre that are not 0.
const SIDE_TAPS: usize = TAPS.div_ceil(2);
const _: () = assert!(CENTRE % 2 == 1 && SHAPER_DELAY < SIDE_TAPS);

/// How long the shaper takes to come in or to go when it is turned on or off.
const SWITCH_S: f32 = 0.005;

/// The last samples of a stream, the newest first.
#[derive(Clone, Copy, Debug)]
struct History {
    samples: [f32; SIDE_TAPS],
    newest: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            samples: [0.0; SIDE_TAPS],
            newest: 0,
        }
    }
}

impl History {
    fn push(&mut self, sample: f32) {
        self.newest = (self.newest + 1) % SIDE_TAPS;
        self.samples[self.newest] = sample;
    }

    /// The sample `back` samples before the newest.
    fn back(&self, back: usize) -> f32 {
        self.samples[(self.newest + SIDE_TAPS - back) % SIDE_TAPS]
    }

    /// The taps applied to the newest samples, the first tap to the newest.
    fn filtered(&self, taps: &[f32; SIDE_TAPS]) -> f32 {
        let samples = (0..SIDE_TAPS).map(|back| self.back(back));
        taps.iter()
            .zip(samples)
            .map(|(tap, sample)| tap * sample)
            .sum()
    }
}

/// The curve with the average between the input before and the input now.
#[derive(Clone, Copy, Debug, Default)]
struct Bend {
    /// The input before, as it went into the curve, and the curve and its integral there.
    before: Option<(f64, ShaperCurve, f64)>,
}

impl Bend {
    #[inline]
    fn next(&mut self, x: f64, curve: ShaperCurve) -> f32 {
        let integral = curve.integral(x);
        let bent = match self.before {
            // The integrals of two curves do not belong together.
            Some((before, was, _)) if was != curve => curve.shape(0.5 * (x + before)),
            Some((before, _, then)) if (x - before).abs() > SMALLEST_STEP => {
                (integral - then) / (x - before)
            }
            Some((before, ..)) => curve.shape(0.5 * (x + before)),
            None => curve.shape(x),
        };
        self.before = Some((x, curve, integral));
        bent as f32
    }
}

/// The shaper of one channel. It bends at twice the sample rate, so that the partials it makes
/// have twice the room before they come back as tones that belong to no note.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shaping {
    /// The taps of the filter that are not 0, but for the centre, which is one half.
    taps: [f32; SIDE_TAPS],
    input: History,
    /// The bent samples at twice the sample rate: those that fall on an input, and those in
    /// between.
    even: History,
    odd: History,
    bend: Bend,
    /// The gain and the mix at the end of the last block, which the next one moves on from.
    gain: f32,
    mix: f32,
    /// How far the shaper is in, 0..=1, as it comes in or goes.
    presence: f32,
}

impl Default for Shaping {
    fn default() -> Self {
        Self {
            taps: half_band(),
            input: History::default(),
            even: History::default(),
            odd: History::default(),
            bend: Bend::default(),
            gain: 1.0,
            mix: 1.0,
            presence: 0.0,
        }
    }
}

impl Shaping {
    /// `after_silence` says that nothing sounded in the block before, so there is nothing to
    /// blend from and the shaper can be all in or out at once.
    pub(crate) fn run(
        &mut self,
        out: &mut [f32],
        shaper: &Shaper,
        sample_rate: f32,
        after_silence: bool,
    ) {
        let goal = if shaper.on { 1.0 } else { 0.0 };
        if self.presence == 0.0 && goal == 0.0 {
            return;
        }
        let (gain, mix) = (shaper.gain(), shaper.mix());
        if self.presence == 0.0 {
            (self.gain, self.mix) = (gain, mix);
        }
        if after_silence {
            self.presence = goal;
        }
        let share = 1.0 / out.len().max(1) as f32;
        let (gain_step, mix_step) = ((gain - self.gain) * share, (mix - self.mix) * share);
        let presence_step = 1.0 / (SWITCH_S * sample_rate).max(1.0);
        let curve = shaper.curve;
        for sample in out.iter_mut() {
            self.gain += gain_step;
            self.mix += mix_step;
            self.input.push(*sample);
            // Up: the samples in between come from the filter, and those on an input are the
            // input from the centre's time.
            let between = 2.0 * self.input.filtered(&self.taps);
            let on_input = self.input.back(CENTRE / 2);
            let gain = f64::from(self.gain);
            let bent_between = self.bend.next(f64::from(between) * gain, curve);
            let bent_on_input = self.bend.next(f64::from(on_input) * gain, curve);
            self.even.push(bent_between);
            self.odd.push(bent_on_input);
            // Down: the other way round.
            let bent = 0.5 * self.odd.back(CENTRE.div_ceil(2)) + self.even.filtered(&self.taps);
            let dry = self.input.back(SHAPER_DELAY);
            let shaped = dry + self.mix * (bent - dry);
            self.presence = if goal > self.presence {
                (self.presence + presence_step).min(1.0)
            } else {
                (self.presence - presence_step).max(goal)
            };
            *sample = if self.presence == 1.0 {
                shaped
            } else {
                *sample + self.presence * (shaped - *sample)
            };
        }
        (self.gain, self.mix) = (gain, mix);
        if self.presence == 0.0 {
            *self = Self {
                taps: self.taps,
                ..Self::default()
            };
        }
    }

    pub(crate) fn clear(&mut self) {
        *self = Self {
            taps: self.taps,
            ..Self::default()
        };
    }
}

/// The taps of the half-band filter on every other sample: a sinc through a Kaiser window, so
/// that what is above the band is about 70 dB down.
fn half_band() -> [f32; SIDE_TAPS] {
    const BETA: f64 = 6.76;
    let bessel = |x: f64| {
        // The modified Bessel function of order 0, from its series.
        let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
        while term > 1e-12 * sum {
            term *= (x / (2.0 * k)).powi(2);
            sum += term;
            k += 1.0;
        }
        sum
    };
    let tap = |j: usize| {
        let k = 2 * j;
        let t = k as f64 - CENTRE as f64;
        let x = std::f64::consts::FRAC_PI_2 * t;
        let place = 2.0 * k as f64 / (TAPS - 1) as f64 - 1.0;
        let window = bessel(BETA * (1.0 - place * place).sqrt()) / bessel(BETA);
        0.5 * x.sin() / x * window
    };
    let taps: [f64; SIDE_TAPS] = std::array::from_fn(tap);
    // Together they let through as much as the centre: a steady sound stays as loud.
    let sum: f64 = taps.iter().sum();
    taps.map(|tap| (0.5 * tap / sum) as f32)
}
