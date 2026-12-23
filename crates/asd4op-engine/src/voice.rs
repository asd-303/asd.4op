//! One voice: a played note's operator phases, envelopes, feedback history and filter.

use crate::algorithm::Routing;
use crate::env::{Env, EnvRates, EnvShape};
use crate::filter::{self, Filter, Sweep};
use crate::lfo::RunningLfo;
use crate::matrix::{Controllers, Glide, key_position};
use crate::modulation::{Moment, OWN_RATIO, Offsets, SPAN, Source};
use crate::pitch_envelope::PitchLevel;
use crate::sine::sine_of_copy;
use crate::song::Song;
use crate::unison::{self, MAX_UNISON, Places};
use crate::wave::{self, Shape};
use crate::{DrawnWaves, MAX_MOD_INDEX, NUM_OPS, Patch, Tap, Target, pitch_hz};
use std::f32::consts::{PI, TAU as TAU32};
use std::f64::consts::{LN_2, TAU};
use std::sync::atomic::AtomicU32;

/// Everything a voice needs to render one block, worked out once per block.
pub(crate) struct Block<'a> {
    pub(crate) patch: &'a Patch,
    /// Goes up with every change of the patch.
    pub(crate) serial: u64,
    /// Whether the pitch envelope is followed with every sample, see
    /// [`PitchEnvelope::is_staged`](crate::PitchEnvelope).
    pub(crate) staged: bool,
    pub(crate) filter: &'a filter::Shared,
    /// As they are at the start of the block.
    pub(crate) unison: &'a unison::Settings,
    pub(crate) sample_rate: f32,
    /// Samples rendered before this block.
    pub(crate) clock: u64,
    /// As they are at the start of the block.
    pub(crate) controllers: &'a Controllers,
    /// As it is at the start of the block.
    pub(crate) song: &'a Song,
    pub(crate) source: Option<Source>,
    /// Routing at the start of the block, the routing it moves to, and the step per sample.
    pub(crate) routing: Routing,
    pub(crate) target: &'a Routing,
    pub(crate) ramp_step: f32,
    /// Operators that are or are becoming carriers; see [`Voice::is_idle`].
    pub(crate) audible: u8,
    pub(crate) tap: Tap,
    pub(crate) drawn: &'a DrawnWaves,
    /// Samples left at the start of the block of each operator's fade from its drawn wave
    /// before, and the length of a whole fade.
    pub(crate) fading: [u32; NUM_OPS],
    pub(crate) fade_len: u32,
}

impl Block<'_> {
    /// How far a staged pitch envelope at `level` moves the pitch, in semitones, while the
    /// amount is moved by `offsets`.
    fn bend_at(&self, level: PitchLevel, offsets: &Offsets) -> f32 {
        if self.staged {
            self.patch.pitch_envelope.semitones(level, offsets)
        } else {
            0.0
        }
    }

    /// What each operator plays in a span that starts `start` samples into the block, while
    /// its first partial goes from `now` to `next` cycles per sample, times up to `detune`.
    fn sounds(
        &self,
        start: u32,
        now: &Settings,
        next: &Settings,
        detune: f64,
    ) -> [Sound<'_>; NUM_OPS] {
        std::array::from_fn(|x| {
            let wave = self.patch.ops[x].wave;
            let increment = now.increment[x].max(next.increment[x]) * detune;
            let highest = wave::highest_partial(increment);
            match wave.shape {
                Shape::Sine => Sound::Sine,
                Shape::Noise => Sound::Noise,
                Shape::Saw | Shape::Square | Shape::Triangle => {
                    let most = highest.min(usize::from(wave.harmonics));
                    wave::classic(wave.shape)
                        .map_or(Sound::Sine, |bank| Sound::Table(bank.table(most)))
                }
                Shape::Drawn => {
                    let most = highest.min(usize::from(wave.partials));
                    let [now, before] = self.drawn.banks(x, wave.series);
                    let left = self.fading[x].saturating_sub(start);
                    if left == 0 {
                        Sound::Table(now.table(most))
                    } else {
                        let step = 1.0 / self.fade_len as f32;
                        Sound::Fading {
                            table: now.table(most),
                            from: before.table(most),
                            share: left as f32 * step,
                            step,
                        }
                    }
                }
            }
        })
    }
}

/// What a staged pitch envelope multiplies the frequencies of its target by in a span.
enum Bend {
    Still(f64),
    /// With each sample, as the mean over the way to the next.
    Moving([f64; SPAN]),
}

fn pitch_ratio(semitones: f32) -> f64 {
    f64::from((semitones / 12.0).exp2())
}

