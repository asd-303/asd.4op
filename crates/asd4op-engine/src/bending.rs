//! What bends the sound of a note in or after its filter: the [`Ladder`] and the [`Saturation`]. Both work
//! at twice the sample rate, with one way there and one way back, and the volume of the note acts after
//! them, see [`NoteVolume`].

use crate::Target;
use crate::detour::Detour;
use crate::filter::FilterPatch;
use crate::half_band::{DELAY_DOWN, DELAY_UP, Rest, Rows};
use crate::ladder::{self, Ladder, STAGES, Stages};
use crate::laws::{LEAN_HZ, feedback, kept_in_tune, push};
use crate::modulation::Offsets;
use crate::note_volume::{Limits, NoteVolume, Weights};
use crate::saturation::{Bent, Saturation, SaturationCurve};
use crate::unison::MAX_UNISON;

/// Averaging two samples at twice the rate turns the highs down, and so much of the sample before is
/// taken off again, as in the drive.
const HIGHS: f32 = 0.12;

/// How late the sound comes out, in samples: the way there and back, and the sample that the way back is
/// behind. With the saturation also half of the way between two samples at twice the rate, less what
/// [`HIGHS`] brings forward.
const LATE: f64 = DELAY_UP + DELAY_DOWN + 1.0;
const LATE_BENT: f64 = LATE + 0.25 - HIGHS as f64 / (1.0 + HIGHS as f64);
const REST: f32 = Rest::share(LATE);
const REST_BENT: f32 = Rest::share(LATE_BENT);
const DELAY: usize = Rest::whole(LATE_BENT);
const _: () = assert!(Rest::whole(LATE) == DELAY);

/// What is below this, which is -80 dB, may end at once, as an envelope does.
pub(crate) const SILENT: f32 = 1e-4;

/// How far a glide may still have to go when it ends.
const ARRIVED: f32 = 1e-4;

/// Where the switches and knobs are that are not those of the other filters, or are on their way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Position {
    /// How much of the sound goes through the ladder, and how much through the saturation.
    ladder: f32,
    saturates: f32,
    amount: f32,
    /// How much is heard of each stage.
    heard: [f32; STAGES],
}

impl Position {
    fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32 + Copy) -> Self {
        Self {
            ladder: f(self.ladder, other.ladder),
            saturates: f(self.saturates, other.saturates),
            amount: f(self.amount, other.amount),
            heard: std::array::from_fn(|stage| f(self.heard[stage], other.heard[stage])),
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

/// Everything about it that is the same for all voices.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shared {
    target: Position,
    curve: SaturationCurve,
}

impl Shared {
    /// `is_moved` says whether a source may move the saturation, which then is on even at 0.
    pub(crate) fn new(patch: &FilterPatch, is_moved: bool) -> Self {
        let on = |on: bool| if on { 1.0 } else { 0.0 };
        let poles = usize::from(patch.ladder).min(STAGES);
        let amount = patch.saturation.clamp(0.0, 1.0);
        let is_ladder = patch.on && poles > 0;
        Self {
            target: Position {
                ladder: on(is_ladder),
                saturates: on(amount > 0.0 || is_moved),
                amount,
                heard: std::array::from_fn(|stage| on(is_ladder && stage + 1 == poles)),
            },
            curve: patch.saturation_curve,
        }
    }

    pub(crate) fn is_on(&self) -> bool {
        self.is_ladder() || self.target.saturates > 0.0
    }

    pub(crate) fn is_ladder(&self) -> bool {
        self.target.ladder > 0.0
    }

    /// The same where a source of the moment moves the saturation, which no patch may say.
    pub(crate) fn moved(&self, offsets: &Offsets) -> Self {
        let mut own = *self;
        if offsets.of(Target::Saturation) != 0.0 {
            own.target.saturates = 1.0;
        }
        own
    }
}

/// Where the filter's knobs, its envelope and the sources have it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Place {
    pub(crate) hz: f32,
    pub(crate) resonance: f32,
    pub(crate) drive: f32,
    /// Leads the amount of the saturation to where the sources have it.
    pub(crate) saturation: f32,
}

