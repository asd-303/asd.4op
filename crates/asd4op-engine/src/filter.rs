//! The filter of a voice: what it is set to, the response it is designed for, and its sound.
//!
//! It is a state-variable filter without a delay in its loop, so it stays stable however fast its
//! frequency moves. It takes the low and the band part out of what comes in, and every type is a
//! mix of these two with the input. The filter being off is one more such mix, and so another
//! type, another slope and the switch are all glided to in the same way.

use crate::bending::{self, Bending, Place};
use crate::drive::{Drive, bend_at_once};
use crate::env::{Env, EnvParams, EnvRates, EnvShape};
use crate::ladder::STAGES;
use crate::ladder_response;
use crate::laws::{feedback, push};
use crate::modulation::Offsets;
use crate::note_volume::Weights;
use crate::reach::may_move;
use crate::saturation::SaturationCurve;
use crate::unison::MAX_UNISON;
use crate::{Patch, Rules, Tap, Target};
use std::f32::consts::{FRAC_1_SQRT_2, LOG2_10, PI};

/// The frequencies it can be set and moved to, in Hz.
pub const FILTER_HZ_MIN: f32 = 20.0;
pub const FILTER_HZ_MAX: f32 = 20_000.0;

/// How far the envelope moves the frequency at 100 %.
const ENVELOPE_OCTAVES: f32 = 9.0;

/// Without resonance the response is as flat as it can be.
const FLAT: f32 = FRAC_1_SQRT_2;
/// How often full resonance doubles the loudness of the filter's own frequency: from [`FLAT`] to 10.
const HIGHEST_RESONANCE: f32 = 0.5 + LOG2_10;

/// How often full drive doubles the energy of quiet parts: until they are 24 dB louder.
const HIGHEST_DRIVE: f32 = 2.4 * LOG2_10;

/// How fast the filter follows its knobs and switches. After three times as long, a twentieth
/// of the way is left.
const GLIDE_S: f32 = 0.005;
/// What is left of a glide when it ends.
const ARRIVED: f32 = 1e-4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilterType {
    #[default]
    Low,
    High,
    Band,
    Notch,
}

impl FilterType {
    /// In the order of their numbers, which are saved in projects: append-only.
    pub const ALL: [FilterType; 4] = [
        FilterType::Low,
        FilterType::High,
        FilterType::Band,
        FilterType::Notch,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FilterType::Low => "low",
            FilterType::High => "high",
            FilterType::Band => "band",
            FilterType::Notch => "notch",
        }
    }

    /// The type with the nearest number.
    pub(crate) fn from_step(step: f64) -> Self {
        let last = Self::ALL.len() - 1;
        Self::ALL[(step.round().max(0.0) as usize).min(last)]
    }

    fn mix(self) -> Mix {
        let mix = |input, band, low| Mix { input, band, low };
        match self {
            FilterType::Low => mix(0.0, 0.0, 1.0),
            FilterType::High => mix(1.0, -1.0, -1.0),
            FilterType::Band => mix(0.0, 1.0, 0.0),
            FilterType::Notch => mix(1.0, -1.0, 0.0),
        }
    }
}

/// The filter's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterPatch {
    pub on: bool,
    pub filter_type: FilterType,
    /// Two filters in a row, so it falls off by 24 dB for each octave instead of 12.
    pub steep: bool,
    /// The poles of the ladder, 1..=4, in place of the type and the slope, or 0 for those.
    pub ladder: u8,
    pub hz: f32,
    /// 0..=1.
    pub resonance: f32,
    /// 0..=1. How much what goes into the filter is bent, or how hard the ladder is driven.
    pub drive: f32,
    /// -1..=1. How far, and which way, the envelope moves the frequency.
    pub envelope: f32,
    pub env: EnvParams,
    /// The envelope's levels, curves, loop and time scaling.
    pub env_shape: EnvShape,
    /// 0..=1. How much each note is bent after the filter, whether that is on or not.
    pub saturation: f32,
    pub saturation_curve: SaturationCurve,
}

