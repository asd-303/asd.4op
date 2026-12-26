//! What of a sound reaches the output: which operators and wires, and which sources, by the same
//! algorithms, [`Target`]s and reaches that the voices play with.

use crate::matrix::limited;
use crate::modulation::OWN_RATIO;
use crate::reach::Mover;
use crate::{Algorithm, LfoRate, MatrixSource, NUM_OPS, Patch, Shape, Target, algorithm};

/// Why a source moves its target and nothing is heard of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// The part of the sound that has the target is off.
    Off,
    /// That part is on, but silent or leading nowhere.
    Unheard,
    /// The target is as far as it goes, whatever the other sources do.
    AtLimit,
    /// Not enough for the next whole ratio.
    TooLittle,
    /// A note alone has nothing to detune or to place.
    OneVoice,
    /// A fixed frequency has no ratio.
    Fixed,
    /// The song sets the rate.
    Synced,
    /// Noise has no pitch and no phase.
    Noise,
}

impl Obstacle {
    pub const ALL: [Obstacle; 8] = [
        Obstacle::Off,
        Obstacle::Unheard,
        Obstacle::AtLimit,
        Obstacle::TooLittle,
        Obstacle::OneVoice,
        Obstacle::Fixed,
        Obstacle::Synced,
        Obstacle::Noise,
    ];

    /// As the screen says it after the target's name.
    pub fn name(self) -> &'static str {
        match self {
            Obstacle::Off => "off",
            Obstacle::Unheard => "not heard",
            Obstacle::AtLimit => "at its limit",
            Obstacle::TooLittle => "too little",
            Obstacle::OneVoice => "one voice",
            Obstacle::Fixed => "fixed",
            Obstacle::Synced => "in sync",
            Obstacle::Noise => "noise",
        }
    }
}

/// How far a target is moved, at the least and at the most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Span {
    low: f32,
    high: f32,
}

impl Span {
    /// Around all of these.
    fn around(values: &[f32]) -> Self {
        Self {
            low: values.iter().copied().fold(f32::INFINITY, f32::min),
            high: values.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            low: self.low + other.low,
            high: self.high + other.high,
        }
    }
}

/// What can be heard of a patch. An operator whose level is 0 counts if a source can raise it.
pub struct Heard<'a> {
    patch: &'a Patch,
    algorithm: &'static Algorithm,
    operators: [bool; NUM_OPS],
    /// The operators that restart one that is heard. Of them the frequency is heard in that one,
    /// whatever their own level is.
    leaders: [bool; NUM_OPS],
}

impl<'a> Heard<'a> {
    pub fn of(patch: &'a Patch) -> Self {
        let mut heard = Self {
            patch,
            algorithm: algorithm(patch.algorithm),
            operators: [false; NUM_OPS],
            leaders: [false; NUM_OPS],
        };
        // Operators only modulate those before them, which are known by then.
        for x in 0..NUM_OPS {
            heard.operators[x] = heard.sounds(x) && heard.leads(x);
        }
        for (follower, leader) in patch.leaders().into_iter().enumerate() {
            if let Some(leader) = leader {
                heard.leaders[leader] |= heard.operators[follower];
            }
        }
        heard
    }

    /// Whether an operator is heard, by itself, in what it modulates or in what it restarts.
    pub fn operator(&self, x: usize) -> bool {
        self.operators[x] || self.leaders[x]
    }

    /// Whether an operator reaches the output by itself.
    pub fn carrier(&self, x: usize) -> bool {
        self.operators[x] && self.algorithm.carriers & (1 << x) != 0
    }

    /// Whether anything is heard of one operator modulating another.
    pub fn wire(&self, from: usize, to: usize) -> bool {
        self.sounds(from) && self.is_open(from, to)
    }

    /// Whether an operator has feedback, and whether that is heard.
    pub fn feedback(&self, x: usize) -> Option<bool> {
        let up = self.span(Target::Feedback, |_| true).high;
        let most = Target::Feedback.moved(self.patch.ops[x].feedback, up);
        (most > 0.0).then(|| self.operators[x] && self.has_phase(x))
    }