/// What it calculates a sample with.
#[derive(Clone, Copy, Debug)]
struct Settings {
    ladder: f32,
    tuning: f32,
    feedback: f32,
    push: f32,
    /// How much is heard of each stage, with what makes up for the push.
    heard: [f32; STAGES],
    saturates: f32,
    /// Of the curve before and of the one it goes to.
    bent: [Bent; 2],
    /// How much of the way between the two curves it has gone.
    curve: f32,
}

impl Settings {
    fn of(position: &Position, place: &Place, curves: &Curves, twice_the_rate: f32) -> Self {
        let [into, level] = push(place.drive);
        let feedback = feedback(place.resonance, place.hz);
        // Without the ladder its numbers do not matter, and need not be worked out.
        let is_ladder = position.ladder > 0.0;
        let bent = |curve| match position.saturates > 0.0 {
            true => Bent::of(curve, place.saturation),
            false => Bent::default(),
        };
        Self {
            ladder: position.ladder,
            tuning: if is_ladder {
                ladder::tuning(place.hz * kept_in_tune(feedback, place.hz), twice_the_rate)
            } else {
                0.0
            },
            feedback,
            push: into,
            heard: position.heard.map(|heard| heard * level),
            saturates: position.saturates,
            bent: curves.both.map(bent),
            curve: curves.way,
        }
    }

    fn zip(self, other: Self, f: impl Fn(f32, f32) -> f32 + Copy) -> Self {
        Self {
            ladder: f(self.ladder, other.ladder),
            tuning: f(self.tuning, other.tuning),
            feedback: f(self.feedback, other.feedback),
            push: f(self.push, other.push),
            heard: std::array::from_fn(|stage| f(self.heard[stage], other.heard[stage])),
            saturates: f(self.saturates, other.saturates),
            bent: std::array::from_fn(|n| Bent {
                gain: f(self.bent[n].gain, other.bent[n].gain),
                through: f(self.bent[n].through, other.bent[n].through),
            }),
            curve: f(self.curve, other.curve),
        }
    }
}

/// The curve of the saturation, and the one that it goes to while that has been changed. `way` is how far.
#[derive(Clone, Copy, Debug, Default)]
struct Curves {
    both: [SaturationCurve; 2],
    way: f32,
}

impl Curves {
    fn still(curve: SaturationCurve) -> Self {
        Self {
            both: [curve; 2],
            way: 0.0,
        }
    }

    /// Goes at most `most` of the way on. Another change waits until it is there.
    fn follow(&mut self, curve: SaturationCurve, most: f32) {
        if self.way >= 1.0 {
            *self = Self::still(self.both[1]);
        }
        if self.way == 0.0 {
            self.both[1] = curve;
        }
        if self.both[0] != self.both[1] {
            self.way = (self.way + most).min(1.0);
        }
    }
}

/// What it holds of one copy of a note, beside the ladder and the saturation.
#[derive(Clone, Copy, Debug, Default)]
struct Way {
    /// The two rows of the way to twice the rate and those of the way back.
    rows: Rows<4>,
    /// The last two samples at twice the rate.
    done: [f32; 2],
    /// The last output before [`Self::rest`].
    out: f32,
    rest: Rest,
    /// The middle of the wave that came out last.
    middle: f32,
}

/// The ladder and the saturation of one voice.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Bending {
    /// `None` while neither has anything to do.
    now: Option<(Position, Settings)>,
    curves: Curves,
    detour: Detour<DELAY>,
    ladder: Ladder,
    saturation: Saturation,
    ways: [Way; MAX_UNISON],
    /// How many copies the last sample had.
    used: usize,
    volume: NoteVolume,
}

/// The settings through a few samples, on a straight line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sweep {
    now: Settings,
    step: Settings,
    lateness: f32,
    /// How much of the way to its middle [`Way::middle`] goes with each sample.
    to_middle: f32,
    limits: Limits,
    /// Whether anything goes through the ladder, through the saturation, and to another curve.
    is_ladder: bool,
    saturates: bool,
    /// Whether anything is heard of the sound without the ladder.
    needs_plain: bool,
}

impl Sweep {
    pub(crate) fn needs_plain(&self) -> bool {
        self.needs_plain
    }
}

