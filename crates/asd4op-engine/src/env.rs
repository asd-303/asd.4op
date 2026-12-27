//! Envelopes: from an initial level to a peak, to the sustain while the key is held, and to an
//! end level after it is let go, each way along a curve of its own. They can loop.

use crate::Rules;
use std::ops::{Add, Mul, Sub};

/// Envelope times and sustain as the user sees them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvParams {
    pub attack_s: f32,
    pub decay_s: f32,
    /// Sustain level, 0..=1.
    pub sustain: f32,
    pub release_s: f32,
}

impl Default for EnvParams {
    fn default() -> Self {
        Self {
            attack_s: 0.002,
            decay_s: 0.6,
            sustain: 0.6,
            release_s: 0.3,
        }
    }
}

/// What repeats while the key is held, and whether letting it go matters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Looping {
    #[default]
    Off,
    /// Attack and decay again, each time the decay has arrived.
    Free,
    /// Attack and decay again every so many beats of the song, counted from the note's start.
    Beats(f32),
    /// Attack and decay again at the start of every step of the song this many beats long, in
    /// time with its bars.
    Synced(f32),
    /// Attack, decay and release run through whether the key is held or not, as for drums.
    OneShot,
}

impl Looping {
    /// The names of the ways, in the order of their numbers.
    pub const NAMES: [&str; 5] = ["off", "free", "beats", "sync", "one shot"];

    /// The number of the way, the place of its name in [`Self::NAMES`].
    pub fn number(self) -> usize {
        match self {
            Looping::Off => 0,
            Looping::Free => 1,
            Looping::Beats(_) => 2,
            Looping::Synced(_) => 3,
            Looping::OneShot => 4,
        }
    }
}

/// The levels, curves, loop and time scaling of an envelope. The default is the envelope asd.4op
/// always had.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvShape {
    /// Where a note starts, 0..=1.
    pub initial: f32,
    /// Where the attack leads, 0..=1.
    pub peak: f32,
    /// Where the release leads, 0..=1.
    pub end: f32,
    /// -1..=1 each. 0 is a straight line. Towards 1 most of the way goes at the start, towards
    /// -1 at the end. At 1 the way is the plain exponential: -60 dB of it in the time.
    pub attack_curve: f32,
    pub decay_curve: f32,
    pub release_curve: f32,
    pub looping: Looping,
    /// -1..=1. At 1 the hardest note's times are half what they are set to and the softest's
    /// twice; below 0 the other way round.
    pub time_by_velocity: f32,
    /// -1..=1. At 1 the times halve with each octave above middle C and double with each below;
    /// below 0 the other way round.
    pub time_by_key: f32,
}

impl Default for EnvShape {
    fn default() -> Self {
        Self {
            initial: 0.0,
            peak: 1.0,
            end: 0.0,
            attack_curve: 0.0,
            decay_curve: 1.0,
            release_curve: 1.0,
            looping: Looping::Off,
            time_by_velocity: 0.0,
            time_by_key: 0.0,
        }
    }
}

/// The key whose times are as they are set, middle C.
const KEY_AS_SET: f32 = 60.0;

impl EnvShape {
    /// By how much the times of a note with this velocity (0..=1) and key are multiplied.
    pub fn time_factor(&self, velocity: f32, key: u8) -> f32 {
        let by_velocity = self.time_by_velocity * (2.0 * velocity - 1.0);
        let by_key = self.time_by_key * (f32::from(key) - KEY_AS_SET) / 12.0;
        let octaves = -by_velocity - by_key;
        if octaves.is_finite() {
            octaves.exp2()
        } else {
            1.0
        }
    }
}

/// Below this level a releasing envelope is considered silent (-80 dB).
pub const SILENCE: f32 = 1e-4;

/// A level the key holds follows a change of it in about this time, so the change does not click.
const FOLLOW_S: f32 = 0.02;
/// After its release, an envelope whose end level is not silent fades out in this time once the
/// note ends.
const FADE_S: f32 = 0.005;

/// What an envelope moves: one level, or several that go together.
pub trait Level:
    Copy + Default + PartialEq + Add<Output = Self> + Sub<Output = Self> + Mul<f32, Output = Self>
{
    /// How far it is to another level, never below 0.
    fn distance(self, to: Self) -> f32;
    /// The way of this length from here towards `goal`.
    fn step_to(self, goal: Self, length: f32) -> Self;
    /// Whether a segment from `from` that has come this far is at its goal or beyond.
    fn is_past(self, from: Self, goal: Self) -> bool;
    fn scaled(self, factor: f64) -> Self;
    /// Whether an envelope that ends here has nothing left to hold.
    fn is_silent(self) -> bool;
}

impl Level for f32 {
    #[inline]
    fn distance(self, to: Self) -> f32 {
        (to - self).abs()
    }

    #[inline]
    fn step_to(self, goal: Self, length: f32) -> Self {
        length.copysign(goal - self)
    }

    #[inline]
    fn is_past(self, from: Self, goal: Self) -> bool {
        (self - goal) * (goal - from) >= 0.0
    }

    #[inline]
    fn scaled(self, factor: f64) -> Self {
        (f64::from(self) * factor) as f32
    }

    #[inline]
    fn is_silent(self) -> bool {
        self < SILENCE
    }
}

/// `base` times itself, `count` times. As `powi` works it out on Linux and macOS: on Windows that is
/// another function, with other last bits, and in the fall of a pitch those add up.
fn power(mut base: f32, mut count: i32) -> f32 {
    let mut result = 1.0;
    loop {
        if count % 2 == 1 {
            result *= base;
        }
        count /= 2;
        if count == 0 {
            return result;
        }
        base *= base;
    }
}

/// Exponential segments reach -60 dB of their distance in the given number of samples.
fn exp_coef(samples: f32) -> f32 {
    if samples < 1.0 {
        0.0
    } else {
        (-(1000.0f32).ln() / samples).exp()
    }
}

/// The way one segment goes from where it started to its goal.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Bend {
    /// A straight line. It covers the distance the segment has as set, or the one it really
    /// has if that is longer, in its time.
    Line { per_sample: f32, set_distance: f32 },
    /// Towards the goal by this factor of what is left with each sample, arriving at -80 dB. `change`
    /// is the factor less 1, without its rounding.
    Exponential { coef: f32, change: f32, nepers: f64 },
    /// Towards a point beyond the goal (`early`, most of the way at the start) or away from one
    /// behind the start (most of it at the end). It arrives in the segment's time. The point is
    /// `overshoot` times the segment's distance away; what is left to it changes by `change`
    /// with each sample.
    Curve {
        change: f32,
        nepers: f64,
        overshoot: f32,
        early: bool,
    },
}