impl Default for FilterPatch {
    fn default() -> Self {
        Self {
            on: false,
            filter_type: FilterType::Low,
            steep: false,
            ladder: 0,
            hz: 1000.0,
            resonance: 0.0,
            drive: 0.0,
            envelope: 0.0,
            env: EnvParams::default(),
            env_shape: EnvShape::default(),
            saturation: 0.0,
            saturation_curve: SaturationCurve::default(),
        }
    }
}

impl FilterPatch {
    /// How much louder or quieter the filter makes a frequency. Without drive, and without what
    /// a sample rate does to frequencies close to half of it. Of the ladder, for a sound too quiet for
    /// its limit, also beside the tone that it makes by itself.
    pub fn response(&self, hz: f32) -> f32 {
        self.responses()(hz)
    }

    /// [`Self::response`] for many frequencies.
    pub fn responses(&self) -> impl Fn(f32) -> f32 + use<> {
        let filter = *self;
        let ladder = (self.ladder > 0).then(|| {
            let poles = usize::from(self.ladder).min(STAGES);
            let around = feedback(self.resonance.clamp(0.0, 1.0), self.hz);
            ladder_response::Response::new(self.hz.into(), around.into(), poles)
        });
        move |hz| {
            if let Some(ladder) = &ladder {
                let [into, _] = push(0.0);
                return into * ladder.at(hz.into()) as f32;
            }
            let mix = filter.filter_type.mix();
            let one = mix.response(hz / filter.hz, damping(filter.resonance));
            if filter.steep {
                one * mix.response(hz / filter.hz, SECOND_DAMPING)
            } else {
                one
            }
        }
    }

    /// Where the frequency is while the envelope is at a level.
    pub fn hz_at(&self, envelope_level: f32) -> f32 {
        let hz = self.hz * (self.envelope * envelope_level * ENVELOPE_OCTAVES).exp2();
        hz.clamp(FILTER_HZ_MIN, FILTER_HZ_MAX)
    }
}

/// The resonance knob goes up in even steps of decibels.
fn damping(resonance: f32) -> f32 {
    (-resonance.clamp(0.0, 1.0) * HIGHEST_RESONANCE).exp2() / FLAT
}

/// The second filter in the row has no resonance, or the peak would be there twice.
const SECOND_DAMPING: f32 = 1.0 / FLAT;

/// How much of its input, and of the parts taken out of it, a filter lets out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mix {
    input: f32,
    band: f32,
    low: f32,
}

impl Mix {
    /// Lets everything through as it is.
    const THROUGH: Self = Self {
        input: 1.0,
        band: 0.0,
        low: 0.0,
    };

    /// `w` is the frequency as a multiple of the filter's own.
    fn response(self, w: f32, damping: f32) -> f32 {
        let (rest, band) = (1.0 - w * w, damping * w);
        let real = self.input * rest + self.low;
        let imaginary = (self.input + self.band) * band;
        real.hypot(imaginary) / rest.hypot(band)
    }

    fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
        Self {
            input: f(self.input, other.input),
            band: f(self.band, other.band),
            low: f(self.low, other.low),
        }
    }
}

/// Where the knobs and switches are, or are on their way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Position {
    /// The frequency's knob, in octaves above 1 Hz.
    octave: f32,
    resonance: f32,
    drive: f32,
    envelope: f32,
    first: Mix,
    second: Mix,
}

impl Position {
    fn of(patch: &FilterPatch) -> Self {
        let mix = patch.filter_type.mix();
        let position = Self {
            octave: patch.hz.clamp(FILTER_HZ_MIN, FILTER_HZ_MAX).log2(),
            resonance: patch.resonance.clamp(0.0, 1.0),
            drive: patch.drive.clamp(0.0, 1.0),
            envelope: patch.envelope.clamp(-1.0, 1.0),
            first: mix,
            second: if patch.steep { mix } else { Mix::THROUGH },
        };
        if patch.on { position } else { position.off() }
    }