/// The mean of [`pitch_ratio`] while the pitch goes some way, both in semitones, and is `mean` in
/// the mean.
/// The phase of a wave is the integral of its frequency: with the ratio at one end of each sample
/// instead, a wave comes out of a fast fall early or late, by more the lower the sample rate is.
#[inline]
fn mean_ratio(mean: f32, way: f32) -> f64 {
    // Half of the way, in nepers.
    let half = f64::from(way) * (LN_2 / 24.0);
    let bulge = if half.abs() < 0.05 {
        1.0 + half * half / 6.0
    } else {
        half.sinh() / half
    };
    pitch_ratio(mean) * bulge
}

/// What an operator plays during a span.
#[derive(Clone, Copy)]
enum Sound<'a> {
    Sine,
    Noise,
    Table(&'a [AtomicU32]),
    /// A drawn wave whose tables fade from others. At the start of the span `share` of `from`
    /// is heard, which falls by `step` with each sample.
    Fading {
        table: &'a [AtomicU32],
        from: &'a [AtomicU32],
        share: f32,
        step: f32,
    },
}

/// The next value of an operator's noise, -1..1.
fn noise(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (*state >> 8) as f32 / (1 << 23) as f32 - 1.0
}

/// One value for each copy of a note, of which only as many count as the note has.
type EachCopy<T> = [T; MAX_UNISON];

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Voice {
    pub(crate) key: u8,
    pub(crate) velocity: f32,
    /// Aftertouch of this key alone.
    pub(crate) pressure: Glide,
    /// Higher = started later. Used to pick a voice to steal.
    pub(crate) age: u64,
    /// Key held: note on received, no note off yet.
    pub(crate) gate: bool,
    /// The key it sounds at, in semitones, gliding from one note to the next.
    pub(crate) pitch: Glide,
    /// Phase accumulators in cycles, 0..1. f64 so very low fixed frequencies stay exact.
    pub(crate) phase: [EachCopy<f64>; NUM_OPS],
    pub(crate) env: [Env; NUM_OPS],
    /// The envelopes' rates for this note, and the [`Block::serial`] of the patch they are for.
    rates: [EnvRates; NUM_OPS],
    serial: u64,
    pitch_env: Env<PitchLevel>,
    pitch_rates: EnvRates<PitchLevel>,
    /// How far a staged pitch envelope has moved the pitch, in semitones, or `None` when it starts
    /// anew. One that is not staged is a part of the offsets.
    bent: Option<f32>,
    lfo: RunningLfo,
    /// Last two raw outputs of each operator, for feedback.
    fb: [[EachCopy<f32>; 2]; NUM_OPS],
    filter: Filter,
    /// Where modulation has moved the voice to, or `None` before its first sample.
    offsets: Option<Offsets>,
    /// -1..=1, drawn for each note: where random pan puts it.
    pub(crate) random: f32,
    /// How loud the note is now, first on the left and then on the right, or `None` before its
    /// first sample. On each side: its first copy and Spread's second one, or, of a note in
    /// unison, all its copies together as the first.
    gains: Option<[[f32; 2]; 2]>,
    /// How many copies the note has beside the first: those of unison from its start on, or one
    /// from when Spread is turned up. They stay until the note ends. They have the envelopes, the
    /// LFO and the offsets of the first, and only their phases, their feedback and what their
    /// filters hold are their own.
    others: usize,
    /// Whether the note started with copies, so that Spread does nothing to it.
    in_unison: bool,
    /// Fading out, because a newer note took its place.
    fade: Option<Fade>,
    /// The state of each operator's noise, which the copies take turns with.
    pub(crate) noise: [u32; NUM_OPS],
}

/// How long a voice that a newer note takes the place of fades out for. Short, so that the
/// note it gives way to is not late, and long enough not to click.
const FADE_S: f32 = 0.005;

#[derive(Clone, Copy, Debug)]
struct Fade {
    gain: f32,
    step: f32,
}

/// The places of a note's copies through some samples: now, and their step per sample.
struct Placing {
    now: Places,
    step: Places,
}

impl Placing {
    fn still(places: Places) -> Self {
        Self {
            now: places,
            step: places.step_from(&places, 1),
        }
    }

    /// From where they are now to `next`, in so many samples.
    fn towards(&self, next: &Places, samples: usize) -> Self {
        Self {
            now: self.now,
            step: next.step_from(&self.now, samples),
        }
    }