impl Bend {
    fn new(curve: f32, samples: f32, set_distance: f32, shortest: f32) -> Self {
        // Closer to 0 than this, a curve is too straight to be told from a line.
        const STRAIGHT: f32 = 1e-3;
        let curve = if curve.is_nan() {
            0.0
        } else {
            curve.clamp(-1.0, 1.0)
        };
        if curve >= 1.0 {
            let samples = if samples < shortest { 0.0 } else { samples };
            let nepers = 1000f64.ln() / f64::from(samples);
            Bend::Exponential {
                coef: exp_coef(samples),
                change: (-nepers).exp_m1() as f32,
                nepers,
            }
        } else if samples < shortest || curve.abs() < STRAIGHT {
            let per_sample = if samples < shortest {
                1.0
            } else {
                1.0 / samples
            };
            Bend::Line {
                per_sample,
                set_distance,
            }
        } else {
            // A full curve spans the same 60 dB as the exponential.
            let nepers = f64::from(curve.abs()) * 1000f64.ln();
            let early = curve > 0.0;
            let per_sample = nepers / f64::from(samples);
            let change = if early { -per_sample } else { per_sample };
            Bend::Curve {
                change: change.exp_m1() as f32,
                nepers: per_sample,
                overshoot: (1.0 / nepers.exp_m1()) as f32,
                early,
            }
        }
    }

    /// The point a curve runs towards or away from.
    #[inline]
    fn point<L: Level>(early: bool, overshoot: f32, from: L, goal: L) -> L {
        if early {
            goal + (goal - from) * overshoot
        } else {
            from - (goal - from) * overshoot
        }
    }

    /// How far a line goes with each sample.
    #[inline]
    fn line_step<L: Level>(per_sample: f32, set_distance: f32, from: L, goal: L) -> f32 {
        per_sample * set_distance.max(from.distance(goal))
    }

    /// The level a sample later.
    #[inline]
    fn next<L: Level>(self, level: L, from: L, goal: L) -> L {
        match self {
            Bend::Line {
                per_sample,
                set_distance,
            } => {
                let length = Self::line_step(per_sample, set_distance, from, goal);
                level + from.step_to(goal, length)
            }
            Bend::Exponential { coef, .. } => goal + (level - goal) * coef,
            Bend::Curve {
                change,
                overshoot,
                early,
                ..
            } => level + (level - Self::point(early, overshoot, from, goal)) * change,
        }
    }

    /// The level some samples later.
    fn after<L: Level>(self, level: L, from: L, goal: L, samples: usize) -> L {
        let count = i32::try_from(samples).unwrap_or(i32::MAX);
        match self {
            Bend::Line {
                per_sample,
                set_distance,
            } => {
                let length = Self::line_step(per_sample, set_distance, from, goal);
                level + from.step_to(goal, length) * samples as f32
            }
            Bend::Exponential { coef, .. } => goal + (level - goal) * power(coef, count),
            Bend::Curve {
                change,
                overshoot,
                early,
                ..
            } => {
                let point = Self::point(early, overshoot, from, goal);
                let factor = (f64::from(change).ln_1p() * samples as f64).exp();
                point + (level - point).scaled(factor)
            }
        }
    }

    #[inline]
    fn arrived<L: Level>(self, level: L, from: L, goal: L) -> bool {
        match self {
            Bend::Exponential { .. } => level.distance(goal) < SILENCE,
            _ => level.is_past(from, goal),
        }
    }

    /// How many samples, at least one, until the segment arrives. May be one too few.
    fn samples_left<L: Level>(self, level: L, from: L, goal: L) -> usize {
        let samples = match self {
            Bend::Line {
                per_sample,
                set_distance,
            } => level.distance(goal) / Self::line_step(per_sample, set_distance, from, goal),
            Bend::Exponential { coef, .. } => (SILENCE / level.distance(goal)).ln() / coef.ln(),
            Bend::Curve {
                change,
                overshoot,
                early,
                ..
            } => {
                let point = Self::point(early, overshoot, from, goal);
                let share = f64::from(goal.distance(point)) / f64::from(level.distance(point));
                (share.ln() / f64::from(change).ln_1p()) as f32
            }
        };
        // Not a number, or below one, when it is there already.
        samples.ceil().max(1.0) as usize
    }

    /// How many samples until the segment arrives, which may be between two of them.
    fn time_left<L: Level>(self, level: L, from: L, goal: L) -> f64 {
        let left = f64::from(level.distance(goal));
        let time = match self {
            Bend::Line {
                per_sample,
                set_distance,
            } => left / f64::from(Self::line_step(per_sample, set_distance, from, goal)),
            Bend::Exponential { nepers, .. } => (left / f64::from(SILENCE)).ln() / nepers,
            Bend::Curve {
                change,
                nepers,
                overshoot,
                early,
            } => {
                let point = Self::point(early, overshoot, from, goal);
                let share = f64::from(goal.distance(point)) / f64::from(level.distance(point));
                let time = share.ln().abs() / nepers;
                // The point was rounded onto the level, and would hold it for ever. A stage that is over
                // within the sample cannot: what it adds to the level would not be a number.
                if time.is_infinite() && change.is_infinite() {
                    0.0
                } else {
                    time
                }
            }
        };
        // Not a number, or below 0, when it is there already.
        time.max(0.0)
    }

    /// The same for an exact stage that has gone so far of its way. One that leads almost nowhere is over:
    /// a share of the smallest numbers there are is nothing.
    fn exact_time_left<L: Level>(self, gone: L, way: L) -> f64 {
        const NOWHERE: f32 = 1e-20;
        if way.distance(L::default()) < NOWHERE {
            0.0
        } else {
            self.time_left(gone, L::default(), way)
        }
    }

    /// The level after a time in samples, no longer than [`Self::time_left`].
    fn after_time<L: Level>(self, level: L, from: L, goal: L, time: f64) -> L {
        match self {
            Bend::Line {
                per_sample,
                set_distance,
            } => {
                let length = Self::line_step(per_sample, set_distance, from, goal);
                level + from.step_to(goal, length).scaled(time)
            }
            Bend::Exponential { nepers, .. } => {
                goal + (level - goal).scaled((-nepers * time).exp())
            }
            Bend::Curve {
                nepers,
                overshoot,
                early,
                ..
            } => {
                let point = Self::point(early, overshoot, from, goal);
                let nepers = if early { -nepers } else { nepers };
                point + (level - point).scaled((nepers * time).exp())
            }
        }
    }