    /// Whether anything is heard of a source in the target it is set to.
    pub fn moves(&self, mover: Mover) -> bool {
        let span = match mover {
            Mover::Lfo | Mover::LfoSecond => self.lfo_span(&|other| other == mover),
            Mover::Matrix(..) => Span::around(&[0.0, mover.route(self.patch).amount]),
        };
        let leads = mover.moved_target(self.patch) != Target::None;
        leads && span != Span::default() && self.obstacle(mover).is_none()
    }

    /// What keeps a source from being heard, unless that is its own amount or switch. `None` too
    /// for a source without a target.
    pub fn obstacle(&self, mover: Mover) -> Option<Obstacle> {
        let target = mover.route(self.patch).target;
        let own = matches!(target, Target::LfoRate | Target::LfoAmount);
        if own && mover.has_source_of(Mover::Lfo) {
            // It does not move itself.
            return Some(Obstacle::Unheard);
        }
        self.obstacle_at(target)
            .or_else(|| self.limit(mover, target))
    }

    /// Whether an operator is on and can be above level 0.
    fn sounds(&self, x: usize) -> bool {
        let level = LEVELS[x];
        let up = self.span(level, |_| true).high;
        self.patch.ops[x].on && level.moved(self.level(x), up) > 0.0
    }

    /// Whether an operator would be heard if it sounded.
    fn leads(&self, x: usize) -> bool {
        self.algorithm.carriers & (1 << x) != 0 || (0..x).any(|to| self.is_open(x, to))
    }

    /// Whether there is a wire that something can be heard of.
    fn is_open(&self, from: usize, to: usize) -> bool {
        self.algorithm.mods[to] & (1 << from) != 0 && self.operators[to] && self.has_phase(to)
    }

    fn has_phase(&self, x: usize) -> bool {
        self.patch.ops[x].wave.shape != Shape::Noise
    }

    fn level(&self, x: usize) -> f32 {
        self.patch.ops[x].level.clamp(0.0, 1.0)
    }

    /// What of the sound, apart from the value of the target, keeps its movement from being heard.
    fn obstacle_at(&self, target: Target) -> Option<Obstacle> {
        let when = |is: bool, obstacle| is.then_some(obstacle);
        let patch = self.patch;
        let silent = when(!self.operators.contains(&true), Obstacle::Unheard);
        match target {
            Target::None => None,
            Target::Pitch | Target::PitchA | Target::PitchB | Target::PitchC | Target::PitchD => {
                self.no_pitch(target)
            }
            Target::RatioA | Target::RatioB | Target::RatioC | Target::RatioD => {
                let x = operator_of(target)?;
                let fixed = when(patch.ops[x].fixed, Obstacle::Fixed);
                self.no_pitch(target).or(fixed)
            }
            Target::LevelA | Target::LevelB | Target::LevelC | Target::LevelD => {
                let x = operator_of(target)?;
                let off = when(!patch.ops[x].on, Obstacle::Off);
                off.or(when(!self.leads(x), Obstacle::Unheard))
            }
            // Feedback, too, goes nowhere in noise.
            Target::Feedback => self.no_pitch(Target::Pitch),
            Target::FmDepth => {
                let mut wires =
                    (0..NUM_OPS).flat_map(|to| (0..NUM_OPS).map(move |from| (from, to)));
                when(
                    !wires.any(|(from, to)| self.wire(from, to)),
                    Obstacle::Unheard,
                )
            }
            // The filter need not be on for it.
            Target::Volume | Target::Saturation => silent,
            Target::FilterFrequency | Target::Resonance => {
                when(!patch.filter.on, Obstacle::Off).or(silent)
            }
            Target::LfoRate => {
                let synced = matches!(patch.lfo.rate, LfoRate::Synced { .. });
                when(!patch.lfo.on, Obstacle::Off)
                    .or(when(synced, Obstacle::Synced))
                    .or(when(
                        !LFO.iter().any(|mover| self.moves(*mover)),
                        Obstacle::Unheard,
                    ))
            }
            // An amount of 0 is no obstacle to moving it.
            Target::LfoAmount => {
                let nowhere = Mover::Lfo.extremes(patch) == (0.0, 0.0)
                    || !LFO.iter().any(|mover| self.leads_somewhere(*mover));
                when(!patch.lfo.on, Obstacle::Off).or(when(nowhere, Obstacle::Unheard))
            }
            Target::PitchEnvelopeAmount => when(!patch.pitch_envelope.on, Obstacle::Off)
                .or_else(|| self.no_pitch(patch.pitch_envelope.target)),
            Target::UnisonDetune | Target::UnisonWidth => {
                let alone = when(patch.global.unison.copies() < 2, Obstacle::OneVoice);
                alone.or(if target == Target::UnisonDetune {
                    self.no_pitch(Target::Pitch)
                } else {
                    silent
                })
            }
        }
    }