    /// The most that the frequencies of one of the copies are multiplied by in the next samples.
    fn highest(&self, copies: usize, samples: usize) -> f64 {
        let ends = self.now.detune.iter().zip(&self.step.detune);
        ends.take(copies)
            .map(|(now, step)| now.max(now + step * samples as f64))
            .fold(0.0, f64::max)
    }
}

impl Voice {
    /// Gives a new note so many copies, two or more.
    pub(crate) fn start_unison(&mut self, copies: usize) {
        self.in_unison = true;
        self.others = copies.min(MAX_UNISON) - 1;
    }

    /// How many copies the note has from unison, 1 for a note alone.
    pub(crate) fn unison(&self) -> usize {
        if self.in_unison { 1 + self.others } else { 1 }
    }

    /// Turned up, Spread gives a note its second copy, which starts as the first one is now, so
    /// that the two add up to what it was.
    fn spread(&mut self) {
        for phase in &mut self.phase {
            phase[1] = phase[0];
        }
        for held in self.fb.as_flattened_mut() {
            held[1] = held[0];
        }
        self.filter.split();
        for [_, second] in self.gains.iter_mut().flatten() {
            *second = 0.0;
        }
        self.others = 1;
    }

    pub(crate) fn fade_out(&mut self, sample_rate: f32) {
        self.gate = false;
        if self.fade.is_none() {
            let step = 1.0 / (FADE_S * sample_rate).max(1.0);
            self.fade = Some(Fade { gain: 1.0, step });
        }
    }

    pub(crate) fn is_fading(&self) -> bool {
        self.fade.is_some()
    }

    /// How loud a voice that fades out still is, 1 for one that does not.
    pub(crate) fn fade_left(&self) -> f32 {
        self.fade.map_or(1.0, |fade| fade.gain)
    }

    /// Idle when every operator in `audible` (a bitmask) has an idle envelope.
    pub(crate) fn is_idle(&self, audible: u8) -> bool {
        (0..NUM_OPS).all(|x| audible & (1 << x) == 0 || self.env[x].is_idle())
    }

    pub(crate) fn is_gated(&self, audible: u8) -> bool {
        self.gate && !self.is_idle(audible)
    }

    /// Starts the envelopes for the voice's key and velocity, which are set before.
    pub(crate) fn gate_on(&mut self, patch: &Patch, sample_rate: f32, serial: u64) {
        self.gate = true;
        self.shape_envelopes(patch, sample_rate, serial);
        for (e, r) in self.env.iter_mut().zip(&self.rates) {
            e.gate_on(r);
        }
        // A new pitch does not click, as a new level would. So the pitch only goes on from where
        // it is if it is still on its way.
        if self.pitch_env.is_finished() {
            self.pitch_env = Env::default();
            self.bent = None;
        }
        self.pitch_env.gate_on(&self.pitch_rates);
        self.lfo.restart();
        self.filter.gate_on();
    }

    pub(crate) fn gate_off(&mut self) {
        self.gate = false;
        for (e, r) in self.env.iter_mut().zip(&self.rates) {
            e.gate_off(r);
        }
        self.pitch_env.gate_off(&self.pitch_rates);
        self.filter.gate_off();
    }

    /// Works out the rates of the envelopes for this note: their times scaled by the patch's
    /// envelope time, and each by the note's velocity and key as it says.
    fn shape_envelopes(&mut self, patch: &Patch, sample_rate: f32, serial: u64) {
        let times =
            |shape: &EnvShape| patch.envelope_time * shape.time_factor(self.velocity, self.key);
        self.rates = patch
            .ops
            .map(|op| EnvRates::shaped(&op.env, &op.env_shape, sample_rate, times(&op.env_shape)));
        let filter = &patch.filter;
        self.filter
            .shape(filter, sample_rate, times(&filter.env_shape));
        let pitch = &patch.pitch_envelope;
        self.pitch_rates = pitch.rates(sample_rate, patch.envelope_time, self.velocity, self.key);
        self.serial = serial;
    }

    /// Gets the envelopes ready for a block of `samples`: new rates if the patch changed, loops
    /// in time with the song.
    fn begin_envelopes(&mut self, b: &Block, samples: usize) {
        if self.serial != b.serial {
            self.shape_envelopes(b.patch, b.sample_rate, b.serial);
        }
        let beats = b.song.beats_after(0, b.sample_rate);
        let ahead = b.song.beats_after(samples as u64, b.sample_rate) - beats;
        let per_sample = ahead / samples.max(1) as f64;
        for (e, r) in self.env.iter_mut().zip(&self.rates) {
            e.keep_time(r, beats, per_sample);
        }
        let (filter_env, filter_rates) = self.filter.env_mut();
        filter_env.keep_time(filter_rates, beats, per_sample);
        self.pitch_env
            .keep_time(&self.pitch_rates, beats, per_sample);
    }

