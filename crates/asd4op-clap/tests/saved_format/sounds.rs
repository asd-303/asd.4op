//! Sounds, what they play, and whether they use all that a sound can be saved with.

use super::table::{Meaning, kinds, meaning};
use asd4op_clap::params::{
    FILTER_LADDER, FILTER_SATURATION_CURVE, Kind, LFO_RANDOM, OP_FM, OP_SYNC, PARAMS, Params,
    choices, position,
};
use asd4op_engine::wave::{MAX_PARTIALS, sine_levels};
use asd4op_engine::{
    DrawnWaves, Engine, Levels, NUM_ALGORITHMS, NUM_OPS, Phases, Rules, Target, Transport,
};
use std::sync::{Arc, Mutex};

const SR: f32 = 48_000.0;
const BLOCK: usize = 250;
/// How much of a block is kept of each side.
const KEPT: usize = 16;
/// What is kept of these blocks.
const HEARD: [usize; 13] = [0, 3, 5, 7, 11, 17, 25, 30, 38, 41, 47, 50, 58];

/// How much a sample has to change for something to be heard. Far above the rounding that sounds are
/// compared with, so that nothing which is heard can go wrong without a test that fails.
pub const HEARD_FROM: f32 = 1e-3;

/// A saved sound, in a form that can be changed.
#[derive(Clone)]
pub struct Sound {
    /// In the order of [`PARAMS`].
    pub values: Vec<f64>,
    pub drawn: [Levels; NUM_OPS],
    pub phases: [Phases; NUM_OPS],
    pub rules: Rules,
}

impl Sound {
    pub fn read(content: &[u8]) -> Self {
        let params = Params::default();
        params.load(content).unwrap();
        Self {
            values: PARAMS.iter().map(|def| params.get(def.id)).collect(),
            drawn: std::array::from_fn(|x| params.drawn_waves().levels(x)),
            phases: std::array::from_fn(|x| params.drawn_waves().phases(x)),
            rules: params.rules(),
        }
    }

    pub fn value(&self, id: usize) -> f64 {
        self.values[place(id)]
    }

    pub fn set(&mut self, id: usize, value: f64) {
        self.values[place(id)] = value;
    }

    fn waves(&self) -> Arc<DrawnWaves> {
        let waves = DrawnWaves::default();
        for (x, (levels, phases)) in self.drawn.iter().zip(&self.phases).enumerate() {
            waves.set_partials(x, levels, phases);
        }
        Arc::new(waves)
    }

    /// See [`Self::play`].
    pub fn performance(&self) -> Vec<f32> {
        let mut kept = Vec::new();
        self.play(&self.waves(), |samples| {
            kept.extend(samples);
            true
        });
        kept
    }

    /// Plays all that a player can do with it in a third of a second: notes that overlap and one that
    /// does not, the wheels and the pressure. Gives a few short stretches of that, as long as
    /// `goes_on` says so.
    fn play(&self, waves: &Arc<DrawnWaves>, mut goes_on: impl FnMut(&[f32]) -> bool) {
        let mut engine = Engine::with_drawn_waves(SR, Arc::clone(waves));
        engine.set_patch(&self.rules.patch(|id| self.value(id)));
        engine.set_transport(&Transport {
            tempo: Some(130.0),
            tempo_step: 0.0,
            beats: Some(2.0),
        });
        let (mut left, mut right) = ([0.0; BLOCK], [0.0; BLOCK]);
        for block in 0..=HEARD[HEARD.len() - 1] {
            match block {
                0 => engine.note_on(43, 0.8),
                2 => engine.bend(0.5),
                4 => engine.aftertouch(0.6),
                6 => engine.mod_wheel(0.7),
                8 => engine.note_on(67, 0.5),
                14 => engine.note_on(55, 1.0),
                20 => engine.note_off(43),
                28 => engine.release_all(),
                40 => engine.note_on(50, 0.7),
                48 => engine.note_off(50),
                _ => {}
            }
            engine.render_stereo(&mut left, &mut right);
            if HEARD.contains(&block) {
                let sides = [&left[BLOCK - KEPT..], &right[BLOCK - KEPT..]].concat();
                if !goes_on(&sides) {
                    return;
                }
            }
        }
    }
}