    /// What a sample adds to a level: a constant step, and this share of its way from a point.
    #[inline]
    fn step<L: Level>(self, from: L, goal: L) -> (L, L, f32) {
        match self {
            Bend::Line {
                per_sample,
                set_distance,
            } => {
                let length = Self::line_step(per_sample, set_distance, from, goal);
                (from.step_to(goal, length), goal, 0.0)
            }
            Bend::Exponential { coef, .. } => (L::default(), goal, coef - 1.0),
            Bend::Curve {
                change,
                overshoot,
                early,
                ..
            } => {
                let point = Self::point(early, overshoot, from, goal);
                (L::default(), point, change)
            }
        }
    }

    /// What the next sample adds to a level, for [`Env::go_exactly`].
    #[inline]
    fn way_of_a_sample<L: Level>(self, level: L, from: L, goal: L) -> L {
        let (step, point, change) = match self {
            Bend::Exponential { change, .. } => (L::default(), goal, change),
            _ => self.step(from, goal),
        };
        step + (level - point) * change
    }

    /// What a time in samples adds to a level, for [`Env::go_exactly`].
    fn way<L: Level>(self, level: L, from: L, goal: L, time: f64) -> L {
        match self {
            Bend::Line {
                per_sample,
                set_distance,
            } => {
                let length = Self::line_step(per_sample, set_distance, from, goal);
                from.step_to(goal, length).scaled(time)
            }
            Bend::Exponential { nepers, .. } => (level - goal).scaled((-nepers * time).exp_m1()),
            Bend::Curve {
                nepers,
                overshoot,
                early,
                ..
            } => {
                let point = Self::point(early, overshoot, from, goal);
                let nepers = if early { -nepers } else { nepers };
                (level - point).scaled((nepers * time).exp_m1())
            }
        }
    }

    /// Which share of the way between two levels a segment has gone in the mean over the time
    /// from one to the other: half of it on a line, more or less on a curve.
    #[inline]
    fn mean_share(self, time: f64) -> f32 {
        let (nepers, early) = match self {
            Bend::Line { .. } => return 0.5,
            Bend::Exponential { nepers, .. } => (nepers * time, true),
            Bend::Curve { nepers, early, .. } => (nepers * time, early),
        };
        let beyond_half = if nepers < 0.1 {
            nepers / 12.0
        } else {
            -1.0 / (-nepers).exp_m1() - 1.0 / nepers - 0.5
        };
        (if early {
            0.5 + beyond_half
        } else {
            0.5 - beyond_half
        }) as f32
    }
}

/// Per-sample rates derived from an envelope's settings at a given sample rate, for each voice,
/// because the times depend on its note. Worked out when the note starts and when the settings
/// change, so the per-sample path has no `exp`.
#[derive(Clone, Copy, Debug)]
pub struct EnvRates<L = f32> {
    initial: L,
    peak: L,
    sustain: L,
    end: L,
    attack: Bend,
    decay: Bend,
    release: Bend,
    /// The share of a level held that is left after a sample on its way to a new one.
    follow: f32,
    fade: Bend,
    looping: Looping,
    /// Whether stages take exactly their time, see [`Rules::stages_are_exact`].
    are_exact: bool,
}

impl Default for EnvRates {
    fn default() -> Self {
        Self::new(&EnvParams::default(), 48_000.0)
    }
}

impl EnvRates {
    /// The envelope asd.4op always had.
    pub fn new(p: &EnvParams, sample_rate: f32) -> Self {
        Self::shaped(p, &EnvShape::default(), sample_rate, 1.0)
    }

    /// `times` multiplies every time.
    pub fn shaped(p: &EnvParams, shape: &EnvShape, sample_rate: f32, times: f32) -> Self {
        let level = |level: f32| {
            if level.is_nan() {
                0.0
            } else {
                level.clamp(0.0, 1.0)
            }
        };
        let levels = [shape.initial, shape.peak, p.sustain, shape.end].map(level);
        Self::between(levels, p, shape, sample_rate, times, 1.0)
    }

    /// The highest level of a whole note.
    pub(crate) fn highest(&self) -> f32 {
        let levels = [self.initial, self.peak, self.sustain, self.end];
        levels.into_iter().fold(0.0, f32::max)
    }
}

impl<L: Level> EnvRates<L> {
    /// The rates between an initial, a peak, a sustain and an end level, with the times of `p`
    /// and everything but the levels of `shape`.
    /// A stage shorter than `shortest`, in samples, takes one: that is 1 for all but [`Env::trace`],
    /// which needs no stage to take any time.
    pub(crate) fn between(
        [initial, peak, sustain, end]: [L; 4],
        p: &EnvParams,
        shape: &EnvShape,
        sample_rate: f32,
        times: f32,
        shortest: f32,
    ) -> Self {
        let samples = |seconds: f32| seconds * times * sample_rate;
        Self {
            initial,
            peak,
            sustain,
            end,
            attack: Bend::new(
                shape.attack_curve,
                samples(p.attack_s),
                initial.distance(peak),
                shortest,
            ),
            decay: Bend::new(
                shape.decay_curve,
                samples(p.decay_s),
                peak.distance(sustain),
                shortest,
            ),
            release: Bend::new(
                shape.release_curve,
                samples(p.release_s),
                sustain.distance(end),
                shortest,
            ),
            follow: exp_coef(FOLLOW_S * sample_rate),
            fade: Bend::new(0.0, FADE_S * sample_rate, 1.0, 1.0),
            looping: shape.looping,
            are_exact: false,
        }
    }

    /// The same for a sound with these rules, by which stages may take exactly their time. Without this
    /// they do not.
    pub fn by(self, rules: Rules) -> Self {
        Self {
            are_exact: rules.stages_are_exact(),
            ..self
        }
    }