    /// Whether every operator in `audible` is through with its release. An end level that is
    /// not silent would hold the note for ever, so the voice then fades those out.
    #[inline]
    fn is_through(&self, audible: u8) -> bool {
        (0..NUM_OPS).all(|x| audible & (1 << x) == 0 || self.env[x].is_finished())
    }

    fn fade_ended(&mut self, audible: u8) {
        for x in (0..NUM_OPS).filter(|x| audible & (1 << x) != 0) {
            self.env[x].fade_out(&self.rates[x]);
        }
    }

    /// What this voice's sources ask for together, `samples` after the last time, which is at
    /// `clock`.
    fn next_offsets(&mut self, b: &Block, clock: u64, samples: usize) -> Offsets {
        let mut offsets = Offsets::default();
        let controllers = b.controllers;
        let from_start = (clock - b.clock) as u32;
        let played = [
            self.velocity,
            key_position(self.key),
            (self.pressure.after(from_start)).max(controllers.aftertouch.after(from_start)),
            controllers.bend.after(from_start),
            controllers.mod_wheel.after(from_start),
        ];
        controllers.add_to(&mut offsets, &played, from_start);
        if let Some(source) = b.source {
            let moment = Moment {
                key: self.key,
                velocity: self.velocity,
                clock,
            };
            source(&moment, &mut offsets);
        }
        // After the sources that can move the LFO itself.
        let seconds = samples as f64 / f64::from(b.sample_rate);
        // The first look of a note is not after any samples of the block.
        let into_block = clock - b.clock;
        let before = into_block.saturating_sub(samples as u64);
        let beats_after = |samples: u64| b.song.beats_after(samples, b.sample_rate);
        let beats = beats_after(before)..beats_after(into_block);
        self.lfo.advance(&b.patch.lfo, seconds, beats, &mut offsets);
        // Last, because the others can move its amount.
        if !b.staged {
            self.pitch_env.advance(&self.pitch_rates, samples);
            let level = self.pitch_env.level();
            b.patch.pitch_envelope.move_pitch(level, &mut offsets);
        }
        offsets
    }

    /// Whether a staged pitch envelope has arrived, and the pitch is where it says.
    fn bend_rests(&self, b: &Block, offsets: &Offsets) -> bool {
        (!b.staged || self.pitch_env.is_settled(&self.pitch_rates))
            && self.bent == Some(b.bend_at(self.pitch_env.level(), offsets))
    }

    /// What a staged pitch envelope does in the next samples, whose offsets lead to `offsets`.
    /// They are no more than [`SPAN`], unless it rests.
    fn next_bend(&mut self, b: &Block, offsets: &Offsets, samples: usize) -> Bend {
        let from = self.bent.unwrap_or_default();
        if samples > SPAN || self.bend_rests(b, offsets) {
            if b.staged {
                self.pitch_env.advance(&self.pitch_rates, samples);
            }
            self.bent = Some(b.bend_at(self.pitch_env.level(), offsets));
            return Bend::Still(pitch_ratio(from));
        }
        // How far the pitch is from where the envelope says, because a setting or a source has
        // just changed that. It goes there within the span.
        let away = from - b.bend_at(self.pitch_env.level(), offsets);
        let share = 1.0 / samples as f64;
        let left = |at: f64| away * (1.0 - at * share) as f32;
        let mut ratios = [0.0; SPAN];
        let amount = b.patch.pitch_envelope.moved_amount(offsets);
        if b.staged {
            self.pitch_env
                .trace(&self.pitch_rates, samples, |at, time, levels| {
                    let [from, mean, to] = levels.map(|level| level.semitones(amount));
                    let mean = mean + left(at + 0.5 * time);
                    let way = to - from + left(at + time) - left(at);
                    ratios[at as usize] += mean_ratio(mean, way) * time;
                });
        } else {
            for (n, ratio) in ratios[..samples].iter_mut().enumerate() {
                let (from, to) = (left(n as f64), left((n + 1) as f64));
                *ratio = mean_ratio(0.5 * (from + to), to - from);
            }
        }
        self.bent = Some(b.bend_at(self.pitch_env.level(), offsets));
        Bend::Moving(ratios)
    }