impl Bending {
    /// Gets ready for a block. Returns whether it does anything in it.
    pub(crate) fn begin(
        &mut self,
        shared: &Shared,
        is_new: bool,
        place: impl Fn(f32) -> Place,
        weights: impl Fn() -> Weights,
        sample_rate: f32,
    ) -> bool {
        let is_on = shared.is_on();
        if !is_on && self.detour.is_out() && self.volume.is_before() {
            if self.now.is_some() {
                *self = Self::default();
            }
        } else if self.now.is_none() {
            // A note that has begun is led there from what it was.
            let start = if is_new {
                shared.target
            } else {
                Position {
                    ladder: 0.0,
                    saturates: 0.0,
                    ..shared.target
                }
            };
            self.curves = Curves::still(shared.curve);
            self.detour = Detour::new(is_new);
            self.volume = NoteVolume::new(weights(), is_new);
            let place = place(start.amount);
            let settings = Settings::of(&start, &place, &self.curves, 2.0 * sample_rate);
            self.now = Some((start, settings));
        }
        self.now.is_some()
    }

    /// The settings through the next few samples, at whose end the filter is at the place that `place`
    /// gives for the amount of the saturation. They go `share` of the way that is left.
    pub(crate) fn sweep(
        &mut self,
        shared: &Shared,
        place: impl Fn(f32) -> Place,
        weights: impl Fn() -> Weights,
        sample_rate: f32,
        (share, samples): (f32, usize),
    ) -> Option<Sweep> {
        let (position, start) = self.now?;
        let is_on = shared.is_on();
        self.detour.sweep(is_on, share, samples);
        self.volume.sweep(&weights(), is_on, share, samples);
        self.curves.follow(shared.curve, share);
        let next = position.towards(shared.target, share);
        let mut end = Settings::of(&next, &place(next.amount), &self.curves, 2.0 * sample_rate);
        let mut start = start;
        // What comes in only now has its place from the start.
        if position.ladder == 0.0 {
            (start.tuning, self.ladder) = (end.tuning, Ladder::default());
        } else if next.ladder == 0.0 {
            end.tuning = start.tuning;
        }
        // The way to a curve ends where the next one begins, which has its place from the start too.
        if start.curve >= 1.0 {
            start.curve = 0.0;
            start.bent[0] = start.bent[1];
        }
        if start.curve == 0.0 {
            start.bent[1] = end.bent[1];
        }
        if position.saturates == 0.0 {
            start.bent = end.bent;
        } else if next.saturates == 0.0 {
            end.bent = start.bent;
        }
        self.now = Some((next, end));
        if position.ladder > 0.0 || next.ladder > 0.0 {
            self.ladder.settle();
        }
        for way in &mut self.ways[..self.used] {
            way.rows.settle();
            way.rest.settle();
            if self.detour.is_empty() || way.middle.abs() < 1e-20 {
                way.middle = 0.0;
            }
            if way.out.abs() < 1e-20 {
                way.out = 0.0;
            }
        }
        let sweep = Self::moving(start, end, sample_rate, samples);
        Some(Sweep {
            needs_plain: sweep.needs_plain || !self.is_whole(),
            ..sweep
        })
    }

    pub(crate) fn is_in_use(&self) -> bool {
        self.now.is_some()
    }

    /// Whether all of the sound goes this way.
    fn is_whole(&self) -> bool {
        self.detour.share() == 1.0 && self.detour.is_still()
    }

    fn moving(start: Settings, end: Settings, sample_rate: f32, samples: usize) -> Sweep {
        let per_sample = 1.0 / samples as f32;
        Sweep {
            now: start,
            step: end.zip(start, |end, start| (end - start) * per_sample),
            lateness: ladder::lateness(2.0 * sample_rate),
            to_middle: -(-std::f32::consts::TAU * LEAN_HZ / sample_rate).exp_m1(),
            limits: Limits::new(sample_rate),
            is_ladder: start.ladder > 0.0 || end.ladder > 0.0,
            saturates: start.saturates > 0.0 || end.saturates > 0.0,
            needs_plain: start.ladder != 1.0 || end.ladder != 1.0,
        }
    }

    /// The settings of a note that has not moved yet.
    pub(crate) fn still(&self, sample_rate: f32) -> Option<Sweep> {
        let (_, settings) = self.now?;
        Some(Self::moving(settings, settings, sample_rate, 1))
    }