    /// The loop's length in beats, if it follows the song.
    fn beats(&self) -> Option<f64> {
        match self.looping {
            Looping::Beats(beats) | Looping::Synced(beats) => Some(f64::from(beats)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
    /// Holds the end level after the release, until the note ends.
    Ended,
    /// From the end level to silence.
    Fade,
}

#[derive(Clone, Copy, Debug)]
pub struct Env<L = f32> {
    stage: Stage,
    level: L,
    /// Where the segment started, and the goal it started towards.
    from: L,
    toward: L,
    /// Where stages are exact: how far the segment has gone, and what rounding has kept back from that,
    /// see [`Self::go_exactly`].
    gone: L,
    kept_back: L,
    /// While the loop follows the song: how many of its lengths have gone by, how far it is
    /// into the next (0..1), and how far it goes with each sample. Kept apart so that a sample
    /// needs no rounding. Not numbers until a synced loop has found its place in the song.
    loops: f64,
    loop_phase: f64,
    loops_per_sample: f64,
    /// Between [`Self::gate_on`] and [`Self::gate_off`], whether that ends the attack, decay or
    /// sustain or not.
    key_down: bool,
}

impl<L: Level> Default for Env<L> {
    fn default() -> Self {
        Self {
            stage: Stage::Idle,
            level: L::default(),
            from: L::default(),
            toward: L::default(),
            gone: L::default(),
            kept_back: L::default(),
            loops: 0.0,
            loop_phase: 0.0,
            loops_per_sample: 0.0,
            key_down: false,
        }
    }
}

impl<L: Level> Env<L> {
    /// Start (or restart) the attack from the current level, so a retrigger doesn't click. A
    /// note that starts from silence starts at the initial level.
    pub fn gate_on(&mut self, r: &EnvRates<L>) {
        if self.stage == Stage::Idle {
            self.level = r.initial;
            let start = match r.looping {
                Looping::Synced(_) => f64::NAN,
                _ => 0.0,
            };
            (self.loops, self.loop_phase) = (start, start);
        };
        self.key_down = true;
        self.enter(Stage::Attack, r);
    }

    pub fn gate_off(&mut self, r: &EnvRates<L>) {
        let held = self.is_held();
        self.key_down = false;
        if held && r.looping != Looping::OneShot {
            self.enter(Stage::Release, r);
        }
    }

    pub fn is_idle(&self) -> bool {
        self.stage == Stage::Idle
    }

    pub fn is_releasing(&self) -> bool {
        self.stage == Stage::Release
    }

    /// Whether the release is over, and the envelope is silent or holds its end level.
    pub(crate) fn is_finished(&self) -> bool {
        matches!(self.stage, Stage::Idle | Stage::Ended)
    }

    /// Whether the level stays where it is until the next [`Self::gate_on`] or `gate_off`.
    pub(crate) fn is_settled(&self, r: &EnvRates<L>) -> bool {
        // A level that follows its goal may stop this close to it, because of rounding.
        const NEAR: f32 = 1e-5;
        let arrived = self.level.distance(self.goal(r)) < NEAR;
        match self.stage {
            Stage::Idle => true,
            Stage::Ended => arrived,
            Stage::Sustain => arrived && self.loops_per_sample == 0.0 && self.sustains(r),
            _ => false,
        }
    }

    /// Whether the sustain goes on, as long as no loop in time with the song starts again.
    fn sustains(&self, r: &EnvRates<L>) -> bool {
        self.key_down && !matches!(r.looping, Looping::OneShot | Looping::Free)
    }

    /// From the end level to silence, because the note ends.
    pub(crate) fn fade_out(&mut self, r: &EnvRates<L>) {
        if self.stage == Stage::Ended {
            self.enter(Stage::Fade, r);
        }
    }

    pub fn level(&self) -> L {
        self.level
    }

    fn is_held(&self) -> bool {
        self.key_down && matches!(self.stage, Stage::Attack | Stage::Decay | Stage::Sustain)
    }

    fn goal(&self, r: &EnvRates<L>) -> L {
        match self.stage {
            Stage::Attack => r.peak,
            Stage::Decay | Stage::Sustain => r.sustain,
            Stage::Release | Stage::Ended => r.end,
            Stage::Idle | Stage::Fade => L::default(),
        }
    }

    fn bend(&self, r: &EnvRates<L>) -> Bend {
        match self.stage {
            Stage::Attack => r.attack,
            Stage::Decay => r.decay,
            Stage::Release => r.release,
            _ => r.fade,
        }
    }

    fn enter(&mut self, stage: Stage, r: &EnvRates<L>) {
        self.stage = stage;
        self.start_from_here(self.goal(r));
    }

    #[inline]
    fn start_from_here(&mut self, goal: L) {
        (self.from, self.toward) = (self.level, goal);
        (self.gone, self.kept_back) = Default::default();
    }

    /// How far the segment has gone and how far it leads, both from where it started. A level may be so
    /// close to its goal, or to where it started, that the way between them is lost in its rounding. From
    /// the start every way has all of its digits, so the segment is worked out as one from 0.
    #[inline]
    fn exact_way(&mut self, goal: L) -> (L, L) {
        // By other rules until now, which do not keep it.
        if self.from + self.gone != self.level {
            (self.gone, self.kept_back) = (self.level - self.from, L::default());
        }
        (self.gone, goal - self.from)
    }

    /// Goes on by a way. What rounding keeps back of it goes along with the next one, so that it is not
    /// lost: a way may be too short to change the level at all.
    #[inline]
    fn go_exactly(&mut self, way: L) {
        let way = way + self.kept_back;
        let gone = self.gone + way;
        self.kept_back = way - (gone - self.gone);
        self.gone = gone;
        self.level = self.from + gone;
    }

    /// The segment has arrived at its goal.
    fn arrive(&mut self, r: &EnvRates<L>) {
        self.level = self.goal(r);
        let next = match self.stage {
            Stage::Attack => Stage::Decay,
            Stage::Decay => match r.looping {
                Looping::Free if self.key_down => Stage::Attack,
                Looping::OneShot => Stage::Release,
                _ => Stage::Sustain,
            },
            Stage::Release if !r.end.is_silent() => Stage::Ended,
            _ => {
                self.level = L::default();
                Stage::Idle
            }
        };
        self.enter(next, r);
    }

    /// A goal that moved while the segment ran is gone to from where the level is, without a
    /// jump.
    #[inline]
    fn follow_goal(&mut self, goal: L) {
        if goal != self.toward {
            self.start_from_here(goal);
        }
    }

    /// Keeps a loop that follows the song in time with it, from the start of a block on.
    /// `beats` is where the song is then, and `beats_per_sample` how fast it goes.
    pub(crate) fn keep_time(&mut self, r: &EnvRates<L>, beats: f64, beats_per_sample: f64) {
        let Some(length) = r.beats().filter(|length| *length > 0.0) else {
            self.loops_per_sample = 0.0;
            return;
        };
        self.loops_per_sample = beats_per_sample / length;
        if let Looping::Synced(_) = r.looping {
            let place = beats / length;
            let (loops, phase) = (place.floor(), place - place.floor());
            // A step that began while the voice was between two blocks.
            if loops > self.loops && self.is_held() {
                self.enter(Stage::Attack, r);
            }
            (self.loops, self.loop_phase) = (loops, phase);
        }
    }

    /// Goes on by some samples of the loop, and starts the attack again when a length is over.
    #[inline]
    fn loop_on(&mut self, r: &EnvRates<L>, samples: usize) {
        if self.loops_per_sample > 0.0 {
            self.loop_phase += self.loops_per_sample * samples as f64;
            if self.loop_phase >= 1.0 {
                let whole = self.loop_phase.floor();
                self.loop_phase -= whole;
                self.loops += whole;
                if self.is_held() {
                    self.enter(Stage::Attack, r);
                }
            }
        }
    }

    /// Samples until the next length of a loop that follows the song is over, if there is one.
    fn samples_to_loop(&self) -> usize {
        if self.loops_per_sample > 0.0 && self.is_held() && self.loop_phase.is_finite() {
            let left = (1.0 - self.loop_phase) / self.loops_per_sample;
            left.ceil().max(1.0) as usize
        } else {
            usize::MAX
        }
    }

    /// Leaves the sustain if the way it loops says so, which may have changed while the key was
    /// held, or after it was let go.
    #[inline]
    fn leave_sustain(&mut self, r: &EnvRates<L>) {
        if self.stage == Stage::Sustain {
            if !self.key_down || r.looping == Looping::OneShot {
                self.enter(Stage::Release, r);
            } else if r.looping == Looping::Free {
                self.enter(Stage::Attack, r);
            }
        }
    }

    #[inline]
    pub fn next(&mut self, r: &EnvRates<L>) -> L {
        self.leave_sustain(r);
        match self.stage {
            Stage::Idle => {}
            // Follow changes of the level held, without a jump.
            Stage::Sustain | Stage::Ended => {
                let goal = self.goal(r);
                self.level = goal + (self.level - goal) * r.follow;
            }
            _ => {
                let goal = self.goal(r);
                self.follow_goal(goal);
                let bend = self.bend(r);
                let arrived = if r.are_exact {
                    let (gone, goal) = self.exact_way(goal);
                    self.go_exactly(bend.way_of_a_sample(gone, L::default(), goal));
                    bend.arrived(self.gone, L::default(), goal)
                } else {
                    self.level = bend.next(self.level, self.from, goal);
                    bend.arrived(self.level, self.from, goal)
                };
                if arrived {
                    self.arrive(r);
                }
            }
        }
        self.loop_on(r, 1);
        self.level
    }

    /// Goes on by a number of samples, with stages that end and loops that start again exactly
    /// when they should, also between two samples. `piece` gets the way in pieces, each within
    /// one sample: when it starts, how long it takes, both in samples, and its first, mean and
    /// last level.
    #[inline]
    pub(crate) fn trace(
        &mut self,
        r: &EnvRates<L>,
        samples: usize,
        mut piece: impl FnMut(f64, f64, [L; 3]),
    ) {
        let end = samples as f64;
        let mut at = 0.0;
        // Of a free loop. One shorter than a sample waits for the rest of it, so that this ends.
        let mut restarted = f64::NEG_INFINITY;
        while at < end {
            self.leave_sustain(r);
            let goal = self.goal(r);
            let holds = matches!(self.stage, Stage::Idle | Stage::Sustain | Stage::Ended);
            let bend = self.bend(r);
            if !holds {
                self.follow_goal(goal);
            }
            // Exact stages are worked out from 0 on, see [`Self::exact_way`].
            let is_exact = r.are_exact && !holds;
            let origin = self.from;
            let shown = |level: L| if is_exact { origin + level } else { level };
            let (start, from, goal) = if is_exact {
                let (gone, goal) = self.exact_way(goal);
                (gone, L::default(), goal)
            } else {
                (self.level, self.from, goal)
            };
            let arrival = if holds {
                f64::INFINITY
            } else if is_exact {
                at + bend.exact_time_left(start, goal)
            } else {
                at + bend.time_left(start, from, goal)
            };
            let again = if self.loops_per_sample > 0.0 && self.loop_phase.is_finite() {
                at + (1.0 - self.loop_phase) / self.loops_per_sample
            } else {
                f64::INFINITY
            };
            let until = arrival.min(again).min(end);
            let arrives = arrival <= until;

            // The way of a whole sample: a constant step, and a share of what is left to a point.
            let (step, point, change, whole_mean) = if holds {
                (L::default(), goal, r.follow - 1.0, 0.5)
            } else {
                let (step, point, change) = bend.step(from, goal);
                (step, point, change, bend.mean_share(1.0))
            };
            let (mut level, mut time) = (start, at);
            while time < until {
                let next = (time.floor() + 1.0).min(until);
                let whole = next - time == 1.0;
                let to = if arrives && next == until {
                    goal
                } else if holds || (whole && next < until) {
                    level + step + (level - point) * change
                } else if is_exact && next == until {
                    self.go_exactly(bend.way(start, from, goal, until - at));
                    self.gone
                } else {
                    // From the start, so that the roundings of the samples do not add up.
                    bend.after_time(start, from, goal, next - at)
                };
                let share = if whole || holds {
                    whole_mean
                } else {
                    bend.mean_share(next - time)
                };
                let levels = [level, level + (to - level) * share, to];
                piece(time, next - time, levels.map(shown));
                (level, time) = (to, next);
            }
            self.level = shown(level);
            if again <= until {
                self.loops += 1.0;
                self.loop_phase = 0.0;
                if self.is_held() {
                    self.enter(Stage::Attack, r);
                }
            } else {
                self.loop_phase += self.loops_per_sample * (until - at);
                if arrives {
                    let decayed = self.stage == Stage::Decay;
                    self.arrive(r);
                    if decayed && self.stage == Stage::Attack {
                        if until - restarted < 1.0 {
                            let rest = (restarted + 1.0).min(end);
                            piece(until, rest - until, [self.level; 3]);
                            at = rest;
                            continue;
                        }
                        restarted = until;
                    }
                }
            }
            at = until;
        }
    }

    /// Goes on by a number of samples at once.
    pub(crate) fn advance(&mut self, r: &EnvRates<L>, mut samples: usize) {
        while samples > 0 && self.stage != Stage::Idle {
            let to_loop = self.samples_to_loop();
            let span = samples.min(to_loop);
            self.run(r, span);
            self.loop_on(r, span);
            samples -= span;
        }
    }

    /// Goes on by a number of samples in which no loop starts again.
    fn run(&mut self, r: &EnvRates<L>, mut samples: usize) {
        while samples > 0 {
            self.leave_sustain(r);
            let goal = self.goal(r);
            match self.stage {
                Stage::Idle => return,
                Stage::Sustain | Stage::Ended => {
                    let count = i32::try_from(samples).unwrap_or(i32::MAX);
                    self.level = goal + (self.level - goal) * power(r.follow, count);
                    return;
                }
                _ => {
                    self.follow_goal(goal);
                    let bend = self.bend(r);
                    if r.are_exact {
                        let (gone, goal) = self.exact_way(goal);
                        let left = bend.exact_time_left(gone, goal);
                        let span = samples.min(left.ceil().max(1.0) as usize);
                        samples -= span;
                        if left <= span as f64 {
                            self.arrive(r);
                        } else {
                            self.go_exactly(bend.way(gone, L::default(), goal, span as f64));
                        }
                        continue;
                    }
                    let left = bend.samples_left(self.level, self.from, goal);
                    let span = samples.min(left);
                    self.level = bend.after(self.level, self.from, goal, span);
                    samples -= span;
                    let line = matches!(bend, Bend::Line { .. });
                    if (line && span == left) || bend.arrived(self.level, self.from, goal) {
                        self.arrive(r);
                    }
                }
            }
        }
    }
}

impl Env {
    /// The highest level of the next few samples.
    pub(crate) fn highest_within(&self, r: &EnvRates, samples: usize) -> f32 {
        let mut later = *self;
        later.advance(r, samples);
        let highest = self.level.max(later.level);
        // An attack may have arrived in between and be on its way down again.
        if self.stage == Stage::Attack && later.stage != Stage::Attack {
            highest.max(r.peak)
        } else {
            highest
        }
    }
}

#[cfg(test)]
mod stage_ends;

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn run(env: &mut Env, r: &EnvRates, n: usize) -> f32 {
        let mut v = 0.0;
        for _ in 0..n {
            v = env.next(r);
        }
        v
    }

    #[test]
    fn attack_reaches_full_in_attack_time() {
        let p = EnvParams {
            attack_s: 0.01,
            decay_s: 1.0,
            sustain: 0.5,
            release_s: 0.1,
        };
        let r = EnvRates::new(&p, SR);
        let mut e = Env::default();
        e.gate_on(&r);
        let half = run(&mut e, &r, 240);
        assert!((half - 0.5).abs() < 0.01, "half-way through attack: {half}");
        run(&mut e, &r, 241);
        assert!(e.level() > 0.99);
    }

    /// Operators go sample by sample, the filter a few samples at a time, and the pitch in pieces
    /// of samples, there also from as far away as 96 semitones.
    #[test]
    fn a_minute_goes_the_same_way_however_an_envelope_goes_on() {
        const SR: f32 = 192_000.0;
        const SPAN: usize = 16;
        type GoOn = fn(&mut Env, &EnvRates);
        let ways: [(&str, GoOn); 3] = [
            ("next", |env, r| {
                (0..SPAN).for_each(|_| {
                    env.next(r);
                });
            }),
            ("advance", |env, r| env.advance(r, SPAN)),
            ("trace", |env, r| env.trace(r, SPAN, |_, _, _| {})),
        ];
        let minute = EnvParams {
            attack_s: 60.0,
            ..EnvParams::default()
        };
        for highest in [1.0, 96.0] {
            for curve in [-1.0f32, -0.5, 0.0, 0.5] {
                let shape = EnvShape {
                    attack_curve: curve,
                    ..EnvShape::default()
                };
                // Down, from the initial level to a peak of 0.
                let levels = [highest, 0.0, 0.0, 0.0];
                let rates = EnvRates::between(levels, &minute, &shape, SR, 1.0, 1.0);
                for (name, go_on) in ways {
                    let mut env = Env::default();
                    env.gate_on(&rates.by(Rules::NEWEST));
                    for quarter in 1..=3 {
                        for _ in 0..(15.0 * SR) as usize / SPAN {
                            go_on(&mut env, &rates.by(Rules::NEWEST));
                        }
                        let share = f64::from(quarter) / 4.0;
                        let nepers = f64::from(curve) * 1000f64.ln();
                        let gone = if curve == 0.0 {
                            share
                        } else {
                            (-nepers * share).exp_m1() / (-nepers).exp_m1()
                        };
                        let gone_here = 1.0 - f64::from(env.level() / highest);
                        let off = (gone_here - gone).abs();
                        assert!(off < 1e-3, "{name}, {highest}, {curve}, {share}: {off}");
                    }
                }
            }
        }
    }

    #[test]
    fn decays_to_sustain_and_holds() {
        let p = EnvParams {
            attack_s: 0.0,
            decay_s: 0.05,
            sustain: 0.3,
            release_s: 0.1,
        };
        let r = EnvRates::new(&p, SR);
        let mut e = Env::default();
        e.gate_on(&r);
        let v = run(&mut e, &r, (SR * 0.2) as usize);
        assert!((v - 0.3).abs() < 1e-3, "sustain level: {v}");
    }

    #[test]
    fn release_goes_idle_within_release_time() {
        let p = EnvParams {
            attack_s: 0.0,
            decay_s: 0.01,
            sustain: 1.0,
            release_s: 0.1,
        };
        let r = EnvRates::new(&p, SR);
        let mut e = Env::default();
        e.gate_on(&r);
        run(&mut e, &r, 100);
        e.gate_off(&r);
        // -60 dB in the release time, -80 dB (idle) a bit later.
        run(&mut e, &r, (SR * 0.15) as usize);
        assert!(e.is_idle());
        assert_eq!(e.level(), 0.0);
    }

    #[test]
    fn zero_times_do_not_divide_by_zero() {
        let p = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 0.0,
            release_s: 0.0,
        };
        let r = EnvRates::new(&p, SR);
        let mut e = Env::default();
        e.gate_on(&r);
        let v = run(&mut e, &r, 4);
        assert!(v.is_finite());
        e.gate_off(&r);
        run(&mut e, &r, 4);
        assert!(e.is_idle());
    }

    #[test]
    fn going_on_by_many_samples_is_like_one_after_the_other() {
        let p = EnvParams {
            attack_s: 0.01,
            decay_s: 0.05,
            sustain: 0.3,
            release_s: 0.02,
        };
        let r = EnvRates::new(&p, SR);
        for step in [1, 16, 100, 700] {
            let (mut single, mut many) = (Env::default(), Env::default());
            single.gate_on(&r);
            many.gate_on(&r);
            for n in 0..10_000 / step {
                if n == 4000 / step {
                    single.gate_off(&r);
                    many.gate_off(&r);
                }
                run(&mut single, &r, step);
                many.advance(&r, step);
                let apart = (single.level() - many.level()).abs();
                assert!(apart < 3e-3, "{step}, {n}: {apart}");
            }
            assert!(many.is_idle());
            assert_eq!(many.level(), 0.0);
        }
        // As long as a note may be held.
        let mut held = Env::default();
        held.gate_on(&r);
        held.advance(&r, usize::MAX);
        assert_eq!(held.level(), 0.3);
    }

    /// 100 ms for each segment, and every level apart from the others.
    const EVEN: EnvParams = EnvParams {
        attack_s: 0.1,
        decay_s: 0.1,
        sustain: 0.5,
        release_s: 0.1,
    };
    const MS: usize = 48;

    fn straight() -> EnvShape {
        EnvShape {
            initial: 0.2,
            peak: 0.9,
            end: 0.3,
            attack_curve: 0.0,
            decay_curve: 0.0,
            release_curve: 0.0,
            ..EnvShape::default()
        }
    }

    /// The level after every millisecond: the key held for `held_ms`, then let go.
    fn levels(shape: &EnvShape, times: f32, held_ms: usize, ms: usize) -> Vec<f32> {
        let r = EnvRates::shaped(&EVEN, shape, SR, times);
        let mut e = Env::default();
        e.gate_on(&r);
        let mut levels = vec![e.level()];
        for n in 1..=ms {
            if n == held_ms + 1 {
                e.gate_off(&r);
            }
            levels.push(run(&mut e, &r, MS));
        }
        levels
    }

    #[track_caller]
    fn assert_near(level: f32, expected: f32, what: &str) {
        assert!(
            (level - expected).abs() < 2e-3,
            "{what}: {level}, not {expected}"
        );
    }

    // Criterion 1
    #[test]
    fn straight_segments_go_from_level_to_level_on_a_line() {
        let levels = levels(&straight(), 1.0, 300, 450);
        let along = |from: f32, to: f32, share: f32| from + (to - from) * share;
        for ms in 0..=100 {
            let share = ms as f32 / 100.0;
            assert_near(levels[ms], along(0.2, 0.9, share), "attack");
            assert_near(levels[100 + ms], along(0.9, 0.5, share), "decay");
            assert_near(levels[300 + ms], along(0.5, 0.3, share), "release");
        }
        assert_near(levels[250], 0.5, "sustain");
        // The end level holds.
        assert_near(levels[450], 0.3, "end");
    }

    // Criterion 1
    #[test]
    fn a_curve_bends_the_way_and_still_takes_the_time() {
        for (curve, above) in [
            (0.5, true),
            (-0.5, false),
            (1.0 - 1e-6, true),
            (-1.0, false),
        ] {
            let shape = EnvShape {
                attack_curve: curve,
                decay_curve: curve,
                release_curve: curve,
                ..straight()
            };
            let levels = levels(&shape, 1.0, 300, 450);
            // Early curves go most of the way first, late ones last, both ways.
            let early = |level: f32, line: f32, up: bool| (level > line) == up;
            assert!(early(levels[50], 0.55, true) == above, "{curve}: attack");
            assert!(early(levels[150], 0.7, false) == above, "{curve}: decay");
            assert!(early(levels[350], 0.4, false) == above, "{curve}: release");
            assert_near(levels[100], 0.9, "peak");
            assert_near(levels[201], 0.5, "sustain");
            assert_near(levels[401], 0.3, "end");
        }
        // Further out bends more.
        let half = levels(
            &EnvShape {
                attack_curve: 0.5,
                ..straight()
            },
            1.0,
            300,
            60,
        );
        let full = levels(
            &EnvShape {
                attack_curve: 0.9,
                ..straight()
            },
            1.0,
            300,
            60,
        );
        assert!(full[50] > half[50] && half[50] > 0.55);
    }

    // Criterion 3
    #[test]
    fn times_scale_every_segment() {
        let as_set = levels(&straight(), 1.0, 300, 450);
        let half = levels(&straight(), 0.5, 150, 225);
        let twice = levels(&straight(), 2.0, 600, 900);
        for ms in 0..225 {
            assert_near(half[ms], as_set[2 * ms], "half");
            assert_near(twice[2 * ms], as_set[ms], "twice");
        }
    }

    // Criterion 3
    #[test]
    fn velocity_and_key_scale_the_times_both_ways() {
        let by = |velocity: f32, key: f32| EnvShape {
            time_by_velocity: velocity,
            time_by_key: key,
            ..EnvShape::default()
        };
        let close = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a}, not {b}");
        close(by(1.0, 0.0).time_factor(1.0, 60), 0.5);
        close(by(1.0, 0.0).time_factor(0.0, 60), 2.0);
        close(by(-1.0, 0.0).time_factor(1.0, 60), 2.0);
        close(by(0.5, 0.0).time_factor(0.5, 60), 1.0);
        close(by(0.0, 1.0).time_factor(1.0, 72), 0.5);
        close(by(0.0, 1.0).time_factor(1.0, 36), 4.0);
        close(by(0.0, -1.0).time_factor(1.0, 72), 2.0);
        close(by(1.0, 1.0).time_factor(1.0, 72), 0.25);
        // As set, whatever the note.
        assert_eq!(by(0.0, 0.0).time_factor(0.3, 100), 1.0);
        assert_eq!(by(f32::NAN, 0.0).time_factor(0.3, 100), 1.0);
    }

