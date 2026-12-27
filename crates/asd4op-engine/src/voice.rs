//! One voice: a played note's operator phases, envelopes, feedback history and filter.

use crate::algorithm::Routing;
use crate::band_edge;
use crate::env::{Env, EnvRates, EnvShape};
use crate::filter::{self, Filter, Moves, Sweep};
use crate::fm::{self, Raised, Upward, Waves};
use crate::half_band::{DELAY_DOWN, Rest, Rows};
use crate::lfo::RunningLfo;
use crate::matrix::{Controllers, Glide, key_position, octaves_from_middle_c};
use crate::modulation::{Moment, OWN_RATIO, Offsets, SPAN, Source};
use crate::note_volume::{self, Weights};
use crate::phase_rate::{PhaseRate, Pull};
use crate::pitch_envelope::PitchLevel;
use crate::rules::Rules;
use crate::sine::sine_of_copy;
use crate::soft_top::{Curve, SoftTop};
use crate::song::Song;
use crate::sync::{Cycles, HardSync, MOST_RUNS};
use crate::unison::{self, MAX_UNISON, Places};
use crate::wave::{self, Bank, Shape};
use crate::{
    DrawnWaves, MAX_MOD_INDEX, NUM_OPS, OpPatch, Patch, Route, Tap, Target, VoiceMode, pitch_hz,
};
use std::f32::consts::{PI, SQRT_2, TAU as TAU32};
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
    /// The curves of the soft top for voices at the sample rate, and for those at twice that.
    pub(crate) soft_top: &'a [Curve; 2],
    /// As they are at the start of the block.
    pub(crate) unison: &'a unison::Settings,
    pub(crate) sample_rate: f32,
    /// Samples rendered before this block.
    pub(crate) clock: u64,
    /// As they are at the start of the block.
    pub(crate) controllers: &'a Controllers,
    /// How much of the way sources move the volume by a share of it, 0..=1; the rest is added.
    pub(crate) by_share: Glide,
    /// As it is at the start of the block.
    pub(crate) song: &'a Song,
    pub(crate) source: Option<Source>,
    /// Routing at the start of the block, the routing it moves to, and the step per sample.
    pub(crate) routing: Routing,
    pub(crate) target: &'a Routing,
    pub(crate) ramp_step: f32,
    /// Which operator restarts each of them, see [`Patch::leaders`].
    pub(crate) leaders: [Option<usize>; NUM_OPS],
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

    /// The tables of operator `x`, or `None` for a wave without tables.
    fn bank(&self, x: usize) -> Option<Bank<'_>> {
        let wave = &self.patch.ops[x].wave;
        match wave.shape {
            Shape::Drawn => Some(self.drawn.banks(x, wave.series)[0]),
            shape => wave::classic(shape),
        }
    }

    /// The place of operator `x`'s table while its first partial goes `increment` cycles per
    /// sample, or its phase goes as fast with up to `most` partials.
    fn table_place(&self, x: usize, bank: &Bank, increment: f64, most: Option<usize>) -> usize {
        let highest = wave::highest_partial(increment).min(usize::from(self.partials_set(x)));
        bank.place(most.map_or(highest, |most| most.min(highest)))
    }

    /// How many partials operator `x` is set to have.
    fn partials_set(&self, x: usize) -> u16 {
        let wave = &self.patch.ops[x].wave;
        match wave.shape {
            Shape::Drawn => wave.partials,
            _ => wave.harmonics,
        }
    }

    /// What operator `x` plays in a span that starts `start` samples into the block, with its
    /// table on the `way`.
    fn sound(&self, x: usize, start: u32, way: TableWay) -> Sound<'_> {
        let Some(bank) = self.bank(x) else {
            return match self.patch.ops[x].wave.shape {
                Shape::Noise => Sound::Noise,
                _ => Sound::Sine,
            };
        };
        match (way, self.fading_in(x, start)) {
            (TableWay::At(place), None) => Sound::Table(bank.table(place)),
            (way, fade) => Sound::Moving(Moving { bank, way, fade }),
        }
    }

    /// The fade of operator `x`'s drawn wave, if one goes on so many samples into the block.
    fn fading_in(&self, x: usize, start: u32) -> Option<Fading<'_>> {
        let left = match self.patch.ops[x].wave.shape {
            Shape::Drawn => self.fading[x].saturating_sub(start),
            _ => 0,
        };
        let step = 1.0 / self.fade_len as f32;
        (left > 0).then(|| Fading {
            from: self.drawn.banks(x, self.patch.ops[x].wave.series)[1],
            share: left as f32 * step,
            step,
        })
    }

    /// [`tapped`], with the top of the waves rounded off if the voice does so.
    #[inline]
    fn heard<const N: usize>(
        &self,
        g: &Routing,
        sounds: &[Sound; NUM_OPS],
        ops: OpsOut<N>,
        soft_top: &mut SoftTop,
        curve: &Curve,
    ) -> [f32; N] {
        if self.tap != Tap::Mix || !soft_top.is_in_use() {
            return tapped(self.tap, g, ops);
        }
        softened(g, sounds, &ops.0, soft_top, curve)
    }

    /// How strongly operator `from` can move the phase of `to` in the block, 0..=1.
    fn edge(&self, from: usize, to: usize) -> f32 {
        let edge = |routing: &Routing| routing.edge[from][to] * routing.on[from];
        edge(&self.routing).max(edge(self.target))
    }

    /// The same for how strongly it can raise its frequency.
    fn raising(&self, from: usize, to: usize) -> f32 {
        let edge = |routing: &Routing| routing.raising[from][to] * routing.on[from];
        edge(&self.routing).max(edge(self.target))
    }

    /// Whether an operator can raise the frequency of `x` in the block.
    fn is_raised(&self, x: usize) -> bool {
        (x + 1..NUM_OPS).any(|from| self.raising(from, x) > 0.0)
    }

    /// Whether an operator that is heard as it is set, or any if they are `modulated`, raises the
    /// frequency of another.
    fn raises(&self, modulated: bool) -> bool {
        (self.routing.raises() || self.target.raises())
            && (0..NUM_OPS).any(|from| {
                (modulated || self.patch.ops[from].level > 0.0)
                    && (0..from).any(|to| self.raising(from, to) > 0.0)
            })
    }

    /// The gain that sources move to by `offsets`, so many samples into the block.
    fn volume(&self, offsets: &Offsets, samples: u32) -> f32 {
        let offset = offsets.of(Target::Volume);
        let by = |rules: Rules| rules.moved(Target::Volume, self.patch.gain, offset);
        let share = self.by_share.after(samples);
        if share == 0.0 {
            by(Rules::FIRST)
        } else if share == 1.0 {
            by(Rules::NEWEST)
        } else {
            by(Rules::FIRST) + (by(Rules::NEWEST) - by(Rules::FIRST)) * share
        }
    }

    /// Whether an operator that is heard as it is set, or any if they are `modulated`, moves the
    /// phase of one that plays from tables, or raises its frequency. Not if noise does so too: what
    /// folds then is noise in noise, and without it the sound would be another one.
    fn turns_tables(&self, modulated: bool) -> bool {
        let follow = self.patch.rules.tables_follow_the_phase();
        if !follow && !self.raises(modulated) {
            return false;
        }
        let ops = &self.patch.ops;
        let moves = |from: usize, to: usize| {
            let edge = if follow { self.edge(from, to) } else { 0.0 };
            // Upward FM came after those rules.
            edge.max(self.raising(from, to)) > 0.0 && (modulated || ops[from].level > 0.0)
        };
        let pairs = || (0..NUM_OPS).flat_map(|to| (to + 1..NUM_OPS).map(move |from| (from, to)));
        let has_tables = |x: usize| !matches!(ops[x].wave.shape, Shape::Sine | Shape::Noise);
        let is_noise = |x: usize| ops[x].wave.shape == Shape::Noise;
        pairs().any(|(from, to)| has_tables(to) && moves(from, to))
            && !pairs().any(|(from, to)| is_noise(from) && moves(from, to))
    }

    /// The place of the table of each operator that plays from tables and whose phase others move,
    /// so that none of its partials goes faster than its limit, in cycles per sample. The operators
    /// go from one of `ends` to the other, with their pitches times up to `detune` and their
    /// envelopes up to `heights`. After it the room that those have whose frequency `is_raised`: only
    /// theirs is worked out.
    fn moved_places(
        &self,
        ends: [&Settings; 2],
        detune: f64,
        heights: [f32; NUM_OPS],
        limits: [f64; NUM_OPS],
        is_raised: &[bool; NUM_OPS],
    ) -> ([Option<usize>; NUM_OPS], [Room; NUM_OPS]) {
        let higher = |of: fn(&Settings, usize) -> f32, x| of(ends[0], x).max(of(ends[1], x));
        let index = f64::from(higher(|end, _| end.index, 0));
        let follow = self.patch.rules.tables_follow_the_phase();
        let mut pulls = [Pull::default(); NUM_OPS];
        let mut places = [None; NUM_OPS];
        let mut rooms = limits.map(Room::of);
        // D first, as they sound: what moves a phase comes before the phase.
        for x in (0..NUM_OPS).rev() {
            let increment = ends[0].increment[x].max(ends[1].increment[x]) * detune;
            let mut rate = PhaseRate::of_pitch(increment);
            for (from, pull) in pulls.iter().enumerate().skip(x + 1) {
                if follow {
                    rate.add(pull, index * f64::from(self.edge(from, x)));
                }
            }
            if is_raised[x] {
                rooms[x] = Room {
                    limit: rate.room(limits[x]),
                    extra: rate.extra(),
                };
                for (from, pull) in pulls.iter().enumerate().skip(x + 1) {
                    rate.add_raising(pull, raise_at(index) * f64::from(self.raising(from, x)));
                }
            }
            let slope = match (self.bank(x), self.patch.ops[x].wave.shape) {
                (Some(bank), _) => {
                    let most = rate.most_partials(limits[x]);
                    places[x] = most.map(|_| self.table_place(x, &bank, increment, most));
                    let of_pitch = || self.table_place(x, &bank, increment, None);
                    f64::from(bank.slope(places[x].unwrap_or_else(of_pitch)))
                }
                (None, Shape::Noise) => 0.0,
                (None, _) => TAU,
            };
            let set = self.routing.feedback[x].max(self.target.feedback[x]);
            let moved = ends.map(|end| Target::Feedback.moved(set, end.feedback));
            let feedback = f64::from(moved[0].max(moved[1]) * PI);
            let height = f64::from(heights[x] * higher(|end, x| end.level[x], x));
            pulls[x] = Pull::new(height, rate.highest(), slope, feedback);
        }
        (places, rooms)
    }

    /// What the voice tells its filter, while its sources ask for `offsets` and its operators play as in
    /// `now`.
    fn moves<'a>(
        &'a self,
        offsets: &'a Offsets,
        now: &'a Settings,
    ) -> Moves<'a, impl Fn() -> Weights> {
        let weights = || {
            let levels = std::array::from_fn(|x| now.level[x] * self.target.on[x]);
            note_volume::weights(&levels, &self.target.carrier)
        };
        Moves {
            offsets,
            sample_rate: self.sample_rate,
            weights,
        }
    }

    /// Whether a source, or the next note of the one voice of a solo mode, may move the operators in
    /// the course of a voice.
    fn may_move_operators(&self) -> bool {
        let solo = self.patch.playing.mode != VoiceMode::Poly;
        if solo && self.patch.ops.iter().any(OpPatch::level_follows_notes) {
            return true;
        }
        let moves = |route: &Route| {
            route.amount != 0.0
                && !matches!(
                    route.target,
                    Target::None
                        | Target::Volume
                        | Target::FilterFrequency
                        | Target::Resonance
                        | Target::Saturation
                )
        };
        self.patch.matrix.0.as_flattened().iter().any(moves)
    }
}