fn place(id: usize) -> usize {
    position(PARAMS, id).unwrap()
}

/// Something that a sound can be saved with, and that one of the sounds has to use.
#[derive(Clone, Debug, PartialEq)]
pub enum Need {
    /// A parameter away from its default.
    Parameter(usize),
    /// One of these parameters at this value.
    Value(Vec<usize>, f64),
    DrawnWave(usize),
    /// Phases of a drawn wave's partials.
    Phases(usize),
    Rules(u32),
}

impl Need {
    pub fn name(&self) -> String {
        let name = |id: usize| PARAMS[place(id)].name;
        match self {
            Need::Parameter(id) => format!("{} away from its default", name(*id)),
            Need::Value(ids, value) => {
                let shown_as = PARAMS[place(ids[0])].shown_as;
                let text = Rules::NEWEST.format_value(shown_as, *value);
                format!("{} at {value}, which is {text}", name(ids[0]))
            }
            Need::DrawnWave(x) => format!("a drawn wave of operator {}", ["A", "B", "C", "D"][*x]),
            Need::Phases(x) => {
                format!(
                    "phases in the drawn wave of operator {}",
                    ["A", "B", "C", "D"][*x]
                )
            }
            Need::Rules(number) => format!("the rules {number}"),
        }
    }

    /// The sound with something else in place of what is needed, if the sound has it: once for each
    /// place where it has it.
    fn without(&self, sound: &Sound) -> Vec<Sound> {
        let with = |change: &dyn Fn(&mut Sound)| {
            let mut other = sound.clone();
            change(&mut other);
            other
        };
        match self {
            Need::Parameter(id) => {
                let default = PARAMS[place(*id)].default;
                let is_away = sound.value(*id) != f64::from(default as f32);
                let back = is_away.then(|| with(&|other| other.set(*id, default)));
                back.into_iter().collect()
            }
            Need::Value(ids, value) => {
                let there = ids.iter().filter(|id| sound.value(**id) == *value);
                let without = there.map(|id| {
                    let def = &PARAMS[place(*id)];
                    let next = if *value == def.default {
                        value + 1.0
                    } else {
                        def.default
                    };
                    let next = if next > def.max { def.min } else { next };
                    with(&|other| other.set(*id, next))
                });
                without.collect()
            }
            Need::DrawnWave(x) => {
                let is_drawn = sound.drawn[*x] != sine_levels();
                let sine = is_drawn.then(|| with(&|other| other.drawn[*x] = sine_levels()));
                sine.into_iter().collect()
            }
            Need::Phases(x) => {
                const NONE: Phases = [0.0; MAX_PARTIALS];
                let has_some = sound.phases[*x] != NONE;
                let without = has_some.then(|| with(&|other| other.phases[*x] = NONE));
                without.into_iter().collect()
            }
            Need::Rules(number) => {
                let has_them = sound.rules.number() == *number;
                let next = if *number == 0 { 1 } else { number - 1 };
                let others =
                    has_them.then(|| with(&|other| other.rules = Rules::from_number(next)));
                others.into_iter().collect()
            }
        }
    }

    /// Nothing can be heard of it: an operator's Sync that has no other operator to go by, or the FM of
    /// one that modulates none.
    fn is_silent(&self) -> bool {
        matches!(self, Need::Parameter(id) if choices(*id).is_some_and(|all| all.len() == 1))
    }
}

/// A sound with what it plays, to try what is heard of it.
pub struct Played {
    pub sound: Sound,
    waves: Arc<DrawnWaves>,
    performance: Vec<f32>,
}