    // Criterion 2
    #[test]
    fn a_free_loop_repeats_attack_and_decay_while_the_key_is_held() {
        let shape = EnvShape {
            looping: Looping::Free,
            ..straight()
        };
        let levels = levels(&shape, 1.0, 650, 800);
        assert_near(levels[100], 0.9, "peak");
        assert_near(levels[200], 0.5, "sustain");
        // Again from the sustain, not from the initial level, with the attack's slope: 0.4 of
        // the 0.7 that take 100 ms, and the decay's 100 ms.
        let cycle = 100.0 * 0.4 / 0.7 + 100.0;
        let expected = [200.0, 200.0 + cycle, 200.0 + 2.0 * cycle];
        let restarts = restarts(&levels);
        assert_eq!(restarts.len(), expected.len(), "{restarts:?}");
        for (ms, expected) in restarts.iter().zip(expected) {
            assert!((*ms as f64 - expected - 1.0).abs() <= 1.0, "{restarts:?}");
        }
        for start in &restarts {
            assert_near(levels[start - 1], 0.5, "between");
        }
        // Let go in a decay, it goes to the end level.
        assert_near(levels[800], 0.3, "end");
        assert!(levels[750] < levels[700]);
    }

    /// The level after every millisecond while the song goes at `tempo` from `beats`.
    fn song_levels(shape: &EnvShape, tempo: f64, beats: f64, ms: usize) -> Vec<f32> {
        let r = EnvRates::shaped(&EVEN, shape, SR, 1.0);
        let mut e = Env::default();
        e.gate_on(&r);
        let per_sample = tempo / 60.0 / f64::from(SR);
        let mut levels = vec![e.level()];
        for n in 0..ms {
            e.keep_time(&r, beats + (n * MS) as f64 * per_sample, per_sample);
            levels.push(run(&mut e, &r, MS));
        }
        levels
    }