    /// Add this voice's next `out.len()` samples to `out`, the left channel, and to `right`, or
    /// both sides added up into `out` when there is no `right`.
    pub(crate) fn render(&mut self, out: &mut [f32], mut right: Option<&mut [f32]>, b: &Block) {
        let global = &b.patch.global;
        if global.spreads() && self.others == 0 {
            self.spread();
        }
        let copies = 1 + self.others;
        let transpose = global.transpose();

        self.begin_envelopes(b, out.len());
        let mut clock = b.clock;
        // A new note starts where its sources are, and does not run there from the patch.
        let mut offsets = match self.offsets {
            Some(offsets) => offsets,
            None => self.next_offsets(b, clock, 1),
        };
        let mut hz = self.hz_after(0, transpose);
        if self.bent.is_none() {
            self.bent = Some(b.bend_at(self.pitch_env.level(), &offsets));
        }
        let mut now = Settings::of(self, b, &offsets, hz);
        let mut routing = b.routing;

        let len = out.len();
        let sides = global.sides(self.key, self.random);
        // The sides glide through the block. In unison the detune and the width can move too.
        let sides_before = self
            .gains
            .map_or(sides, |gains| gains.map(|[first, _]| first));
        let unison_places = |samples: usize, offsets: &Offsets| {
            let share = samples as f32 / len.max(1) as f32;
            let sides = [0, 1].map(|s| sides_before[s] + (sides[s] - sides_before[s]) * share);
            let (detune, width) = b.unison.after(samples as u32, offsets);
            Places::of(copies, detune, width, sides)
        };
        let turned = self.in_unison && b.unison.are_moving();
        let gains;
        let mut placing = if self.in_unison {
            gains = sides.map(|side| [side, 0.0]);
            Placing::still(unison_places(0, &offsets))
        } else {
            let places = if self.others > 0 {
                global.spread_places(sides)
            } else {
                Places::alone(sides)
            };
            gains = places.gains.map(|[first, second, ..]| [first, second]);
            let now = Places {
                gains: Places::first(self.gains.unwrap_or(gains), [1.0; 2]).gains,
                ..places
            };
            Placing {
                now,
                step: places.step_from(&now, len),
            }
        };
        // Offsets that no source holds any more still have to run back to nothing.
        let gliding = self.pitch.is_moving();
        let modulated = gliding
            || b.source.is_some()
            || b.controllers.are_moving()
            || self.pressure.is_moving()
            || offsets != Offsets::default()
            || self.lfo.is_moving(&b.patch.lfo)
            || (b.patch.pitch_envelope.moves() && !self.pitch_env.is_settled(&self.pitch_rates))
            || !self.bend_rests(b, &offsets)
            || turned;
        let samples = out.len() as u32;
        let filtered = self.filter.begin(b.filter, &offsets, b.sample_rate);
        if !filtered {
            self.filter.rest(out.len());
        }
        let span = if modulated || filtered {
            SPAN
        } else {
            len.max(1)
        };
        // A filter alone needs the short spans, but its sources need to be asked only once.
        let still = (!modulated).then(|| self.next_offsets(b, clock + len as u64, len));
        let mut start = 0;
        while start < len {
            let into_block = (clock - b.clock) as u32;
            let mut samples = span.min(len - start);
            if still.is_none() {
                let beats_after = |samples: usize| {
                    let samples = u64::from(into_block) + samples as u64;
                    b.song.beats_after(samples, b.sample_rate)
                };
                let lfo = &b.patch.lfo;
                samples = (self.lfo).samples_to_look(lfo, b.sample_rate, beats_after, samples);
            }
            let end = start + samples;
            let left = &mut out[start..end];
            let right = right.as_deref_mut().map(|right| &mut right[start..end]);
            start = end;
            clock += samples as u64;
            let next_offsets = match still {
                Some(still) => still,
                None => self.next_offsets(b, clock, samples),
            };
            let sweep = self
                .filter
                .sweep(b.filter, &next_offsets, b.sample_rate, samples);
            let next_hz = if gliding {
                self.hz_after((clock - b.clock) as u32, transpose)
            } else {
                hz
            };
            let bend = self.next_bend(b, &next_offsets, samples);
            if self.in_unison {
                placing = if turned || next_offsets != offsets || sides != sides_before {
                    let next = unison_places(end, &next_offsets);
                    placing.towards(&next, samples)
                } else {
                    Placing::still(placing.now)
                };
            }
            let steady = next_offsets == offsets && next_hz == hz && !turned;
            // A ratio jumps to the next one at once: on a way there it would be out of tune.
            if !steady && offsets.take_ratios(&next_offsets) {
                now = Settings::of(self, b, &offsets, hz);
            }
            let next = if steady {
                now
            } else {
                Settings::of(self, b, &next_offsets, next_hz)
            };
            let target = b.patch.pitch_envelope.target;
            let detune = placing.highest(copies, samples);
            let playing = match bend {
                Bend::Still(ratio) => {
                    let (now, next) = (now.bent(ratio, target), next.bent(ratio, target));
                    let span = Span {
                        left,
                        right,
                        sweep,
                        sounds: b.sounds(into_block, &now, &next, detune),
                        bend: None,
                    };
                    if steady {
                        let still = Settings::STILL;
                        self.render_span::<false>(span, b, &mut routing, now, still, &mut placing)
                    } else {
                        let step = next.step_from(&now, samples);
                        self.render_span::<true>(span, b, &mut routing, now, step, &mut placing)
                    }
                }
                Bend::Moving(ratios) => {
                    let highest = ratios[..samples].iter().copied().fold(0.0, f64::max);
                    let (from, to) = (now.bent(highest, target), next.bent(highest, target));
                    let span = Span {
                        left,
                        right,
                        sweep,
                        sounds: b.sounds(into_block, &from, &to, detune),
                        bend: Some(&ratios),
                    };
                    let step = next.step_from(&now, samples);
                    self.render_span::<true>(span, b, &mut routing, now, step, &mut placing)
                }
            };
            now = next;
            offsets = next_offsets;
            hz = next_hz;
            if !playing {
                break;
            }
        }
        if self.fade.is_some_and(|fade| fade.gain <= 0.0) {
            *self = Voice::default();
            return;
        }
        self.gains = Some(gains);
        self.offsets = Some(offsets);
        self.pressure.advance(samples);
        self.pitch.advance(samples);
    }