    /// What the next sample is multiplied by before the filter, whose operators bring it `late` by so many
    /// samples. To be asked once for each sample, before [`Self::next`].
    #[inline]
    pub(crate) fn before(
        &mut self,
        envelopes: &Weights,
        heard: &Weights,
        late: usize,
        sweep: &Sweep,
    ) -> f32 {
        let [into, _] = self.volume.next(envelopes, heard, late, sweep.limits);
        into
    }

    /// The next sample of the first `N` copies: `input` as it goes into the filter, and `plain` as it comes
    /// out of the one that is not a ladder.
    // Not inlined: it is large, and the many voices without it would have to step around it.
    #[inline(never)]
    pub(crate) fn next<const N: usize>(
        &mut self,
        input: [f32; N],
        plain: [f32; N],
        sweep: &mut Sweep,
    ) -> [f32; N] {
        let now = sweep.now;
        sweep.now = now.zip(sweep.step, |now, step| now + step);
        let volume = self.volume.of_late(0);
        let past = self.detour.wait(plain.map(|plain| plain * volume));
        let share = self.detour.share();
        if self.detour.is_empty() {
            return past;
        }
        self.detour.advance();
        self.used = N;

        // The way back is a sample behind, so both ways go in one step, as in the drive.
        let mut done = [[0.0; N]; 2];
        let mut back = [0.0; N];
        for copy in 0..N {
            let into = plain[copy] + now.ladder * (input[copy] - plain[copy]);
            let way = &mut self.ways[copy];
            let [first, second] = way.done;
            let [early, late, back_late, back_early] = way.rows.next([into, into, second, first]);
            (done[0][copy], done[1][copy]) = (early, late);
            back[copy] = 0.5 * (back_late + back_early);
        }
        if sweep.is_ladder {
            let stages = Stages::new(now.tuning, sweep.lateness, now.feedback);
            for half in &mut done {
                let pushed = half.map(|x| x * now.push);
                let out = self.ladder.next(pushed, &stages, &now.heard);
                for copy in 0..N {
                    half[copy] += now.ladder * (out[copy] - half[copy]);
                }
            }
        }
        if sweep.saturates {
            for half in &mut done {
                *half = self.saturate(*half, &now);
            }
        }
        let volume = self.volume.of_late(DELAY);
        let highs = HIGHS * now.saturates;
        let rest = REST + (REST_BENT - REST) * now.saturates;
        std::array::from_fn(|copy| {
            let way = &mut self.ways[copy];
            way.done = done.map(|half| half[copy]);
            way.out = (1.0 + highs) * back[copy] - highs * way.out;
            let out = way.rest.next(way.out, rest) * volume;
            way.middle += sweep.to_middle * (out - way.middle);
            past[copy] + share * (out - way.middle - past[copy])
        })
    }

    #[inline]
    fn saturate<const N: usize>(&mut self, input: [f32; N], now: &Settings) -> [f32; N] {
        let [from, to] = self.curves.both;
        let mut bent = self.saturation.next(input, from, &now.bent[0]);
        if from != to {
            let other = self.saturation.next(input, to, &now.bent[1]);
            for copy in 0..N {
                bent[copy] += now.curve * (other[copy] - bent[copy]);
            }
        }
        self.saturation.hold(input);
        for copy in 0..N {
            bent[copy] = input[copy] + now.saturates * (bent[copy] - input[copy]);
        }
        bent
    }

    /// How late a note that has just begun comes out of it, in samples.
    pub(crate) fn ahead(&self) -> usize {
        self.detour.ahead()
    }

    /// Whether it can still be heard after the operators are silent.
    pub(crate) fn sounds(&self) -> bool {
        // What the volume leaves at its end is the middle on its way back.
        let is_settled = |way: &Way| way.middle.abs() < SILENT;
        self.now.is_some()
            && (self.volume.sounds(DELAY) || !self.ways[..self.used].iter().all(is_settled))
    }

    /// Lets the second copy of the note go on from where the first one is.
    pub(crate) fn split(&mut self) {
        self.detour.split();
        self.ladder.split();
        self.saturation.split();
        self.ways[1] = self.ways[0];
    }
}