/// Where an operator's table is in its bank through a span.
#[derive(Clone, Copy, Debug)]
enum TableWay {
    At(usize),
    /// Between the places, where two tables blend, and the step per sample.
    From(f32, f32),
}

/// How long the second partial of a wave takes to come back when modulation gets less, so that it
/// does not click. Those after it are a smaller part of the wave and take less: half as long from
/// the ninth on. When the phase gets faster they go within a span, or they would fold.
const NEXT_TABLE_S: f32 = 0.01;
const HALF_AS_LONG_FROM: f32 = 8.0;
/// How far a new note looks ahead for how fast its phases will go.
const SOON_S: f32 = 0.02;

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
    Moving(Moving<'a>),
    /// Of an operator whose frequency others raise.
    BySpeed(BySpeed<'a>),
}

/// A table on the way to another one, or fading in, or both.
#[derive(Clone, Copy)]
struct Moving<'a> {
    bank: Bank<'a>,
    way: TableWay,
    fade: Option<Fading<'a>>,
}

/// A drawn wave's tables fade in from others. At the start of the span `share` of `from` is
/// heard, which falls by `step` with each sample.
#[derive(Clone, Copy)]
struct Fading<'a> {
    from: Bank<'a>,
    share: f32,
    step: f32,
}

/// The value of a wave `cycles` into it, between two tables for a `place` between theirs.
fn read_between(bank: &Bank, place: f32, cycles: f64) -> f32 {
    let fewer = place as usize;
    let more = place - fewer as f32;
    let value = wave::read(bank.table(fewer), cycles);
    if more > 0.0 {
        value + (wave::read(bank.table(fewer + 1), cycles) - value) * more
    } else {
        value
    }
}

impl Moving<'_> {
    /// The value of the wave for each copy, so many samples into the span, whether or not it
    /// sounded before.
    // Not inlined: it is large, and seldom what an operator plays. In the middle of the loop over
    // the operators it would slow the others down.
    #[inline(never)]
    fn read<const N: usize>(&self, sample: usize, cycles: [f64; N]) -> [f32; N] {
        let sample = sample as f32;
        let place = match self.way {
            TableWay::At(place) => place as f32,
            TableWay::From(place, step) => (place + step * sample).max(0.0),
        };
        cycles.map(|cycles| read_fading(&self.bank, &self.fade, sample, place, cycles))
    }
}

/// [`read_between`] so many samples into the span, with what a drawn wave still fades in from.
#[inline]
fn read_fading(bank: &Bank, fade: &Option<Fading>, sample: f32, place: f32, cycles: f64) -> f32 {
    let new = read_between(bank, place, cycles);
    let Some(fade) = fade else {
        return new;
    };
    let share = (fade.share - fade.step * sample).max(0.0);
    new + (read_between(&fade.from, place, cycles) - new) * share
}