    /// The frequency of the key it sounds at, moved by `transpose` semitones, so many samples
    /// into the block.
    fn hz_after(&self, samples: u32, transpose: f32) -> f32 {
        pitch_hz(self.pitch.after(samples) + transpose)
    }

    /// Adds samples whose settings start at `now` and, if they are `MOVING`, change by `step`
    /// with each. Returns whether the voice still sounds.
    fn render_span<const MOVING: bool>(
        &mut self,
        span: Span,
        b: &Block,
        g: &mut Routing,
        now: Settings,
        step: Settings,
        placing: &mut Placing,
    ) -> bool {
        // A number the compiler knows lets it work out several copies at once.
        match 1 + self.others {
            1 => self.render_copies::<MOVING, 1>(span, b, g, now, step, placing),
            2 => self.render_copies::<MOVING, 2>(span, b, g, now, step, placing),
            3 | 4 => self.render_copies::<MOVING, 4>(span, b, g, now, step, placing),
            _ => self.render_copies::<MOVING, MAX_UNISON>(span, b, g, now, step, placing),
        }
    }

    /// [`Self::render_span`] for a note of up to `N` copies. Those it does not have are silent.
    fn render_copies<const MOVING: bool, const N: usize>(
        &mut self,
        span: Span,
        b: &Block,
        g: &mut Routing,
        mut now: Settings,
        step: Settings,
        placing: &mut Placing,
    ) -> bool {
        let Span {
            left,
            mut right,
            mut sweep,
            sounds,
            bend,
        } = span;
        let ramping = g != b.target;
        for (i, s) in left.iter_mut().enumerate() {
            if ramping {
                g.step(b.target, b.ramp_step);
            }
            let env: [f32; NUM_OPS] = std::array::from_fn(|x| self.env[x].next(&self.rates[x]));
            let playing = match bend {
                Some(ratios) if MOVING => now.bent(ratios[i], b.patch.pitch_envelope.target),
                _ => now,
            };
            let mut play = Play {
                sounds: &sounds,
                noise: &mut self.noise,
                sample: i,
            };
            let (op_out, modulation) = operate::<N>(
                &mut self.phase,
                &mut self.fb,
                &env,
                g,
                &playing,
                &placing.now.detune,
                &mut play,
            );
            let [to_left, to_right] = match b.tap {
                Tap::Mix => {
                    let mut mix = carriers(g, &op_out);
                    if let Some(sweep) = &mut sweep {
                        mix = self.filter.next(mix, sweep);
                    }
                    let mut fading = 1.0;
                    if let Some(fade) = &mut self.fade {
                        fade.gain -= fade.step;
                        if fade.gain <= 0.0 {
                            return false;
                        }
                        fading = fade.gain;
                    }
                    let (gains, steps) = (&mut placing.now.gains, &placing.step.gains);
                    let mut sides = [0.0; 2];
                    for side in 0..2 {
                        for copy in 0..N {
                            // In this order, as it always was, for the last bit.
                            sides[side] += mix[copy] * now.gain * fading * gains[side][copy];
                            gains[side][copy] += steps[side][copy];
                        }
                    }
                    sides
                }
                // Of the first copy.
                Tap::Op(x) => [op_out.get(x).map_or(0.0, |out| out[0]); 2],
                Tap::Mod(x) => [modulation.get(x).map_or(0.0, |out| out[0]); 2],
            };
            match right.as_deref_mut() {
                Some(right) => {
                    *s += to_left;
                    right[i] += to_right;
                }
                // Halving and doubling are exact, so a note in the middle keeps its samples.
                None => *s += 0.5 * (to_left + to_right),
            }
            if self.is_through(b.audible) {
                if self.is_idle(b.audible) {
                    return false;
                }
                self.fade_ended(b.audible);
            }
            if MOVING {
                now.advance(&step);
                let detune = &mut placing.now.detune[..N];
                for (detune, step) in detune.iter_mut().zip(&placing.step.detune) {
                    *detune += step;
                }
            }
        }
        true
    }
}