    /// Why nothing is heard of moving a pitch: that of one operator, or of all.
    fn no_pitch(&self, target: Target) -> Option<Obstacle> {
        let one = operator_of(target);
        let own = |x: usize| one.is_none_or(|one| one == x);
        if one.is_some_and(|x| !self.patch.ops[x].on) {
            return Some(Obstacle::Off);
        }
        if one.is_some_and(|x| self.leaders[x]) {
            return None;
        }
        let mut heard = (0..NUM_OPS).filter(|x| own(*x) && self.operators[*x]);
        if heard.clone().next().is_none() {
            return Some(Obstacle::Unheard);
        }
        (!heard.any(|x| self.has_phase(x))).then_some(Obstacle::Noise)
    }

    /// Whether something would be heard of a source at its target if it had an amount.
    fn leads_somewhere(&self, mover: Mover) -> bool {
        mover.route(self.patch).target != Target::None && self.obstacle(mover).is_none()
    }

    /// Whether the target stays where it is although the source moves it, wherever the other
    /// sources have led it.
    fn limit(&self, mover: Mover, target: Target) -> Option<Obstacle> {
        let others = self.span(target, |other| !other.has_source_of(mover));
        let own = match mover {
            Mover::Lfo | Mover::LfoSecond => {
                if self.lfo_span(&|route| route == mover) == Span::default() {
                    return None;
                }
                // Its other route goes with it, and may lead back.
                let there = |route: Mover| route.route(self.patch).target == target;
                let other = self.lfo_span(&|route| there(route) && route != mover);
                let both = self.lfo_span(&there);
                Span::around(&[other.low, other.high, both.low, both.high])
            }
            Mover::Matrix(source, route) => {
                let routes = self.patch.matrix.0[source as usize];
                let amount = limited(routes[route].amount, -1.0, 1.0);
                if amount == 0.0 {
                    return None;
                }
                // The source's other route goes with it, and may lead back.
                let other = self.amount(source, target) - amount;
                let (lowest, highest) = mover.extremes(self.patch);
                let ends = [lowest, highest].map(|way| [other * way, (other + amount) * way]);
                Span::around(ends.as_flattened())
            }
        };
        if own == Span::default() {
            return None;
        }
        let Span { low, high } = own.plus(others);
        let led = |value: f32, by: f32| self.patch.rules.moved(target, value, by);
        let stays = |from: f32, to: f32| {
            let mut values = self.values(target).into_iter();
            values.all(|value| led(value, from) == led(value, to))
        };
        if !stays(low, high) {
            return None;
        }
        // At the limit, more of the same leads no further.
        let ends =
            (low == 0.0 || stays(low, low - 1.0)) && (high == 0.0 || stays(high, high + 1.0));
        Some(if ends {
            Obstacle::AtLimit
        } else {
            Obstacle::TooLittle
        })
    }