/// What a table has room for beside the speed of its wave, in cycles per sample.
#[derive(Clone, Copy, Debug, Default)]
struct Room {
    /// How fast a partial may go.
    limit: f64,
    /// How much faster phase modulation makes the wave at most.
    extra: f64,
}

impl Room {
    /// Where no phase is moved.
    fn of(limit: f64) -> Self {
        Self { limit, extra: 0.0 }
    }

    /// These, each led the share `way` to `other`.
    fn towards(&self, other: &Self, [limit, extra]: [f64; 2]) -> Self {
        Self {
            limit: self.limit + (other.limit - self.limit) * limit,
            extra: self.extra + (other.extra - self.extra) * extra,
        }
    }
}

/// How the tables of an operator go by the speed of its wave through a span. Upward FM takes that from its
/// own pitch to many times that and back in each cycle: the table for the highest speed alone would lack
/// partials that are heard at all others.
// Not a part of `BySpeed`, or every `Sound` would be larger, also for the voices that do not need it.
#[derive(Clone, Copy, Debug, Default)]
struct BySample {
    /// The partials that the wave is set to.
    set: f64,
    /// At the start of the span and at its end, and the share of it that a sample is.
    rooms: [Room; 2],
    share: f64,
}

/// A wave whose tables go by how fast it is at each sample, as [`BySample`] says.
#[derive(Clone, Copy)]
struct BySpeed<'a> {
    bank: Bank<'a>,
    fade: Option<Fading<'a>>,
}

impl BySpeed<'_> {
    /// The value of the wave for each copy, so many samples into the span, while it goes on by `speeds`
    /// cycles per sample.
    #[inline(never)]
    fn read<const N: usize>(
        &self,
        sample: usize,
        cycles: [f64; N],
        speeds: &EachCopy<f64>,
        tables: &BySample,
    ) -> [f32; N] {
        let [from, to] = &tables.rooms;
        let room = from.towards(to, [tables.share * sample as f64; 2]);
        std::array::from_fn(|copy| {
            let speed = speeds[copy].abs() + room.extra;
            let most = (room.limit / speed.max(1e-9)).clamp(1.0, tables.set);
            let place = self.bank.place_between(most);
            read_fading(&self.bank, &self.fade, sample as f32, place, cycles[copy])
        })
    }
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
    /// The velocity and the key, in octaves from middle C, that the operators' levels follow. They
    /// glide when a voice goes on to another note, or its levels would jump and click.
    level_velocity: Glide,
    level_octaves: Glide,
    /// What is left in them of the note before.
    rest: LevelRest,
    /// The gain by velocity of what is left of a note while a newer one goes on in its voice, see
    /// [`Self::rest_beside`]. It may be below 0.
    rest_gain: Option<f32>,
    /// Those of the sound when the note began, which decide how it is played to its end.
    pub(crate) rules: Rules,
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
    soft_top: SoftTop,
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
    /// Where the table of each operator whose phase others move is in its bank, or on its way
    /// between two places. `None` for the others, which have the one for their pitch.
    tables: [Option<f32>; NUM_OPS],
    /// The room of the tables of each operator whose frequency others raise.
    rooms: [Option<Room>; NUM_OPS],
    by_sample: [BySample; NUM_OPS],
    /// Whether the note has begun, and its tables stand somewhere.
    has_tables: bool,
    twice: Twice,
    sync: HardSync,
    upward: Upward,
    /// Fading in, because it takes the place of what it was itself until now.
    rise: Option<Fade>,
}

/// What a voice needs beside the rest of it to play its operators at twice the sample rate. Those
/// notes do that in which operators move the phase of a wave with many partials: at twice the rate
/// the partials have room to go up and down without folding, and few have to be left out. So do those
/// in which an operator restarts another, see [`crate::sync`], or raises its frequency: that goes far up,
/// and the way of the phase is four times as exact.
#[derive(Clone, Copy, Debug, Default)]
struct Twice {
    /// Whether it does so, from the start of its note to the end.
    is_on: bool,
    /// The last two outputs of each operator between two samples, as [`Voice::fb`] has those on
    /// the samples.
    fb: [[EachCopy<f32>; 2]; NUM_OPS],
    /// The way back of each copy, and the rest of its last sample.
    back: EachCopy<(Rows<2>, Rest)>,
}

impl Twice {
    /// How many samples late the sound comes back.
    const DELAY: usize = Rest::whole(DELAY_DOWN);
    const REST: f32 = Rest::share(DELAY_DOWN);
    /// The same with the end of the band taken away.
    const REST_WITH_EDGE: f32 = Rest::share(DELAY_DOWN + band_edge::DELAY);

    /// The highest rate, in cycles per sample, that a partial may have and not be heard as another
    /// tone. At twice the rate those up to 1.5 fold to above the band, and go on the way back.
    fn highest_rate(&self) -> f64 {
        if self.is_on { 1.5 } else { 0.5 }
    }
}

/// The same for an operator that another one restarts: the jumps of a partial reach further than it does
/// itself, and must not fold into the band.
const SYNC_RATE: f64 = 0.75;

/// And for one whose table goes by its speed at twice the rate: the partials that are on their way in or
/// out are a little higher than there is room for, and what comes and goes so fast reaches further.
const BY_SPEED_RATE: f64 = 1.0;

// Notes with the end of the band taken away run ahead by as many samples as the others.
const _: () = assert!(Rest::whole(DELAY_DOWN + band_edge::DELAY) == Twice::DELAY);

/// How long a voice that a newer note takes the place of fades out for. Short, so that the
/// note it gives way to is not late, and long enough not to click.
const FADE_S: f32 = 0.005;

/// The least that is left of a note takes to go when the next one starts its envelopes again in the same
/// voice. As much as a volume behind the filter takes to rise: longer, and a hit would lose its front.
const SHORTEST_REST_S: f32 = 0.001;

#[derive(Clone, Copy, Debug)]
struct Fade {
    gain: f32,
    step: f32,
}

/// How far the operators still are from the levels of a note that started its envelopes again. As high as
/// each of them was then, it goes on from there, and only what its envelope adds is at the new level at
/// once: neither does it click, nor does the new note start too loud or too soft.
#[derive(Clone, Copy, Debug, Default)]
struct LevelRest {
    /// The levels before less the new ones.
    levels: [f32; NUM_OPS],
    /// Where the envelopes were.
    envelopes: [f32; NUM_OPS],
    /// How much of it is left, 1 to 0.
    left: Glide,
}