impl Played {
    pub fn new(sound: Sound) -> Self {
        Self {
            waves: sound.waves(),
            performance: sound.performance(),
            sound,
        }
    }

    pub fn uses(&self, need: &Need, heard_from: f32) -> bool {
        let without = need.without(&self.sound);
        if need.is_silent() {
            return !without.is_empty();
        }
        without.iter().any(|other| {
            let is_drawn_alike = other.drawn == self.sound.drawn;
            let waves = if is_drawn_alike && other.phases == self.sound.phases {
                Arc::clone(&self.waves)
            } else {
                other.waves()
            };
            self.differs(other, &waves, heard_from)
        })
    }

    fn differs(&self, other: &Sound, waves: &Arc<DrawnWaves>, heard_from: f32) -> bool {
        let mut before = self.performance.iter();
        let mut differs = false;
        other.play(waves, |samples| {
            let mut pairs = samples.iter().zip(&mut before);
            differs = pairs.any(|(a, b)| (a - b).abs() >= heard_from);
            !differs
        });
        differs
    }

    pub fn performance(&self) -> &[f32] {
        &self.performance
    }
}

/// All that a sound can be saved with.
pub fn needs() -> Vec<Need> {
    let mut needs: Vec<Need> = PARAMS.iter().map(|def| Need::Parameter(def.id)).collect();
    for (kind, first) in kinds() {
        let ids = PARAMS
            .iter()
            .filter(|def| def.kind == kind)
            .map(|def| def.id);
        let ids: Vec<usize> = ids.collect();
        let numbers: Vec<f64> = match kind {
            Kind::Target => {
                let targets = Target::working().filter(|target| *target != Target::None);
                targets.map(|target| target.number().into()).collect()
            }
            Kind::Algorithm => (1..=NUM_ALGORITHMS).map(|number| number as f64).collect(),
            // Which numbers mean something is another for each of them.
            Kind::Sync | Kind::Fm | Kind::Ladder | Kind::SaturationCurve => Vec::new(),
            // The table has how long each of them is.
            Kind::NoteLength => Vec::new(),
            Kind::Multiplier | Kind::Partials => numbers_of(first.min, first.max),
            _ if matches!(meaning(kind), Meaning::List(_)) => numbers_of(first.min, first.max),
            _ => Vec::new(),
        };
        needs.extend(
            numbers
                .into_iter()
                .map(|number| Need::Value(ids.clone(), number)),
        );
    }
    let of_others = [LFO_RANDOM, FILTER_LADDER, FILTER_SATURATION_CURVE];
    for id in OP_SYNC.into_iter().chain(OP_FM).chain(of_others) {
        // 0 is off, but for a curve.
        let others = choices(id)
            .unwrap()
            .iter()
            .filter(|number| **number != 0.0 || id == FILTER_SATURATION_CURVE);
        needs.extend(others.map(|number| Need::Value(vec![id], *number)));
    }
    needs.extend((0..NUM_OPS).map(Need::DrawnWave));
    needs.extend((0..NUM_OPS).map(Need::Phases));
    needs.extend((0..=Rules::NEWEST.number()).map(Need::Rules));
    needs
}

fn numbers_of(first: f64, last: f64) -> Vec<f64> {
    (first as u32..=last as u32).map(f64::from).collect()
}

/// Those that no sound uses.
pub fn unused(mut needs: Vec<Need>, sounds: &[Played]) -> Vec<Need> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let (left, unused) = (Mutex::new(needs.iter()), Mutex::new(Vec::new()));
    let next = || left.lock().unwrap().next();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(need) = next() {
                    if !sounds.iter().any(|sound| sound.uses(need, HEARD_FROM)) {
                        unused.lock().unwrap().push(need.clone());
                    }
                }
            });
        }
    });
    let unused = unused.into_inner().unwrap();
    needs.retain(|need| unused.contains(need));
    needs
}