    /// The same knobs with the filter off.
    fn off(self) -> Self {
        Self {
            drive: 0.0,
            first: Mix::THROUGH,
            second: Mix::THROUGH,
            ..self
        }
    }

    fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32 + Copy) -> Self {
        Self {
            octave: f(self.octave, other.octave),
            resonance: f(self.resonance, other.resonance),
            drive: f(self.drive, other.drive),
            envelope: f(self.envelope, other.envelope),
            first: self.first.zip(other.first, f),
            second: self.second.zip(other.second, f),
        }
    }

    /// Goes a share of the way to `target`. The last bit of it goes at once.
    fn towards(self, target: Self, share: f32) -> Self {
        self.zip(target, |from, to| {
            let left = (to - from) * (1.0 - share);
            if left.abs() < ARRIVED { to } else { to - left }
        })
    }
}

/// What the filter calculates a sample with.
#[derive(Clone, Copy, Debug)]
struct Settings {
    /// The frequency, as the filter needs it.
    tuning: f32,
    /// Of the first filter in the row.
    damping: f32,
    /// By how much quiet parts gain energy, less 1.
    drive: f32,
    first: Mix,
    second: Mix,
}

/// Where the filter's frequency is, in Hz.
fn frequency(position: &Position, envelope_level: f32, offsets: &Offsets, sample_rate: f32) -> f32 {
    let octave = position.octave + position.envelope * envelope_level * ENVELOPE_OCTAVES;
    // The limits come last, so that what goes down meets what goes up.
    let hz = offsets.moved(Target::FilterFrequency, octave.exp2());
    let highest = FILTER_HZ_MAX.min(0.49 * sample_rate);
    hz.min(highest).max(FILTER_HZ_MIN)
}

impl Settings {
    fn of(position: &Position, envelope_level: f32, offsets: &Offsets, sample_rate: f32) -> Self {
        let hz = frequency(position, envelope_level, offsets, sample_rate);
        Self {
            tuning: (PI * hz / sample_rate).tan(),
            damping: damping(offsets.moved(Target::Resonance, position.resonance)),
            drive: (position.drive * HIGHEST_DRIVE).exp2() - 1.0,
            first: position.first,
            second: position.second,
        }
    }

    fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32 + Copy) -> Self {
        Self {
            tuning: f(self.tuning, other.tuning),
            damping: f(self.damping, other.damping),
            drive: f(self.drive, other.drive),
            first: self.first.zip(other.first, f),
            second: self.second.zip(other.second, f),
        }
    }
}

/// One filter of the row: what its two integrators hold for each copy of the note.
#[derive(Clone, Copy, Debug, Default)]
struct TwoPoles([[f32; MAX_UNISON]; 2]);

impl TwoPoles {
    #[inline]
    fn next<const N: usize>(
        &mut self,
        input: [f32; N],
        tuning: f32,
        damping: f32,
        mix: &Mix,
    ) -> [f32; N] {
        let Self([band_states, low_states]) = self;
        // Solves the loop for this sample instead of waiting one sample for its end.
        let gain = 1.0 / (1.0 + tuning * (tuning + damping));
        let mut out = [0.0; N];
        for copy in 0..N {
            let (input, band_state, low_state) = (input[copy], band_states[copy], low_states[copy]);
            let band = gain * (band_state + tuning * (input - low_state));
            let low = low_state + tuning * band;
            band_states[copy] = 2.0 * band - band_state;
            low_states[copy] = 2.0 * low - low_state;
            out[copy] = mix.input * input + mix.band * damping * band + mix.low * low;
        }
        out
    }

    /// Ends what has faded far below hearing. Numbers that small are slow to calculate with.
    fn settle(&mut self) {
        for held in self.0.as_flattened_mut() {
            if held.abs() < 1e-20 {
                *held = 0.0;
            }
        }
    }
}