/// The samples a voice adds to in one span, the filter's settings through them, and what each
/// operator plays, and what the pitch envelope multiplies the pitch by with each sample.
struct Span<'a, 'b> {
    left: &'a mut [f32],
    right: Option<&'a mut [f32]>,
    sweep: Option<Sweep>,
    sounds: [Sound<'b>; NUM_OPS],
    bend: Option<&'b [f64; SPAN]>,
}

/// What the operators play at one sample of a span.
struct Play<'a, 'b> {
    sounds: &'a [Sound<'b>; NUM_OPS],
    noise: &'a mut [u32; NUM_OPS],
    /// Samples since the span began.
    sample: usize,
}

impl Play<'_, '_> {
    /// The value of operator `x`'s wave, `cycles` into it.
    #[inline]
    fn wave(&mut self, x: usize, cycles: f64) -> f32 {
        match self.sounds[x] {
            Sound::Sine => (TAU * cycles).sin() as f32,
            Sound::Noise => noise(&mut self.noise[x]),
            Sound::Table(table) => wave::read(table, cycles),
            Sound::Fading {
                table,
                from,
                share,
                step,
            } => {
                let (new, old) = (wave::read(table, cycles), wave::read(from, cycles));
                // So many samples into the span, whether or not it sounded before.
                let share = (share - step * self.sample as f32).max(0.0);
                new + (old - new) * share
            }
        }
    }
}

/// What the carriers of each copy add up to, with no compensation for their number.
#[inline]
fn carriers<const N: usize>(g: &Routing, op_out: &[[f32; N]; NUM_OPS]) -> [f32; N] {
    let mut sum = [0.0; N];
    for (heard, out) in g.carrier.iter().zip(op_out) {
        for copy in 0..N {
            sum[copy] += heard * out[copy];
        }
    }
    sum
}

/// One sample of the operators of the first `N` copies of a note, whose phase steps are multiplied
/// by `detune`. Returns what each operator puts out and the modulation that arrives at each.
#[inline]
fn operate<const N: usize>(
    phase: &mut [EachCopy<f64>; NUM_OPS],
    fb: &mut [[EachCopy<f32>; 2]; NUM_OPS],
    env: &[f32; NUM_OPS],
    g: &Routing,
    now: &Settings,
    detune: &EachCopy<f64>,
    play: &mut Play,
) -> ([[f32; N]; NUM_OPS], [[f32; N]; NUM_OPS]) {
    let mut op_out = [[0.0f32; N]; NUM_OPS];
    let mut modulation = [[0.0f32; N]; NUM_OPS];
    // D first: every modulator is ready before the operators it modulates.
    for x in (0..NUM_OPS).rev() {
        let phase = &mut phase[x];
        let mut moved = [0.0f32; N];
        for (edges, out) in g.edge[x + 1..].iter().zip(&op_out[x + 1..]) {
            for copy in 0..N {
                moved[copy] += edges[x] * out[copy];
            }
        }
        for moved in &mut moved {
            *moved *= now.index;
        }
        modulation[x] = moved;
        let depth = now.level[x] * g.on[x];
        // An operator at level 0 or settled off is silent: skip its sine.
        if depth != 0.0 {
            let feedback = Target::Feedback.moved(g.feedback[x], now.feedback) * PI * 0.5;
            let [last, before] = &mut fb[x];
            let mut raw = [0.0; N];
            match play.sounds[x] {
                // As it always was, so projects from before sound the same.
                Sound::Sine => {
                    for copy in 0..N {
                        let held = feedback * (last[copy] + before[copy]);
                        let angle = (TAU * phase[copy]) as f32 + moved[copy] + held;
                        raw[copy] = sine_of_copy::<N>(angle);
                    }
                }
                // Phase modulation moves where a table is read, as it moves the sine.
                _ => {
                    for copy in 0..N {
                        let held = feedback * (last[copy] + before[copy]);
                        let cycles = f64::from((moved[copy] + held) / TAU32);
                        raw[copy] = play.wave(x, phase[copy] + cycles);
                    }
                }
            }
            for copy in 0..N {
                before[copy] = last[copy];
                last[copy] = raw[copy];
                op_out[x][copy] = raw[copy] * env[x] * depth;
            }
        }
        for copy in 0..N {
            // Less than two cycles, so what is left of it is this and needs no call.
            let next = phase[copy] + now.increment[x] * detune[copy];
            phase[copy] = if next >= 1.0 { next - 1.0 } else { next };
        }
    }
    (op_out, modulation)
}