    /// The milliseconds at which an attack starts again: where the level goes up again.
    fn restarts(levels: &[f32]) -> Vec<usize> {
        let starts = |n: &usize| levels[n - 1] <= levels[n - 2] && levels[*n] > levels[n - 1];
        (2..levels.len()).filter(starts).collect()
    }

    // Criterion 2
    #[test]
    fn a_beat_loop_starts_again_every_so_many_beats_from_the_note() {
        let shape = EnvShape {
            looping: Looping::Beats(1.5),
            ..straight()
        };
        // 1.5 beats at 120 beats a minute are 750 ms, wherever the song is.
        for beats in [0.0, 0.3, 7.9] {
            let levels = song_levels(&shape, 120.0, beats, 3000);
            assert_eq!(restarts(&levels), [751, 1501, 2251], "{beats}");
        }
        let faster = song_levels(&shape, 180.0, 0.0, 1100);
        assert_eq!(restarts(&faster), [501, 1001]);
    }

    // Criterion 2
    #[test]
    fn a_synced_loop_starts_again_on_the_steps_of_the_song() {
        let shape = EnvShape {
            looping: Looping::Synced(1.0),
            ..straight()
        };
        // From 0.25 beats past a step at 120 beats a minute, the next is 375 ms away.
        let levels = song_levels(&shape, 120.0, 4.25, 1500);
        assert_eq!(restarts(&levels), [376, 876, 1376]);
    }