/// Everything about the filter that is the same for all voices.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shared {
    on: bool,
    target: Position,
    /// Whether drive bends at twice the sample rate, see [`Rules::drive_is_clean`].
    is_clean: bool,
    bending: bending::Shared,
}

impl Shared {
    pub(crate) fn new(patch: &Patch) -> Self {
        Self {
            on: patch.filter.on,
            is_clean: patch.rules.drive_is_clean(),
            target: Position::of(&patch.filter),
            bending: bending::Shared::new(&patch.filter, may_move(Target::Saturation, patch)),
        }
    }
}

/// The filter of one voice, and the saturation after it. The copies of a note share its envelope and
/// settings, and each has samples of its own.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Filter {
    env: Env,
    /// The envelope's rates for this voice's note.
    rates: EnvRates,
    /// `None` before the voice's first sample and while the filter is off.
    now: Option<(Position, Settings)>,
    /// Whether the voice has begun to sound, with the filter on or off.
    begun: bool,
    row: [TwoPoles; 2],
    drive: Drive,
    bending: Bending,
    /// How many samples after their envelopes the operators' sound comes in.
    pub(crate) late: usize,
}

/// The settings through a few samples, on a straight line.
pub(crate) struct Sweep {
    /// Of the filter that is not a ladder, or `None` while it is off.
    plain: Option<PlainSweep>,
    bending: Option<bending::Sweep>,
}

struct PlainSweep {
    now: Settings,
    step: Settings,
    /// Whether the second filter in the row does anything.
    steep: bool,
    /// Whether there is drive.
    bends: bool,
    /// Whether anything goes through [`Filter::drive`].
    is_driven: bool,
}

/// What a voice tells its filter for a block or a few samples of it.
pub(crate) struct Moves<'a, W> {
    pub(crate) offsets: &'a Offsets,
    pub(crate) sample_rate: f32,
    /// Gives how much the envelope of each operator counts in the volume of the note.
    pub(crate) weights: W,
}

impl<W: Fn() -> Weights> Moves<'_, W> {
    /// Where the filter is for the ladder and the saturation.
    fn place(&self, position: Option<&Position>, envelope_level: f32) -> impl Fn(f32) -> Place {
        let offsets = *self.offsets;
        // Without a filter there is no ladder, and it does not matter.
        let still = Position::of(&FilterPatch::default());
        let position = position.unwrap_or(&still);
        let place = Place {
            hz: frequency(position, envelope_level, &offsets, self.sample_rate),
            resonance: offsets.moved(Target::Resonance, position.resonance),
            drive: position.drive,
            saturation: 0.0,
        };
        move |amount| Place {
            saturation: offsets.moved(Target::Saturation, amount),
            ..place
        }
    }
}

impl Filter {
    /// The envelope's rates for a note whose times are multiplied by `times`.
    pub(crate) fn shape(
        &mut self,
        patch: &FilterPatch,
        rules: Rules,
        sample_rate: f32,
        times: f32,
    ) {
        let rates = EnvRates::shaped(&patch.env, &patch.env_shape, sample_rate, times);
        self.rates = rates.by(rules);
    }

    pub(crate) fn env_mut(&mut self) -> (&mut Env, &EnvRates) {
        (&mut self.env, &self.rates)
    }

    pub(crate) fn gate_on(&mut self) {
        self.env.gate_on(&self.rates);
    }

    pub(crate) fn gate_off(&mut self) {
        self.env.gate_off(&self.rates);
    }