/// The targets that move the pitch of one operator.
const OWN_PITCH: [Target; NUM_OPS] = [
    Target::PitchA,
    Target::PitchB,
    Target::PitchC,
    Target::PitchD,
];

/// What a voice plays with at one moment: the patch, moved by the voice's offsets.
#[derive(Clone, Copy)]
struct Settings {
    /// Cycles per sample.
    increment: [f64; NUM_OPS],
    level: [f32; NUM_OPS],
    /// The offset, not where it leads: the feedback it moves glides by itself, see
    /// [`Routing::feedback`].
    feedback: f32,
    /// Radians by which a modulator at full level moves the phase.
    index: f32,
    gain: f32,
}

impl Settings {
    /// The step of settings that do not move.
    const STILL: Self = Self {
        increment: [0.0; NUM_OPS],
        level: [0.0; NUM_OPS],
        feedback: 0.0,
        index: 0.0,
        gain: 0.0,
    };

    /// `key_hz` is the frequency of the key the voice sounds at. A frequency may be above Nyquist
    /// until [`Self::bent`] has moved it.
    fn of(voice: &Voice, b: &Block, offsets: &Offsets, key_hz: f32) -> Self {
        const LEVEL: [Target; NUM_OPS] = [
            Target::LevelA,
            Target::LevelB,
            Target::LevelC,
            Target::LevelD,
        ];
        let ops = &b.patch.ops;
        let every_pitch = offsets.moved(Target::Pitch, 1.0);
        Self {
            increment: std::array::from_fn(|x| {
                let pitch = every_pitch * offsets.moved(OWN_PITCH[x], 1.0);
                let hz = ops[x].moved_hz(key_hz, OWN_RATIO[x], offsets) * f64::from(pitch);
                hz / f64::from(b.sample_rate)
            }),
            level: std::array::from_fn(|x| offsets.moved(LEVEL[x], ops[x].level.clamp(0.0, 1.0))),
            feedback: offsets.of(Target::Feedback),
            index: MAX_MOD_INDEX * offsets.moved(Target::FmDepth, 1.0),
            gain: offsets.moved(Target::Volume, b.patch.gain) * voice.velocity,
        }
    }

    /// With the pitch of `target` multiplied by `ratio`, and every frequency below half a cycle,
    /// so one above Nyquist cannot misbehave at low sample rates.
    #[inline]
    fn bent(mut self, ratio: f64, target: Target) -> Self {
        for (increment, own) in self.increment.iter_mut().zip(OWN_PITCH) {
            if target == Target::Pitch || target == own {
                *increment *= ratio;
            }
            *increment = increment.clamp(0.0, 0.499_999);
        }
        self
    }

    /// The step per sample that leads from `start` to these settings.
    fn step_from(&self, start: &Self, samples: usize) -> Self {
        let share = 1.0 / samples as f32;
        let step = |end: f32, start: f32| (end - start) * share;
        Self {
            increment: std::array::from_fn(|x| {
                (self.increment[x] - start.increment[x]) / samples as f64
            }),
            level: std::array::from_fn(|x| step(self.level[x], start.level[x])),
            feedback: step(self.feedback, start.feedback),
            index: step(self.index, start.index),
            gain: step(self.gain, start.gain),
        }
    }

    #[inline]
    fn advance(&mut self, step: &Self) {
        for x in 0..NUM_OPS {
            self.increment[x] += step.increment[x];
            self.level[x] += step.level[x];
        }
        self.feedback += step.feedback;
        self.index += step.index;
        self.gain += step.gain;
    }
}
