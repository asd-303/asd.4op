//! How far sources move the parameters they are set to: on a parameter's own scale, and by the
//! [`Rules`] that the engine itself goes by.

use crate::params::{
    LFO_AMOUNT, LFO_AMOUNT_2, LFO_TARGET, LFO_TARGET_2, engine_value, matrix_amount, matrix_target,
    param, param_value,
};
use crate::{MatrixSource, Patch, ROUTES, Route, Rules, Target};

/// A source with its amount: one that the user can set to a target of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    /// The LFO on its first target.
    Lfo,
    /// The LFO on its second one.
    LfoSecond,
    /// A route of the modulation matrix, 0..[`ROUTES`].
    Matrix(MatrixSource, usize),
}

impl Mover {
    /// All of them, in the order of their pages.
    pub fn all() -> impl Iterator<Item = Mover> {
        let routes = MatrixSource::ALL
            .into_iter()
            .flat_map(|source| (0..ROUTES).map(move |route| Mover::Matrix(source, route)));
        [Mover::Lfo, Mover::LfoSecond].into_iter().chain(routes)
    }

    /// The source's name. The routes of one source share it.
    pub fn name(self) -> &'static str {
        match self {
            Mover::Lfo | Mover::LfoSecond => "lfo",
            Mover::Matrix(source, _) => source.name(),
        }
    }

    /// Which of its source's routes it is, from 1.
    pub fn number(self) -> usize {
        match self {
            Mover::Lfo => 1,
            Mover::LfoSecond => 2,
            Mover::Matrix(_, route) => route + 1,
        }
    }

    /// The id of the parameter that holds its target.
    pub fn target_param(self) -> usize {
        match self {
            Mover::Lfo => LFO_TARGET,
            Mover::LfoSecond => LFO_TARGET_2,
            Mover::Matrix(source, route) => matrix_target(source, route),
        }
    }

    /// The id of the parameter that holds its amount.
    pub fn amount_param(self) -> usize {
        match self {
            Mover::Lfo => LFO_AMOUNT,
            Mover::LfoSecond => LFO_AMOUNT_2,
            Mover::Matrix(source, route) => matrix_amount(source, route),
        }
    }

    /// The lowest and the highest value that the source takes, of -1..=1.
    pub fn extremes(self, patch: &Patch) -> (f32, f32) {
        match self {
            Mover::Lfo | Mover::LfoSecond => patch.lfo.extremes(),
            Mover::Matrix(source, _) => {
                if source.goes_both_ways() {
                    (-1.0, 1.0)
                } else {
                    (0.0, 1.0)
                }
            }
        }
    }

    /// Whether both are routes of the same source, so that they always move together.
    pub fn has_source_of(self, other: Mover) -> bool {
        match (self, other) {
            (Mover::Lfo | Mover::LfoSecond, Mover::Lfo | Mover::LfoSecond) => true,
            (Mover::Matrix(own, _), Mover::Matrix(others, _)) => own == others,
            _ => false,
        }
    }

    /// Its target, and by how much it moves that, as they are set.
    pub fn route(self, patch: &Patch) -> Route {
        match self {
            Mover::Lfo => patch.lfo.routes()[0],
            Mover::LfoSecond => patch.lfo.routes()[1],
            Mover::Matrix(source, route) => patch.matrix.0[source as usize][route],
        }
    }

    /// Where it leads now: nowhere while its source is off or set to a part of itself.
    pub(crate) fn moved_target(self, patch: &Patch) -> Target {
        let target = self.route(patch).target;
        match self {
            Mover::Lfo | Mover::LfoSecond => patch.lfo.moved(target),
            Mover::Matrix(..) => target,
        }
    }
}

/// Whether any source may move a target of this patch, however little.
pub(crate) fn may_move(target: Target, patch: &Patch) -> bool {
    let is_led = |target: Target| {
        Mover::all()
            .any(|mover| mover.moved_target(patch) == target && mover.route(patch).amount != 0.0)
    };
    // Another source may give the LFO an amount.
    let lfo = [Mover::Lfo, Mover::LfoSecond];
    let is_set = lfo.iter().any(|mover| mover.moved_target(patch) == target);
    is_led(target) || is_set && is_led(Target::LfoAmount)
}

/// The movers that are set to the parameter with an id, each with its amount, which may be 0.
pub fn movers(id: usize, patch: &Patch) -> impl Iterator<Item = (Mover, f32)> {
    let target = Target::of_param(id);
    Mover::all().filter_map(move |mover| {
        let leads_there = Some(mover.moved_target(patch)) == target;
        leads_there.then(|| (mover, mover.route(patch).amount))
    })
}

/// Where an offset moves a parameter from `value`, within the target's limits and the parameter's
/// range. 1 is a source at 100 %. Nothing moves a parameter that is not a target's.
pub fn moved(id: usize, value: f64, offset: f32, rules: Rules) -> f64 {
    let def = param(id);
    match Target::of_param(id) {
        // The way to the engine's value and back would round it.
        Some(target) if offset != 0.0 => {
            let led = rules.moved(target, engine_value(def.kind, value) as f32, offset);
            param_value(def.kind, led.into()).clamp(def.min, def.max)
        }
        _ => value,
    }
}

/// The offset that moves a parameter from `value` to another one, however large it is. 0 if
/// nothing moves the parameter.
pub fn offset_to(id: usize, value: f64, to: f64, rules: Rules) -> f64 {
    let kind = param(id).kind;
    Target::of_param(id).map_or(0.0, |target| {
        rules.offset_between(target, engine_value(kind, value), engine_value(kind, to))
    })
}

/// The lowest and the highest value that all movers together can lead a parameter to, or `None`
/// if none is set to it.
pub fn whole(id: usize, value: f64, patch: &Patch) -> Option<(f64, f64)> {
    let (mut down, mut up) = (0.0, 0.0);
    let mut add = |amount: f32, (lowest, highest): (f32, f32)| {
        let (one, other) = (amount * lowest, amount * highest);
        down += one.min(other);
        up += one.max(other);
    };
    let mut is_moved = false;
    let mut movers = movers(id, patch).peekable();
    while let Some((mover, mut amount)) = movers.next() {
        is_moved = true;
        // The routes of one source go up and down together, so their amounts add up first.
        while let Some((_, more)) = movers.next_if(|(next, _)| next.has_source_of(mover)) {
            amount += more;
        }
        add(amount, mover.extremes(patch));
    }
    let led = |offset| moved(id, value, offset, patch.rules);
    is_moved.then(|| (led(down), led(up)))
}