    /// Gets ready for a block of samples. Returns whether the filter does anything in it. If so,
    /// [`Self::sweep`] has to be called for every few samples, and otherwise [`Self::rest`] once.
    pub(crate) fn begin(
        &mut self,
        shared: &Shared,
        moves: Moves<'_, impl Fn() -> Weights>,
        tap: Tap,
    ) -> bool {
        let &Moves {
            offsets,
            sample_rate,
            ..
        } = &moves;
        let is_new = !self.begun;
        let is_off = |(now, _): (Position, _)| now == now.off() && self.drive.is_out();
        if !shared.on && self.now.is_none_or(is_off) {
            self.now = None;
            self.row = Default::default();
        } else if self.now.is_none() {
            let start = if self.begun {
                shared.target.off()
            } else {
                // An attack of nothing is over with the first sample.
                self.env.advance(&self.rates, 1);
                shared.target
            };
            let is_driven = start.drive > 0.0 && !shared.bending.is_ladder();
            self.drive = Drive::new(is_driven && shared.is_clean);
            let settings = Settings::of(&start, self.env.level(), offsets, sample_rate);
            self.now = Some((start, settings));
        }
        self.begun = true;
        if tap != Tap::Mix {
            // Nothing goes through it.
            self.bending = Bending::default();
            self.row = Default::default();
            return self.now.is_some();
        }
        let bending = shared.bending.moved(offsets);
        let position = self.now.as_ref().map(|(position, _)| position);
        let place = moves.place(position, self.env.level());
        let bends = self
            .bending
            .begin(&bending, is_new, place, &moves.weights, sample_rate);
        bends || self.now.is_some()
    }

    /// Lets the envelope go on through samples that the filter does nothing to.
    pub(crate) fn rest(&mut self, samples: usize) {
        self.env.advance(&self.rates, samples);
    }

    /// The settings through the next few samples. The offsets of `moves` are those at their end.
    pub(crate) fn sweep(
        &mut self,
        shared: &Shared,
        moves: Moves<'_, impl Fn() -> Weights>,
        samples: usize,
    ) -> Option<Sweep> {
        if self.now.is_none() && !self.bending.is_in_use() {
            return None;
        }
        self.env.advance(&self.rates, samples);
        let share = (samples as f32 / (GLIDE_S * moves.sample_rate)).min(1.0);
        let next = self
            .now
            .map(|(position, _)| position.towards(shared.target, share));
        let place = moves.place(next.as_ref(), self.env.level());
        let bending = self.bending.sweep(
            &shared.bending.moved(moves.offsets),
            place,
            &moves.weights,
            moves.sample_rate,
            (share, samples),
        );
        // While all of the sound goes through the ladder.
        let is_heard = bending.is_none_or(|sweep| sweep.needs_plain());
        let plain = self.now.zip(next).map(|((position, start), next)| {
            let end = Settings::of(&next, self.env.level(), moves.offsets, moves.sample_rate);
            self.now = Some((next, end));
            let steep = position.second != Mix::THROUGH || next.second != Mix::THROUGH;
            if !is_heard {
                self.row[0] = TwoPoles::default();
            }
            if !steep || !is_heard {
                self.row[1] = TwoPoles::default();
            }
            for two_poles in &mut self.row {
                two_poles.settle();
            }
            let per_sample = 1.0 / samples as f32;
            let bends = is_heard && (position.drive > 0.0 || next.drive > 0.0);
            PlainSweep {
                now: start,
                step: end.zip(start, |end, start| (end - start) * per_sample),
                steep,
                bends,
                is_driven: self.drive.sweep(bends && shared.is_clean, share, samples),
            }
        });
        Some(Sweep { plain, bending })
    }

    /// The next sample of the first `N` copies, whose operators have these envelopes and are `heard` by so
    /// much.
    #[inline]
    pub(crate) fn next<const N: usize>(
        &mut self,
        input: [f32; N],
        (envelopes, heard): (&Weights, &Weights),
        sweep: &mut Sweep,
    ) -> [f32; N] {
        let Some(bending) = &mut sweep.bending else {
            return self.next_plain(input, &mut sweep.plain);
        };
        let into = self.bending.before(envelopes, heard, self.late, bending);
        let input = input.map(|x| x * into);
        let plain = if bending.needs_plain() {
            self.next_plain(input, &mut sweep.plain)
        } else {
            [0.0; N]
        };
        self.bending.next(input, plain, bending)
    }