    // Criterion 2
    #[test]
    fn a_one_shot_runs_through_whether_the_key_is_held_or_not() {
        let shape = EnvShape {
            looping: Looping::OneShot,
            ..straight()
        };
        for held_ms in [20, 150, 1000] {
            let levels = levels(&shape, 1.0, held_ms, 400);
            assert_near(levels[100], 0.9, "peak");
            assert_near(levels[200], 0.5, "decay");
            assert_near(levels[250], 0.4, "release");
            assert_near(levels[300], 0.3, "end");
        }
    }

    #[test]
    fn a_key_let_go_ends_any_loop() {
        for looping in [Looping::Free, Looping::Beats(0.25), Looping::OneShot] {
            let shape = EnvShape {
                looping,
                end: 0.0,
                ..straight()
            };
            let r = EnvRates::shaped(&EVEN, &shape, SR, 1.0);
            let mut e = Env::default();
            e.gate_on(&r);
            e.keep_time(&r, 0.0, 1e-4);
            run(&mut e, &r, 3000);
            e.gate_off(&r);
            run(&mut e, &r, 30_000);
            assert!(e.is_idle(), "{looping:?}");
        }
        // A one shot turned off after the key went up.
        let one_shot = EnvShape {
            looping: Looping::OneShot,
            ..EnvShape::default()
        };
        let r = EnvRates::shaped(&EVEN, &one_shot, SR, 1.0);
        let mut e = Env::default();
        e.gate_on(&r);
        e.gate_off(&r);
        let off = EnvRates::shaped(&EVEN, &EnvShape::default(), SR, 1.0);
        run(&mut e, &off, 48_000);
        assert!(e.is_idle());
    }