    /// Where a target is before any source moves it, on the scale of [`Target::moved`]: more than
    /// one value for what the operators have each, or an envelope moves.
    fn values(&self, target: Target) -> Vec<f32> {
        let patch = self.patch;
        let unison = &patch.global.unison;
        match target {
            Target::None => Vec::new(),
            // Factors.
            Target::Pitch
            | Target::PitchA
            | Target::PitchB
            | Target::PitchC
            | Target::PitchD
            | Target::FmDepth => vec![1.0],
            Target::LevelA | Target::LevelB | Target::LevelC | Target::LevelD => {
                let ops = operator_of(target).map(|x| &patch.ops[x]);
                ops.map(|op| op.levels_of_notes().to_vec())
                    .unwrap_or_default()
            }
            Target::RatioA | Target::RatioB | Target::RatioC | Target::RatioD => {
                let ops = operator_of(target).map(|x| &patch.ops[x]);
                ops.map(|op| op.ratio / op.fine).into_iter().collect()
            }
            Target::Feedback => {
                let heard = (0..NUM_OPS).filter(|x| self.operators[*x] && self.has_phase(*x));
                heard.map(|x| patch.ops[x].feedback).collect()
            }
            Target::Volume => vec![patch.gain],
            Target::FilterFrequency => [0.0, 1.0].map(|level| patch.filter.hz_at(level)).to_vec(),
            Target::Resonance => vec![patch.filter.resonance],
            Target::Saturation => vec![patch.filter.saturation],
            Target::LfoRate => match patch.lfo.rate {
                LfoRate::Free { hz } => vec![hz],
                LfoRate::Synced { .. } => Vec::new(),
            },
            Target::LfoAmount => {
                let heard = LFO.iter().filter(|mover| self.leads_somewhere(**mover));
                heard.map(|mover| mover.route(patch).amount).collect()
            }
            Target::PitchEnvelopeAmount => vec![patch.pitch_envelope.amount],
            Target::UnisonDetune => vec![unison.detune],
            Target::UnisonWidth => vec![unison.width],
        }
    }

    /// How far a source of the matrix at 1 moves a target, with all of its routes together.
    fn amount(&self, source: MatrixSource, target: Target) -> f32 {
        let routes = self.patch.matrix.0[source as usize].iter();
        routes
            .filter(|route| route.target == target)
            .map(|route| limited(route.amount, -1.0, 1.0))
            .sum()
    }

    /// How far the LFO moves a target with those of its routes that count, and with what others do to
    /// their amounts.
    fn lfo_span(&self, counts: &dyn Fn(Mover) -> bool) -> Span {
        let Span { low, high } =
            self.span(Target::LfoAmount, |mover| !mover.has_source_of(Mover::Lfo));
        let (lowest, highest) = Mover::Lfo.extremes(self.patch);
        // What moves one amount moves the other by the same.
        let amounts = [low, high].map(|by| {
            let counting = LFO.into_iter().filter(|mover| counts(*mover));
            let amounts = counting.map(|mover| mover.route(self.patch).amount);
            amounts
                .map(|amount| Target::LfoAmount.moved(amount, by))
                .sum::<f32>()
        });
        let ends = amounts.map(|amount| [amount * lowest, amount * highest]);
        Span::around(ends.as_flattened())
    }

    /// How far the sources that count move a target together.
    fn span(&self, target: Target, counts: impl Fn(Mover) -> bool) -> Span {
        let mut span = Span::default();
        // The first route of a source stands for all of them.
        if target != Target::None && counts(Mover::Lfo) {
            span = self.lfo_span(&|mover| mover.moved_target(self.patch) == target);
        }
        for source in MatrixSource::ALL {
            let amount = self.amount(source, target);
            let mover = Mover::Matrix(source, 0);
            if amount != 0.0 && counts(mover) {
                let (lowest, highest) = mover.extremes(self.patch);
                span = span.plus(Span::around(&[amount * lowest, amount * highest]));
            }
        }
        span
    }
}

/// The LFO's routes.
const LFO: [Mover; 2] = [Mover::Lfo, Mover::LfoSecond];

const LEVELS: [Target; NUM_OPS] = [
    Target::LevelA,
    Target::LevelB,
    Target::LevelC,
    Target::LevelD,
];

/// The operator that a target is a part of, if it is one of a single operator.
fn operator_of(target: Target) -> Option<usize> {
    match target {
        Target::PitchA => Some(crate::OP_A),
        Target::PitchB => Some(crate::OP_B),
        Target::PitchC => Some(crate::OP_C),
        Target::PitchD => Some(crate::OP_D),
        _ => [LEVELS, OWN_RATIO]
            .iter()
            .find_map(|own| own.iter().position(|own| *own == target)),
    }
}