    #[inline]
    fn next_plain<const N: usize>(
        &mut self,
        input: [f32; N],
        sweep: &mut Option<PlainSweep>,
    ) -> [f32; N] {
        let Some(sweep) = sweep else {
            return input;
        };
        let input = if sweep.is_driven {
            self.drive.next(input, sweep.now.drive)
        } else if sweep.bends {
            bend_at_once(input, sweep.now.drive)
        } else {
            input
        };
        let out = sweep.filter(&mut self.row, input);
        sweep.now = sweep.now.zip(sweep.step, |now, step| now + step);
        out
    }

    /// How late a note that has just begun comes out of it, in samples.
    pub(crate) fn delay(&self) -> usize {
        self.drive.ahead() + self.bending.ahead()
    }

    /// Whether the ladder or the saturation can still be heard after the operators are silent.
    pub(crate) fn sounds(&self) -> bool {
        self.bending.sounds()
    }

    /// Whether the filter without those still rings. When nothing comes in any more, what the two
    /// integrators of a filter hold only gets less, wherever its frequency goes, and with full resonance at
    /// 20 Hz it is silent after some two seconds.
    pub(crate) fn rings(&self) -> bool {
        // What is no number does not count, or it would ring for ever.
        let is_loud = |held: &f32| held.abs() >= bending::SILENT;
        // With them the volume of the note acts behind the filter, and it fades with that.
        !self.is_bending()
            && (self.row.iter()).any(|two_poles| two_poles.0.as_flattened().iter().any(is_loud))
    }

    /// Whether the ladder or the saturation does anything, or did in the last block.
    pub(crate) fn is_bending(&self) -> bool {
        self.bending.is_in_use()
    }

    /// Lets a sample of a new note go into it before the first that is heard. What it holds without
    /// drive, ladder or saturation is only what is heard.
    pub(crate) fn run_ahead<const N: usize>(
        &mut self,
        input: [f32; N],
        carriers: (&Weights, &Weights),
        sample_rate: f32,
    ) {
        if let Some(bending) = self.bending.still(sample_rate) {
            let plain = self.now.map(|(position, settings)| PlainSweep {
                now: settings,
                step: settings.zip(settings, |_, _| 0.0),
                steep: position.second != Mix::THROUGH,
                bends: position.drive > 0.0,
                is_driven: !self.drive.is_out(),
            });
            let mut sweep = Sweep {
                plain,
                bending: Some(bending),
            };
            self.next(input, carriers, &mut sweep);
        } else if let Some((_, settings)) = &self.now
            && !self.drive.is_out()
        {
            self.drive.next(input, settings.drive);
        }
    }

    /// As if a sample like this had gone into it, whatever is on.
    #[cfg(test)]
    pub(crate) fn spoil(&mut self, sample: f32) {
        let ones = [1.0; crate::NUM_OPS];
        self.run_ahead([sample], (&ones, &ones), 48_000.0);
        self.row[0].0[0][0] = sample;
    }

    /// Lets the second copy of the note go on from where the first one is.
    pub(crate) fn split(&mut self) {
        for held in self.row.iter_mut().flat_map(|two_poles| &mut two_poles.0) {
            held[1] = held[0];
        }
        self.drive.split();
        self.bending.split();
    }
}

impl PlainSweep {
    #[inline]
    fn filter<const N: usize>(&self, row: &mut [TwoPoles; 2], input: [f32; N]) -> [f32; N] {
        let now = &self.now;
        let [first, second] = row;
        let mut out = first.next(input, now.tuning, now.damping, &now.first);
        if self.steep {
            out = second.next(out, now.tuning, SECOND_DAMPING, &now.second);
        }
        out
    }
}