    #[test]
    fn shapes_and_loops_go_on_by_many_samples_as_one_after_the_other() {
        let shapes = [
            straight(),
            EnvShape {
                attack_curve: 0.6,
                decay_curve: -0.7,
                release_curve: -1.0,
                ..straight()
            },
            EnvShape {
                looping: Looping::Free,
                attack_curve: -0.3,
                ..straight()
            },
            EnvShape {
                looping: Looping::Beats(0.3),
                ..straight()
            },
            EnvShape {
                looping: Looping::Synced(0.25),
                decay_curve: 0.4,
                ..straight()
            },
            EnvShape {
                looping: Looping::OneShot,
                ..straight()
            },
        ];
        let per_sample = 130.0 / 60.0 / f64::from(SR);
        for shape in shapes {
            let r = EnvRates::shaped(&EVEN, &shape, SR, 1.0);
            for step in [16, 100, 700] {
                let (mut single, mut many) = (Env::default(), Env::default());
                single.gate_on(&r);
                many.gate_on(&r);
                for n in 0..40_000 / step {
                    let beats = 1.1 + (n * step) as f64 * per_sample;
                    single.keep_time(&r, beats, per_sample);
                    many.keep_time(&r, beats, per_sample);
                    if n == 30_000 / step {
                        single.gate_off(&r);
                        many.gate_off(&r);
                    }
                    run(&mut single, &r, step);
                    many.advance(&r, step);
                    let apart = (single.level() - many.level()).abs();
                    assert!(apart < 3e-3, "{shape:?}, {step}, {n}: {apart}");
                }
            }
        }
    }

    // Criterion 4
    #[test]
    fn changes_while_a_note_sounds_make_no_jump() {
        let slow = EnvParams {
            attack_s: 1.0,
            decay_s: 1.0,
            sustain: 0.5,
            release_s: 1.0,
        };
        let shape = straight();
        let changed = [
            EnvShape { peak: 0.0, ..shape },
            EnvShape { end: 1.0, ..shape },
            EnvShape {
                initial: 1.0,
                ..shape
            },
            EnvShape {
                attack_curve: -1.0,
                decay_curve: 1.0,
                release_curve: 0.7,
                ..shape
            },
            EnvShape {
                looping: Looping::Free,
                ..shape
            },
            EnvShape {
                looping: Looping::Beats(0.1),
                ..shape
            },
            EnvShape {
                looping: Looping::OneShot,
                ..shape
            },
        ];
        // From a sustain at 0.5 to 1 and back, and the times of a segment.
        let sustains = [
            EnvParams {
                sustain: 1.0,
                ..slow
            },
            EnvParams {
                attack_s: 0.0,
                decay_s: 0.0,
                release_s: 0.0,
                ..slow
            },
        ];
        // A segment moves no more than this with each sample, and a change no more than the
        // most that 2 ms take from one end to the other.
        let largest = 1.0 / (0.002 * SR);
        for at in [100, 1500, 2500, 3500] {
            let before = EnvRates::shaped(&slow, &shape, SR, 1.0);
            let afters = changed
                .iter()
                .map(|other| EnvRates::shaped(&slow, other, SR, 1.0));
            let afters = afters.chain(
                sustains
                    .iter()
                    .map(|p| EnvRates::shaped(p, &shape, SR, 1.0)),
            );
            for (n, after) in afters.enumerate() {
                for (from, to) in [(before, after), (after, before)] {
                    let mut e = Env::default();
                    e.gate_on(&from);
                    e.keep_time(&from, 0.0, 1e-4);
                    let mut last = run(&mut e, &from, at * MS);
                    if at > 3000 {
                        e.gate_off(&from);
                    }
                    e.keep_time(&to, 0.0, 1e-4);
                    for _ in 0..9600 {
                        let level = e.next(&to);
                        let step = (level - last).abs();
                        // Times of nothing jump, as they are asked to.
                        let asked = n == changed.len() + 1;
                        assert!(asked || step <= largest, "{at} ms, change {n}: {step}");
                        last = level;
                    }
                }
            }
        }
    }
}