impl LevelRest {
    /// What it adds to the level of operator `x` while the envelope is at `envelope`.
    fn of(&self, x: usize, envelope: f32, into_block: u32) -> f32 {
        if self.levels[x] == 0.0 || self.envelopes[x] <= 0.0 {
            return 0.0;
        }
        let share = (self.envelopes[x] / envelope).min(1.0);
        self.levels[x] * share * self.left.after(into_block)
    }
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
        for held in self.twice.fb.as_flattened_mut() {
            held[1] = held[0];
        }
        self.twice.back[1] = self.twice.back[0];
        self.sync.split();
        self.upward.split();
        self.soft_top.split();
        self.filter.split();
        for [_, second] in self.gains.iter_mut().flatten() {
            *second = 0.0;
        }
        self.others = 1;
    }

    pub(crate) fn fade_out(&mut self, sample_rate: f32) {
        self.fade_out_in(FADE_S, sample_rate);
    }

    fn fade_out_in(&mut self, seconds: f32, sample_rate: f32) {
        self.gate = false;
        if self.fade.is_none() {
            let step = 1.0 / (seconds * sample_rate).max(1.0);
            self.fade = Some(Fade { gain: 1.0, step });
        }
    }

    /// Makes room for a newer note.
    pub(crate) fn give_way(&mut self, sample_rate: f32) {
        if self.offsets.is_none() && self.rules.unheard_notes_are_dropped() {
            *self = Self::default();
        } else {
            self.fade_out(sample_rate);
        }
    }

    pub(crate) fn is_fading(&self) -> bool {
        self.fade.is_some()
    }

    /// Whether the voice has these leaders, or will have them when it begins.
    pub(crate) fn has_leaders(&self, leaders: &[Option<usize>; NUM_OPS]) -> bool {
        self.offsets.is_none() || *leaders == self.sync.leaders
    }

    /// Lets a note that has begun go on with other leaders, see [`Patch::leaders`], and gives back what
    /// it was if that has to fade out over it: a new leader has the operator somewhere else in its
    /// wave. `has_room` says whether there is a place for that. If not, or while it still fades in from
    /// the change before, it stays as it is.
    pub(crate) fn follow_leaders(
        &mut self,
        leaders: &[Option<usize>; NUM_OPS],
        sample_rate: f32,
        has_room: bool,
    ) -> Option<Self> {
        if !self.sync.lacks(leaders) {
            self.sync.follow(leaders, |_| false);
            return None;
        }
        if !has_room || self.rise.is_some() {
            return None;
        }
        let mut before = *self;
        before.fade_out(sample_rate);
        self.sync.follow(leaders, |_| false);
        let step = 1.0 / (FADE_S * sample_rate).max(1.0);
        self.rise = Some(Fade { gain: 0.0, step });
        Some(before)
    }

    /// How loud a voice that fades out still is, 1 for one that does not.
    pub(crate) fn fade_left(&self) -> f32 {
        self.fade.map_or(1.0, |fade| fade.gain)
    }

    /// Whether every operator in `audible` (a bitmask) has an idle envelope, so that the note is over.
    pub(crate) fn is_over(&self, audible: u8) -> bool {
        (0..NUM_OPS).all(|x| audible & (1 << x) == 0 || self.env[x].is_idle())
    }

    /// Whether the note is over, and what its filter still made of it has faded.
    pub(crate) fn is_idle(&self, audible: u8) -> bool {
        self.is_over(audible) && !self.filter.sounds() && !self.filter_rings()
    }

    /// Whether the note is over and only its filter rings out.
    pub(crate) fn is_ringing(&self, audible: u8) -> bool {
        self.is_over(audible) && self.filter_rings()
    }

    fn filter_rings(&self) -> bool {
        self.rules.filters_ring_out() && self.filter.rings()
    }

    /// Whether it counts under the number of voices. One that fades out has been given up already.
    pub(crate) fn takes_a_place(&self, audible: u8) -> bool {
        !self.is_fading() && (!self.is_over(audible) || self.filter_rings())
    }

    pub(crate) fn is_gated(&self, audible: u8) -> bool {
        self.gate && !self.is_over(audible)
    }

    /// Lets the operators' levels follow the voice's key and velocity, which are set before. A new note
    /// starts with them.
    pub(crate) fn follow_note(&mut self, sample_rate: f32) {
        let octaves = octaves_from_middle_c(self.key);
        if self.offsets.is_none() {
            self.level_velocity = Glide::at(self.velocity);
            self.level_octaves = Glide::at(octaves);
        } else {
            self.level_velocity.send(self.velocity, sample_rate);
            self.level_octaves.send(octaves, sample_rate);
        }
    }

    /// What has to fade out beside this voice, in which a note has just started its envelopes again, and
    /// which was `before`, if the volume by velocity is another one now.
    ///
    /// The volume acts behind the filter, which may still ring with the note before. Together the two are
    /// at first exactly what the voice was, so nothing clicks, and what the new note adds has its own
    /// volume from its first sample on.
    pub(crate) fn rest_beside(
        &self,
        before: &Self,
        patch: &Patch,
        sample_rate: f32,
        audible: u8,
    ) -> Option<Self> {
        if before.offsets.is_none() || !self.rules.notes_start_as_they_are_played() {
            return None;
        }
        let [was, is] = [before, self].map(|voice| voice.heights(patch, 0, 1).gain);
        let mut rest = if was > is {
            // What was louder sounds on as it is.
            *before
        } else if was < is {
            // What was softer gets louder in the new note, which holds so much of it back. So it has to go
            // along with the pitch and the filter of that, or it would add up with it instead.
            Self {
                env: before.env,
                rates: before.rates,
                ..*self
            }
        } else {
            return None;
        };
        rest.rest_gain = Some(was - is);
        rest.fade_out_in(self.rest_seconds(patch, audible), sample_rate);
        Some(rest)
    }

    /// How long what is left of the note before takes to go: as long as this one takes to come, by the
    /// fastest attack of the operators in `audible` (a bitmask). A swell has no front that could cover
    /// a fast change, and a hit has one to lose.
    fn rest_seconds(&self, patch: &Patch, audible: u8) -> f32 {
        let attack = |op: &OpPatch| {
            let factor = op.env_shape.time_factor(self.velocity, self.key);
            op.env.attack_s * patch.envelope_time * factor
        };
        let heard = |(x, op): &(usize, &OpPatch)| audible & (1 << x) != 0 && op.level > 0.0;
        let attacks = patch.ops.iter().enumerate().filter(heard);
        attacks
            .map(|(_, op)| attack(op))
            .fold(FADE_S, f32::min)
            .max(SHORTEST_REST_S)
    }

    /// Starts a note of this velocity, whose key is set before, in a new voice or in one that still
    /// sounds.
    pub(crate) fn strike(
        &mut self,
        velocity: f32,
        patch: &Patch,
        (sample_rate, serial): (f32, u64),
        audible: u8,
    ) {
        if self.offsets.is_none() || !self.rules.notes_start_as_they_are_played() {
            self.velocity = velocity;
            self.gate_on(patch, sample_rate, serial);
            self.follow_note(sample_rate);
            return;
        }
        let before = self.heights(patch, 0, 1).level;
        let envelopes = self.env.map(|env| env.level());
        self.velocity = velocity;
        self.gate_on(patch, sample_rate, serial);
        self.level_velocity = Glide::at(velocity);
        self.level_octaves = Glide::at(octaves_from_middle_c(self.key));
        self.rest = LevelRest::default();
        let now = self.heights(patch, 0, 1).level;
        let levels: [f32; NUM_OPS] = std::array::from_fn(|x| before[x] - now[x]);
        if levels != [0.0; NUM_OPS] {
            let mut left = Glide::default();
            let seconds = self.rest_seconds(patch, audible);
            left.run(1.0, 0.0, (seconds * sample_rate) as u32);
            self.rest = LevelRest {
                levels,
                envelopes,
                left,
            };
        }
    }

    /// What the note makes of the levels and the volume, so many samples into the block, at the sample
    /// that is `ahead` by so many from the last one that the envelopes went through.
    fn heights(&self, patch: &Patch, into_block: u32, ahead: usize) -> Heights {
        let velocity = self.level_velocity.after(into_block);
        let octaves = self.level_octaves.after(into_block);
        // A filter that sounds on by itself would click if the volume jumped to that of another note.
        let of_volume = if self.filter.is_bending() {
            velocity
        } else {
            self.velocity
        };
        let mut level = patch.ops.map(|op| op.level_of_note(velocity, octaves));
        if self.rest.left.is_moving() {
            for (x, level) in level.iter_mut().enumerate() {
                let mut env = self.env[x];
                env.advance(&self.rates[x], ahead);
                *level += self.rest.of(x, env.level(), into_block);
            }
        }
        let gain = self.rest_gain;
        Heights {
            level,
            gain: gain.unwrap_or_else(|| patch.global.velocity_gain(of_volume)),
        }
    }

    /// Whether the note's own levels, or its volume, are on their way to those of another note.
    fn levels_are_moving(&self, patch: &Patch) -> bool {
        let glides = [self.level_velocity, self.level_octaves, self.rest.left];
        glides.iter().any(Glide::is_moving)
            && (patch.ops.iter().any(OpPatch::level_follows_notes) || self.filter.is_bending())
    }

    /// Starts the envelopes for the voice's key and velocity, which are set before.
    fn gate_on(&mut self, patch: &Patch, sample_rate: f32, serial: u64) {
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
        self.lfo.restart(self.key, self.random);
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
        self.rates = patch.ops.map(|op| {
            let times = times(&op.env_shape);
            EnvRates::shaped(&op.env, &op.env_shape, sample_rate, times).by(patch.rules)
        });
        let filter = &patch.filter;
        let filter_times = times(&filter.env_shape);
        self.filter
            .shape(filter, patch.rules, sample_rate, filter_times);
        self.pitch_rates = patch
            .pitch_envelope
            .rates(sample_rate, patch.envelope_time, self.velocity, self.key)
            .by(patch.rules);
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

    /// What each operator plays in the next `samples`, which start `start` samples into the
    /// block, while its first partial goes from one of `ends` to the other, in cycles per sample,
    /// times up to `detune`. `limited` says that operators may move the phase of others that play
    /// from tables, whose partials then have to keep their room.
    fn sounds<'a>(
        &mut self,
        b: &'a Block,
        (start, samples): (u32, usize),
        ends: [&Settings; 2],
        detune: f64,
        limited: bool,
    ) -> [Sound<'a>; NUM_OPS] {
        // A new note starts with the table that it needs soon: partials that sound for a moment and go
        // would click.
        let is_new = !std::mem::replace(&mut self.has_tables, true);
        let soon = if is_new {
            (SOON_S * b.sample_rate) as usize
        } else {
            0
        };
        let is_raised = |x: usize| self.upward.is_on && b.is_raised(x);
        let is_raised: [bool; NUM_OPS] = std::array::from_fn(is_raised);
        let limits = std::array::from_fn(|x| match (self.sync.has_runs[x], is_raised[x]) {
            (true, _) => SYNC_RATE,
            (false, true) => self.twice.highest_rate().min(BY_SPEED_RATE),
            (false, false) => self.twice.highest_rate(),
        });
        let (places, rooms) = if limited {
            let heights = std::array::from_fn(|x| {
                self.env[x].highest_within(&self.rates[x], samples.max(soon))
            });
            b.moved_places(ends, detune, heights, limits, &is_raised)
        } else {
            ([None; NUM_OPS], limits.map(Room::of))
        };
        std::array::from_fn(|x| {
            let way = match b.bank(x) {
                Some(bank) => {
                    if is_raised[x] {
                        self.by_sample[x] = BySample {
                            set: f64::from(b.partials_set(x)).max(1.0),
                            rooms: self.rooms_on_the_way(x, rooms[x], samples, b.sample_rate),
                            share: 1.0 / samples as f64,
                        };
                        let fade = b.fading_in(x, start);
                        return Sound::BySpeed(BySpeed { bank, fade });
                    }
                    let increment = ends[0].increment[x].max(ends[1].increment[x]) * detune;
                    let of_pitch = b.table_place(x, &bank, increment, None);
                    self.rooms[x] = None;
                    self.table_way(x, of_pitch, (places[x], is_new), samples, b.sample_rate)
                }
                None => TableWay::At(0),
            };
            b.sound(x, start, way)
        })
    }

    /// The room of operator `x`'s tables at the start of the next `samples` and at their end, on the
    /// way to `goal`. What gets less does so within them, or partials would fold. More room comes as
    /// softly as in [`Self::table_way`].
    fn rooms_on_the_way(
        &mut self,
        x: usize,
        goal: Room,
        samples: usize,
        sample_rate: f32,
    ) -> [Room; 2] {
        let from = self.rooms[x].unwrap_or(goal);
        let soft = (samples as f64 / f64::from(NEXT_TABLE_S * sample_rate)).min(1.0);
        let ways = [goal.limit > from.limit, goal.extra < from.extra];
        let to = from.towards(&goal, ways.map(|is_more| if is_more { soft } else { 1.0 }));
        self.rooms[x] = Some(to);
        // Those of the samples that it plays: at twice the rate a wave goes half as far in each.
        let share = if self.twice.is_on { 0.5 } else { 1.0 };
        [from, to].map(|room| Room {
            limit: room.limit * share,
            extra: room.extra * share,
        })
    }

    /// Whether a new note would have to leave partials out at the sample rate that its pitch has
    /// room for, at the start or later. A note of which nothing would be left out sounds the same
    /// at twice the rate, and is twice as expensive.
    fn needs_twice(&self, b: &Block, start: &Settings, detune: f64) -> bool {
        let heights = std::array::from_fn(|x| self.rates[x].highest());
        let (limits, is_raised) = ([0.5; NUM_OPS], &[false; NUM_OPS]);
        let (places, _) = b.moved_places([start; 2], detune, heights, limits, is_raised);
        (0..NUM_OPS).any(|x| match (b.bank(x), places[x]) {
            (Some(bank), Some(place)) => {
                place < b.table_place(x, &bank, start.increment[x] * detune, None)
            }
            _ => false,
        })
    }

    /// The way of operator `x`'s table in the next `samples`: to the one at `place` while its
    /// phase is moved, or else to the one for its pitch.
    fn table_way(
        &mut self,
        x: usize,
        of_pitch: usize,
        (place, is_new): (Option<usize>, bool),
        samples: usize,
        sample_rate: f32,
    ) -> TableWay {
        let goal = place.unwrap_or(of_pitch) as f32;
        let from = match self.tables[x] {
            Some(from) => from,
            None if place.is_none() => return TableWay::At(of_pitch),
            // A new note starts there.
            None if is_new => goal,
            None => of_pitch as f32,
        };
        let speed = (1.0 + from / HALF_AS_LONG_FROM) / (NEXT_TABLE_S * sample_rate);
        let to = goal.min(from + samples as f32 * speed);
        self.tables[x] = (place.is_some() || to != goal).then_some(to);
        if from == to && to.fract() == 0.0 {
            TableWay::At(to as usize)
        } else {
            TableWay::From(from, (to - from) / samples as f32)
        }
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
        let leveling = self.levels_are_moving(b.patch);
        let mut note = self.heights(b.patch, 0, 1);
        let mut now = Settings::of(&note, b, &offsets, hz, 0);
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
            || leveling
            || b.source.is_some()
            || b.controllers.are_moving()
            || b.by_share.is_moving()
            || self.pressure.is_moving()
            || offsets != Offsets::default()
            || self.lfo.is_moving(&b.patch.lfo)
            || (b.patch.pitch_envelope.moves() && !self.pitch_env.is_settled(&self.pitch_rates))
            || !self.bend_rests(b, &offsets)
            || turned;
        let samples = out.len() as u32;
        let filtered = self.filter.begin(b.filter, b.moves(&offsets, &now), b.tap);
        if !filtered {
            self.filter.rest(out.len());
        }
        let limited = b.turns_tables(modulated);
        let turning = limited || self.tables.iter().any(Option::is_some);
        let is_new = self.offsets.is_none();
        self.soft_top.begin(global.soft_top, is_new);
        if is_new {
            // A copy of unison is as if the note had started a little earlier.
            let starts = |x: usize| b.patch.ops[x].retrigger && !self.in_unison;
            self.sync.follow(&b.leaders, starts);
        }
        let bent = self.bent.unwrap_or_default();
        let first = || now.bent(pitch_ratio(bent), b.patch.pitch_envelope.target);
        if self.sync.is_on {
            let increment = first().increment;
            self.sync.begin(&b.patch.ops, &self.phase, &increment);
        }
        self.upward.is_on |= b.raises(true);
        let turns_twice = self.sync.is_on && !self.twice.is_on;
        if is_new || turns_twice {
            let first = first();
            let detune = &placing.now.detune;
            let may_move = modulated || b.may_move_operators();
            self.twice.is_on = self.sync.is_on
                || b.raises(may_move)
                || limited && (may_move || self.needs_twice(b, &first, placing.highest(copies, 0)));
            // A note that has begun is ahead already for the filter and the soft top.
            let filter = if is_new { self.filter.delay() } else { 0 };
            let top = if is_new && self.soft_top.is_in_use() {
                b.soft_top[usize::from(self.twice.is_on)].delay
            } else {
                0
            };
            // Between the samples its feedback goes on from what it was on them.
            self.twice.fb = self.fb;
            let twice = if self.twice.is_on { Twice::DELAY } else { 0 };
            // It may turn to twice the rate later than it begins.
            self.filter.late += top + twice;
            let ahead = filter + top + twice;
            if ahead > 0 {
                // All that moves it runs ahead with it.
                offsets = self.next_offsets(b, clock, ahead);
                let next = Settings::of(&note, b, &offsets, hz, 0);
                let bend = self.next_bend(b, &offsets, ahead);
                let how = Ahead {
                    samples: ahead,
                    detune,
                    limited,
                    filter: is_new,
                };
                let step = next.step_from(&now, ahead);
                match copies {
                    1 => self.run_ahead::<1>(b, now, &step, &bend, how),
                    2 => self.run_ahead::<2>(b, now, &step, &bend, how),
                    3 | 4 => self.run_ahead::<4>(b, now, &step, &bend, how),
                    _ => self.run_ahead::<MAX_UNISON>(b, now, &step, &bend, how),
                }
                now = next;
            }
        }
        if self.twice.is_on {
            for (rows, rest) in &mut self.twice.back[..copies] {
                rows.settle();
                rest.settle();
            }
        }
        let span = if modulated || filtered || turning {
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
                .sweep(b.filter, b.moves(&next_offsets, &now), samples);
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
            let steady = next_offsets == offsets
                && next_hz == hz
                && !turned
                && !leveling
                && !b.by_share.is_moving();
            // A ratio jumps to the next one at once: on a way there it would be out of tune.
            if !steady && offsets.take_ratios(&next_offsets) {
                now = Settings::of(&note, b, &offsets, hz, into_block);
            }
            if leveling {
                note = self.heights(b.patch, (clock - b.clock) as u32, samples + 1);
            }
            let next = if steady {
                now
            } else {
                Settings::of(&note, b, &next_offsets, next_hz, (clock - b.clock) as u32)
            };
            let target = b.patch.pitch_envelope.target;
            let detune = placing.highest(copies, samples);
            let place = (into_block, samples);
            let playing = match bend {
                Bend::Still(ratio) => {
                    let (now, next) = (now.bent(ratio, target), next.bent(ratio, target));
                    let span = Span {
                        left,
                        right,
                        sweep,
                        sounds: self.sounds(b, place, [&now, &next], detune, limited),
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
                        sounds: self.sounds(b, place, [&from, &to], detune, limited),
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
        self.level_velocity.advance(samples);
        self.level_octaves.advance(samples);
        self.rest.left.advance(samples);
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

    /// What the operators of the first `N` copies put out at the tap in the next sample.
    #[inline]
    fn signal<const N: usize>(
        &mut self,
        b: &Block,
        env: &[f32; NUM_OPS],
        g: &Routing,
        now: &Settings,
        detune: &EachCopy<f64>,
        sounds: (&[Sound; NUM_OPS], usize),
    ) -> [f32; N] {
        if self.upward.is_on {
            return self.signal_with_upward_fm(b, env, g, now, detune, sounds);
        }
        self.signal_at_its_rate::<N, false>(b, env, g, now, detune, sounds)
    }

    /// [`Self::signal`] of a voice in which operators raise the frequency of others.
    // Not inlined, or the voices that do not need it would be slower.
    #[inline(never)]
    fn signal_with_upward_fm<const N: usize>(
        &mut self,
        b: &Block,
        env: &[f32; NUM_OPS],
        g: &Routing,
        now: &Settings,
        detune: &EachCopy<f64>,
        sounds: (&[Sound; NUM_OPS], usize),
    ) -> [f32; N] {
        self.signal_at_its_rate::<N, true>(b, env, g, now, detune, sounds)
    }

    /// [`Self::signal`], with upward FM only if `UP`.
    #[inline(always)]
    fn signal_at_its_rate<const N: usize, const UP: bool>(
        &mut self,
        b: &Block,
        env: &[f32; NUM_OPS],
        g: &Routing,
        now: &Settings,
        detune: &EachCopy<f64>,
        (sounds, sample): (&[Sound; NUM_OPS], usize),
    ) -> [f32; N] {
        if self.sync.is_on {
            return self.signal_of_two::<N, true, UP>(b, env, g, now, detune, (sounds, sample));
        }
        if self.twice.is_on {
            return self.signal_of_two::<N, false, UP>(b, env, g, now, detune, (sounds, sample));
        }
        let mut play = Play {
            sounds,
            noise: &mut self.noise,
            noise_height: 1.0,
            sample,
            detune,
            upward: &mut self.upward,
            by_sample: &self.by_sample,
        };
        let (phase, fb) = (&mut self.phase, &mut self.fb);
        let out = operate::<N, false, UP>(phase, fb, env, g, now, &mut play, &mut self.sync);
        b.heard(g, sounds, out, &mut self.soft_top, &b.soft_top[0])
    }

    /// [`Self::signal`] at twice the sample rate, and back, where operators restart others if `SYNC` and
    /// raise their frequency if `UP`.
    // Not inlined, or the voices that do not need it would be slower.
    #[inline(never)]
    fn signal_of_two<const N: usize, const SYNC: bool, const UP: bool>(
        &mut self,
        b: &Block,
        env: &[f32; NUM_OPS],
        g: &Routing,
        now: &Settings,
        detune: &EachCopy<f64>,
        (sounds, sample): (&[Sound; NUM_OPS], usize),
    ) -> [f32; N] {
        let mut now = *now;
        for increment in &mut now.increment {
            *increment *= 0.5;
        }
        let mut play = Play {
            sounds,
            noise: &mut self.noise,
            // Half of its power is above the band and goes.
            noise_height: SQRT_2,
            sample,
            detune,
            upward: &mut self.upward,
            by_sample: &self.by_sample,
        };
        let (phase, sync) = (&mut self.phase, &mut self.sync);
        let soft_top = &mut self.soft_top;
        // Each of the two has the feedback of its own last samples, which are as far apart as those
        // of a voice at the sample rate. So feedback bends a wave as it does there.
        let [early, late] = [&mut self.fb, &mut self.twice.fb].map(|fb| {
            let out = operate::<N, SYNC, UP>(phase, fb, env, g, &now, &mut play, sync);
            b.heard(g, sounds, out, soft_top, &b.soft_top[1])
        });
        let back = &mut self.twice.back;
        let mut signal: [f32; N] = std::array::from_fn(|copy| {
            let [late, early] = back[copy].0.next([late[copy], early[copy]]);
            0.5 * (late + early)
        });
        let share = if SYNC {
            signal = self.sync.edge.next(signal);
            Twice::REST_WITH_EDGE
        } else {
            Twice::REST
        };
        std::array::from_fn(|copy| back[copy].1.next(signal[copy], share))
    }

    /// Lets a note run ahead by as many samples as what it goes through makes it late, so that it is
    /// heard when it was played: a new one, or one that goes through more from now on. Its settings go
    /// from `now` by `step` in each, and its pitch as `bend` says.
    fn run_ahead<const N: usize>(
        &mut self,
        b: &Block,
        mut now: Settings,
        step: &Settings,
        bend: &Bend,
        how: Ahead,
    ) {
        let Ahead {
            samples,
            detune,
            limited,
            filter,
        } = how;
        let target = b.patch.pitch_envelope.target;
        let ratio = |n: usize| match bend {
            Bend::Still(ratio) => *ratio,
            Bend::Moving(ratios) => ratios[n],
        };
        let first = now.bent(ratio(0), target);
        let highest = detune[..N].iter().copied().fold(0.0, f64::max);
        let sounds = self.sounds(b, (0, SPAN), [&first; 2], highest, limited);
        for n in 0..samples {
            let env = std::array::from_fn(|x| self.env[x].next(&self.rates[x]));
            let playing = now.bent(ratio(n), target);
            let sound = (&sounds, n);
            let signal = self.signal::<N>(b, &env, &b.routing, &playing, detune, sound);
            if filter {
                let carriers = (&env, &b.routing.carrier);
                self.filter.run_ahead(signal, carriers, b.sample_rate);
            }
            now.advance(step);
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
            let detune = &placing.now.detune;
            let mut mix = self.signal::<N>(b, &env, g, &playing, detune, (&sounds, i));
            let [to_left, to_right] = match b.tap {
                Tap::Mix => {
                    if let Some(sweep) = &mut sweep {
                        mix = self.filter.next(mix, (&env, &g.carrier), sweep);
                    }
                    let mut fading = 1.0;
                    if let Some(fade) = &mut self.fade {
                        fade.gain -= fade.step;
                        if fade.gain <= 0.0 {
                            return false;
                        }
                        fading = fade.gain;
                    }
                    if let Some(rise) = &mut self.rise {
                        rise.gain += rise.step;
                        if rise.gain < 1.0 {
                            fading *= rise.gain;
                        } else {
                            self.rise = None;
                        }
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
                Tap::Op(_) | Tap::Mod(_) => [mix[0]; 2],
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

/// How far a note runs ahead, and with what.
struct Ahead<'a> {
    samples: usize,
    detune: &'a EachCopy<f64>,
    /// See [`Voice::sounds`].
    limited: bool,
    /// Whether the filter does so too.
    filter: bool,
}

/// What the operators play at one sample of a span.
struct Play<'a, 'b> {
    sounds: &'a [Sound<'b>; NUM_OPS],
    noise: &'a mut [u32; NUM_OPS],
    noise_height: f32,
    /// Samples since the span began.
    sample: usize,
    /// What the phase steps of each copy are multiplied by.
    detune: &'a EachCopy<f64>,
    upward: &'a mut Upward,
    by_sample: &'a [BySample; NUM_OPS],
}

impl Play<'_, '_> {
    /// The value of operator `x`'s wave for each copy, so many cycles into it.
    #[inline]
    fn wave<const N: usize>(&mut self, x: usize, cycles: [f64; N]) -> [f32; N] {
        match &self.sounds[x] {
            Sound::Sine => cycles.map(|cycles| (TAU * cycles).sin() as f32),
            Sound::Noise => cycles.map(|_| noise(&mut self.noise[x]) * self.noise_height),
            Sound::Table(table) => cycles.map(|cycles| wave::read(table, cycles)),
            Sound::Moving(moving) => moving.read(self.sample, cycles),
            Sound::BySpeed(by_speed) => {
                by_speed.read(self.sample, cycles, &self.upward.speeds, &self.by_sample[x])
            }
        }
    }
}

/// What each operator puts out, and the modulation that arrives at each.
type OpsOut<const N: usize> = ([[f32; N]; NUM_OPS], [[f32; N]; NUM_OPS]);

/// What is at a tap of the operators, of their output and the modulation that arrives at each.
#[inline]
fn tapped<const N: usize>(tap: Tap, g: &Routing, (op_out, modulation): OpsOut<N>) -> [f32; N] {
    match tap {
        Tap::Mix => carriers(&g.carrier, &op_out),
        Tap::Op(x) => op_out.get(x).copied().unwrap_or([0.0; N]),
        Tap::Mod(x) => modulation.get(x).copied().unwrap_or([0.0; N]),
    }
}

/// What the carriers of each copy add up to, with no compensation for their number.
#[inline]
fn carriers<const N: usize>(carrier: &[f32; NUM_OPS], op_out: &[[f32; N]; NUM_OPS]) -> [f32; N] {
    let mut sum = [0.0; N];
    for (heard, out) in carrier.iter().zip(op_out) {
        for copy in 0..N {
            sum[copy] += heard * out[copy];
        }
    }
    sum
}

/// What the carriers of each copy add up to, with the top of the waves rounded off. Noise goes past
/// that.
// Not inlined, or the voices that do not need it would be slower.
#[inline(never)]
fn softened<const N: usize>(
    g: &Routing,
    sounds: &[Sound; NUM_OPS],
    op_out: &[[f32; N]; NUM_OPS],
    soft_top: &mut SoftTop,
    curve: &Curve,
) -> [f32; N] {
    let of = |noise: bool| {
        let heard = |x: usize| matches!(sounds[x], Sound::Noise) == noise;
        let carrier = std::array::from_fn(|x| if heard(x) { g.carrier[x] } else { 0.0 });
        carriers(&carrier, op_out)
    };
    let (waves, noise) = (soft_top.next(curve, of(false)), of(true));
    std::array::from_fn(|copy| waves[copy] + noise[copy])
}

/// What an operator plays at some phases that are moved by modulation and by feedback, in a note of
/// `N` copies.
#[inline]
fn wave_at<const N: usize, const M: usize>(
    play: &mut Play,
    x: usize,
    phase: [f64; M],
    moved: [f32; M],
    held: [f32; M],
) -> [f32; M] {
    match play.sounds[x] {
        // As it always was, so projects from before sound the same.
        Sound::Sine => std::array::from_fn(|copy| {
            sine_of_copy::<N>((TAU * phase[copy]) as f32 + moved[copy] + held[copy])
        }),
        // Phase modulation moves where a table is read, as it moves the sine.
        _ => play.wave(
            x,
            std::array::from_fn(|copy| phase[copy] + f64::from((moved[copy] + held[copy]) / TAU32)),
        ),
    }
}

/// By how many times itself a modulator at full level raises a frequency at the top of its wave, where it
/// would move a phase by `index`. FM depth is in both.
#[inline]
fn raise_at(index: f64) -> f64 {
    fm::DEPTH / f64::from(MAX_MOD_INDEX) * index
}

/// One sample of the operators of the first `N` copies of a note. Returns what each operator puts out
/// and the modulation that arrives at each. Operators restart others only if `SYNC`, and raise the
/// frequency of others only if `UP`.
#[inline]
fn operate<const N: usize, const SYNC: bool, const UP: bool>(
    phase: &mut [EachCopy<f64>; NUM_OPS],
    fb: &mut [[EachCopy<f32>; 2]; NUM_OPS],
    env: &[f32; NUM_OPS],
    g: &Routing,
    now: &Settings,
    play: &mut Play,
    sync: &mut HardSync,
) -> OpsOut<N> {
    let mut op_out = [[0.0f32; N]; NUM_OPS];
    let mut modulation = [[0.0f32; N]; NUM_OPS];
    let mut cycles = [Cycles::<N>::default(); NUM_OPS];
    let mut waves = Waves::<N>::default();
    let detune = play.detune;
    // D first: every modulator is ready before the operators it modulates.
    for x in (0..NUM_OPS).rev() {
        let phase = &mut phase[x];
        let mut raised = Raised::<N>::default();
        let mut own = [0.0f64; N];
        // Of a run that has just begun.
        let mut to_start = [None; N];
        if UP {
            own = std::array::from_fn(|copy| now.increment[x] * detune[copy]);
            let is_restarted = SYNC && sync.has_runs[x];
            if is_restarted {
                to_start = std::array::from_fn(|copy| sync.runs[x].samples_to_start(copy));
            }
            let most: [(f64, bool); NUM_OPS] = std::array::from_fn(|from| {
                let height = f64::from(env[from] * now.level[from] * g.on[from]);
                let most = height * f64::from(g.raising[from][x]) * raise_at(now.index.into());
                let is_together =
                    is_restarted && sync.has_runs[from] && sync.leaders[from] == sync.leaders[x];
                (most, is_together)
            });
            let samples = to_start.map(|samples| samples.unwrap_or(0.0));
            raised = play.upward.raised(x, &own, &samples, &waves, &most);
            if is_restarted {
                for copy in 0..N {
                    let of_runs = raised.runs.map(|raised| raised[copy]);
                    sync.runs[x].lead(copy, of_runs, raised.until_start[copy]);
                }
            } else {
                play.upward.go_on(x, &raised.runs[0]);
            }
            for (speed, (own, raised)) in play
                .upward
                .speeds
                .iter_mut()
                .zip(own.iter().zip(&raised.runs[0]))
            {
                *speed = own + raised;
            }
        }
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
            let held: [f32; N] = std::array::from_fn(|copy| feedback * (last[copy] + before[copy]));
            let raw: [f32; N] =
                if SYNC && sync.has_runs[x] && !matches!(play.sounds[x], Sound::Noise) {
                    let runs = &sync.runs[x];
                    let phase = std::array::from_fn(|copy| runs.phase[copy]);
                    let newest = wave_at::<N, N>(play, x, phase, moved, held);
                    let mut wave = |copy: usize, phase: f64, raised: f64| {
                        if UP {
                            play.upward.speeds[0] = own[copy] + raised;
                        }
                        let [value] =
                            wave_at::<N, 1>(play, x, [phase], [moved[copy]], [held[copy]]);
                        value
                    };
                    if UP {
                        waves.runs[x] = [newest; MOST_RUNS];
                        waves.until_start[x] = newest;
                        for copy in 0..N {
                            if let Some(samples) = to_start[copy].filter(|s| *s != 0.0) {
                                let raised = raised.until_start[copy];
                                let way = samples * (own[copy] + raised);
                                // The middles of so many parts of the way.
                                const PARTS: usize = 4;
                                let sum: f32 = (0..PARTS)
                                    .map(|part| (part as f64 + 0.5) / PARTS as f64)
                                    .map(|share| wave(copy, phase[copy] + share * way, raised))
                                    .sum();
                                waves.until_start[x][copy] = sum / PARTS as f32;
                            }
                        }
                    }
                    std::array::from_fn(|copy| {
                        let count = runs.count(copy);
                        runs.heard(copy, newest[copy], |place, phase| {
                            let value = wave(copy, phase, raised.runs[place][copy]);
                            if UP {
                                // Those after the last are as that one.
                                let last = place + 1 == count;
                                let end = if last { MOST_RUNS } else { place + 1 };
                                for run in &mut waves.runs[x][place..end] {
                                    run[copy] = value;
                                }
                            }
                            value
                        })
                    })
                } else {
                    let phase = std::array::from_fn(|copy| match UP {
                        true => play.upward.lead(x, copy, phase[copy]),
                        false => phase[copy],
                    });
                    wave_at::<N, N>(play, x, phase, moved, held)
                };
            if UP {
                waves.heard[x] = raw;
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
            if SYNC {
                cycles[x].phase[copy] = phase[copy];
                cycles[x].increment[copy] = now.increment[x] * detune[copy];
                cycles[x].are_new[copy] = next >= 1.0;
            }
        }
        if SYNC && sync.has_runs[x] {
            // The leader comes before those it leads, so it is where they go to now.
            let leader = sync.leaders[x].map(|leader| &cycles[leader]);
            sync.runs[x].advance(&cycles[x].increment, sync.starts[x], leader);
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

/// The levels of the operators in a note and how loud the note is, before any source moves them.
#[derive(Clone, Copy)]
struct Heights {
    level: [f32; NUM_OPS],
    gain: f32,
}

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

    /// `key_hz` is the frequency of the key the voice sounds at, `into_block` samples after the start
    /// of the block. A frequency may be above Nyquist until [`Self::bent`] has moved it.
    fn of(note: &Heights, b: &Block, offsets: &Offsets, key_hz: f32, into_block: u32) -> Self {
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
                let hz = ops[x].moved_hz(key_hz, OWN_RATIO[x], offsets, b.patch.rules);
                hz * f64::from(pitch) / f64::from(b.sample_rate)
            }),
            level: std::array::from_fn(|x| offsets.moved(LEVEL[x], note.level[x])),
            feedback: offsets.of(Target::Feedback),
            index: MAX_MOD_INDEX * offsets.moved(Target::FmDepth, 1.0),
            gain: b.volume(offsets, into_block) * note.gain,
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

#[cfg(test)]
impl Voice {
    /// As if a sample of its feedback were this.
    pub(crate) fn spoil_feedback(&mut self, sample: f32) {
        self.fb[0][0][0] = sample;
        self.twice.fb[0][0][0] = sample;
    }

    /// As if a sample like this had gone into the filter.
    pub(crate) fn spoil_filter(&mut self, sample: f32) {
        self.filter.spoil(sample);
    }
}
