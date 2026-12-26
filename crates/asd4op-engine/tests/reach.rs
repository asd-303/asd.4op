//! How far sources move parameters: the reach that the screen shows is the one that sounds.

use asd4op_engine::params::{
    FILTER_FREQUENCY, FILTER_ON, FILTER_RESONANCE, FILTER_SATURATION, GAIN, Kind, LFO_AMOUNT,
    LFO_AMOUNT_2, LFO_ON, LFO_PHASE, LFO_RATE, LFO_SHAPE, LFO_STEP_BASE, LFO_STEP_COUNT,
    LFO_STEPS_ON, LFO_TARGET, OP_BASE, OP_FEEDBACK, PARAMS, PITCH_AMOUNT, PITCH_SUSTAIN,
    UNISON_DETUNE, UNISON_VOICES, UNISON_WIDTH, matrix_amount, matrix_target, param, patch,
};
use asd4op_engine::reach::{self, Mover};
use asd4op_engine::{Engine, LfoShape, MatrixSource, Patch, Rules, Target};
use std::collections::BTreeMap;

const SR: f32 = 48_000.0;

/// The parameters' values by their ids.
#[derive(Clone)]
struct Sound(BTreeMap<usize, f64>, Rules);

impl Sound {
    /// Everything that can be moved is heard here, whichever way it goes.
    fn new() -> Self {
        Self::by(Rules::NEWEST)
    }

    fn by(rules: Rules) -> Self {
        let values = PARAMS.iter().map(|def| (def.id, def.default));
        let mut sound = Self(values.collect(), rules);
        for base in OP_BASE {
            sound.set(base + 2, 0.5);
            // At once open, and held open.
            sound.set(base + 3, 0.0);
            sound.set(base + 5, 1.0);
        }
        for id in OP_FEEDBACK {
            sound.set(id, 0.2);
        }
        sound.set(FILTER_ON, 1.0);
        sound.set(FILTER_RESONANCE, 0.3);
        sound.set(UNISON_VOICES, 2.0);
        sound.set(PITCH_AMOUNT, 12.0);
        sound.set(PITCH_SUSTAIN, 5.0);
        // Moves something that no parameter of the screen stands for.
        sound.set(LFO_TARGET, Target::FmDepth.number().into());
        sound.set(LFO_AMOUNT, 0.4);
        sound
    }

    /// To move the knob of a parameter in. The copies of a note start where their ratios at rest
    /// lead them, so with them a moved ratio does not sound quite like one that is set.
    fn for_knob(id: usize, rules: Rules) -> Self {
        let mut sound = Self::by(rules);
        if param(id).kind == Kind::Coarse {
            sound.set(UNISON_VOICES, 1.0);
        }
        sound
    }

    fn set(&mut self, id: usize, value: f64) {
        self.0.insert(id, value);
    }

    fn with(&self, ids: &[usize], value: f64) -> Self {
        let mut sound = self.clone();
        ids.iter().for_each(|id| sound.set(*id, value));
        sound
    }

    /// With the modulation wheel on a target.
    fn with_wheel(&self, target: Target, amount: f64) -> Self {
        let mut sound = self.clone();
        sound.set(
            matrix_target(MatrixSource::ModWheel, 0),
            target.number().into(),
        );
        sound.set(matrix_amount(MatrixSource::ModWheel, 0), amount);
        sound
    }

    fn patch(&self) -> Patch {
        Patch {
            rules: self.1,
            ..patch(|id| self.0[&id])
        }
    }

    fn plays(&self, wheel: f32) -> Vec<f32> {
        let mut engine = Engine::new(SR);
        engine.set_patch(&self.patch());
        engine.mod_wheel(wheel);
        engine.note_on(57, 1.0);
        let (mut left, mut right) = (vec![0.0; 9600], vec![0.0; 9600]);
        engine.render_stereo(&mut left, &mut right);
        left.extend(right);
        left
    }
}

fn difference(x: &[f32], y: &[f32]) -> f32 {
    x.iter().zip(y).fold(0.0, |m, (a, b)| m.max((a - b).abs()))
}

/// The targets that a knob stands for, with the ids of their parameters.
fn on_knobs() -> Vec<(Target, Vec<usize>)> {
    let ids = |target| {
        let own = PARAMS
            .iter()
            .filter(|def| Target::of_param(def.id) == Some(target));
        (target, own.map(|def| def.id).collect::<Vec<_>>())
    };
    let targets = Target::working().map(ids);
    targets.filter(|(_, ids)| !ids.is_empty()).collect()
}

/// Each of these by the first rules and by the newest.
fn by_all_rules<T: Clone>(all: Vec<T>) -> impl Iterator<Item = (Rules, T)> {
    let rules = [Rules::FIRST, Rules::NEWEST].into_iter();
    rules.flat_map(move |rules| all.clone().into_iter().map(move |one| (rules, one)))
}

/// The end of a parameter's range in the version that had these rules.
fn highest(id: usize, rules: Rules) -> f64 {
    let def = param(id);
    match def.kind {
        Kind::Coarse if rules == Rules::FIRST => 16.0,
        Kind::Db if rules == Rules::FIRST => 0.0,
        _ => def.max,
    }
}

/// Near both ends of the parameter and in between, where it can stand.
fn three_values(id: usize, rules: Rules) -> [f64; 3] {
    let def = param(id);
    [0.1, 0.45, 0.9].map(|share| {
        let value = def.min + share * (highest(id, rules) - def.min);
        if def.kind.is_stepped() {
            value.round()
        } else {
            value
        }
    })
}

#[test]
fn the_targets_with_a_knob_are_these() {
    let found: Vec<(Target, Vec<usize>)> = on_knobs();
    let level = |x: usize| vec![OP_BASE[x] + 2];
    let mut feedback = OP_FEEDBACK.to_vec();
    feedback.sort_unstable();
    let expected = [
        (Target::LevelA, level(0)),
        (Target::LevelB, level(1)),
        (Target::LevelC, level(2)),
        (Target::LevelD, level(3)),
        (Target::Feedback, feedback),
        (Target::Volume, vec![GAIN]),
        (Target::FilterFrequency, vec![FILTER_FREQUENCY]),
        (Target::Resonance, vec![FILTER_RESONANCE]),
        (Target::LfoRate, vec![LFO_RATE]),
        (Target::LfoAmount, vec![LFO_AMOUNT, LFO_AMOUNT_2]),
        (Target::PitchEnvelopeAmount, vec![PITCH_AMOUNT]),
        (Target::UnisonDetune, vec![UNISON_DETUNE]),
        (Target::UnisonWidth, vec![UNISON_WIDTH]),
        (Target::RatioA, vec![OP_BASE[0]]),
        (Target::RatioB, vec![OP_BASE[1]]),
        (Target::RatioC, vec![OP_BASE[2]]),
        (Target::RatioD, vec![OP_BASE[3]]),
        (Target::Saturation, vec![FILTER_SATURATION]),
    ];
    assert_eq!(found, expected);
}

/// How different two sounds may be that should be the same.
fn tolerance(target: Target, end: f64) -> f32 {
    match target {
        // A source can lead it to silence, but its knob ends at -48 dB, which is heard a little.
        Target::Volume if end == param(GAIN).min => 8e-3,
        // The LFO begins at its own rate, and takes up the moved one after its first step.
        Target::LfoRate => 4e-3,
        _ => 1e-3,
    }
}

/// Where a knob does what a source does that leads to `end`. A source leads the saturation to where it
/// bends nothing, but only its knob at 0 takes it out, and with it the pole at the end of its way.
fn knob_at(target: Target, end: f64) -> f64 {
    match target {
        Target::Saturation => end.max(1e-5),
        _ => end,
    }
}

/// The wheel all the way up sounds the same as the parameter set to the end of its reach.
#[test]
fn a_source_at_full_leads_to_the_end_of_its_reach() {
    for (rules, (target, ids)) in by_all_rules(on_knobs()) {
        for value in three_values(ids[0], rules) {
            for amount in [0.15, 1.0, -0.15, -1.0] {
                let at_rest = Sound::for_knob(ids[0], rules).with(&ids, value);
                let wheel = at_rest.with_wheel(target, amount);
                let (low, high) = reach::whole(ids[0], value, &wheel.patch()).unwrap();
                let (rest, end) = if amount > 0.0 {
                    (low, high)
                } else {
                    (high, low)
                };
                let what = format!("{target:?} at {value} by {amount}, {rules:?}");
                assert_eq!(rest, value, "{what}");
                let def = param(ids[0]);
                assert!((def.min..=def.max).contains(&end), "{what}: {end}");
                if target == Target::Volume && rules == Rules::NEWEST && end == def.max {
                    // Twice the gain may be louder than the knob goes, and the arc ends with it.
                    assert!(value + 20.0 * (1.0 + amount).log10() >= end, "{what}");
                    continue;
                }

                let moved = wheel.plays(1.0);
                let set = at_rest.with(&ids, knob_at(target, end)).plays(0.0);
                let off = difference(&moved, &set);
                assert!(off < tolerance(target, end), "{what} leads to {end}: {off}");
                let way = difference(&moved, &at_rest.plays(0.0));
                assert!(way > off, "{what}: {way} is not heard");
            }
        }
    }
}

/// A slow square stays at one end of the wave, and half a cycle later at the other.
#[test]
fn the_lfo_reaches_to_both_sides() {
    let own = [Target::LfoRate, Target::LfoAmount];
    for (rules, (target, ids)) in by_all_rules(on_knobs()) {
        if own.contains(&target) {
            continue;
        }
        for value in three_values(ids[0], rules) {
            let mut lfo = Sound::for_knob(ids[0], rules).with(&ids, value);
            let mut still = lfo.clone();
            still.set(LFO_ON, 0.0);
            lfo.set(LFO_TARGET, target.number().into());
            lfo.set(LFO_SHAPE, LfoShape::Square.number().into());
            lfo.set(LFO_RATE, 0.0);
            lfo.set(LFO_AMOUNT, -0.2);
            let (low, high) = reach::whole(ids[0], value, &lfo.patch()).unwrap();
            assert!(low < value && value < high, "{target:?} at {value}");
            for (phase, end) in [(0.0, low), (180.0, high)] {
                let moved = lfo.with(&[LFO_PHASE], phase).plays(0.0);
                let set = still.with(&ids, knob_at(target, end)).plays(0.0);
                let off = difference(&moved, &set);
                assert!(
                    off < tolerance(target, end),
                    "{target:?} at {value} to {end}: {off}"
                );
            }
        }
    }
}

/// A sound with the first rules whose knob is set where asd.4op 0.1.0 had none: sources lead down
/// from there, and up no further.
#[test]
fn above_the_old_limit_an_old_sound_is_only_led_down() {
    for (id, target, value) in [
        (OP_BASE[0], Target::RatioA, 24.0),
        (GAIN, Target::Volume, 3.0),
    ] {
        let at_rest = Sound::for_knob(id, Rules::FIRST).with(&[id], value);
        for amount in [0.1, 1.0, -0.1] {
            let wheel = at_rest.with_wheel(target, amount);
            let (low, high) = reach::whole(id, value, &wheel.patch()).unwrap();
            assert!(
                (high - value).abs() < 1e-5,
                "{target:?} by {amount}: {high}"
            );
            assert_eq!(low < value - 0.1, amount < 0.0, "{target:?} by {amount}");
            let set = at_rest.with(&[id], if amount < 0.0 { low } else { value });
            let off = difference(&wheel.plays(1.0), &set.plays(0.0));
            assert!(off < 1e-3, "{target:?} by {amount}: {off}");
        }
    }
}

#[test]
fn an_lfo_that_moves_nothing_has_no_reach() {
    let mut off = Sound::new();
    off.set(LFO_TARGET, Target::Volume.number().into());
    assert_eq!(reach::movers(GAIN, &off.patch()).count(), 1);
    off.set(LFO_ON, 0.0);
    assert_eq!(reach::movers(GAIN, &off.patch()).count(), 0);
    // It does not move itself.
    for (target, id) in [(Target::LfoRate, LFO_RATE), (Target::LfoAmount, LFO_AMOUNT)] {
        let mut own = Sound::new();
        own.set(LFO_TARGET, target.number().into());
        assert_eq!(reach::movers(id, &own.patch()).count(), 0);
        assert_eq!(reach::whole(id, own.0[&id], &own.patch()), None);
    }
}

#[test]
fn sources_add_up_and_can_cancel_out() {
    let mut sound = Sound::new().with(&[FILTER_RESONANCE], 0.5);
    let resonance = f64::from(Target::Resonance.number());
    let mut route = |source, route, amount| {
        sound.set(matrix_target(source, route), resonance);
        sound.set(matrix_amount(source, route), amount);
        reach::whole(FILTER_RESONANCE, 0.5, &sound.patch()).unwrap()
    };
    let close = |(low, high): (f64, f64), expected: (f64, f64)| {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(
            near(low, expected.0) && near(high, expected.1),
            "{low} {high}"
        );
    };
    close(route(MatrixSource::ModWheel, 0, 0.2), (0.5, 0.7));
    close(route(MatrixSource::Velocity, 0, -0.3), (0.2, 0.7));
    close(route(MatrixSource::Bend, 0, 0.1), (0.1, 0.8));
    // Two routes of one source always move together.
    close(route(MatrixSource::ModWheel, 1, -0.2), (0.1, 0.6));
    close(route(MatrixSource::Key, 0, 1.0), (0.0, 1.0));
}

#[test]
fn an_amount_can_be_read_back_from_where_it_leads() {
    for (rules, (target, ids)) in by_all_rules(on_knobs()) {
        for value in three_values(ids[0], rules) {
            for offset in [-0.05f32, 0.0, 0.03, 0.05] {
                let to = reach::moved(ids[0], value, offset, rules);
                let back = reach::offset_to(ids[0], value, to, rules);
                let def = param(ids[0]);
                if def.kind.is_stepped() {
                    // Many offsets lead to the same step.
                    let again = reach::moved(ids[0], value, back as f32, rules);
                    assert_eq!(again, to, "{target:?} {back}");
                } else if to > def.min && to < def.max {
                    assert!((back - f64::from(offset)).abs() < 1e-5, "{target:?} {back}");
                }
            }
        }
    }
}

#[test]
fn steps_reach_as_far_as_their_highest_and_lowest_level() {
    let coarse = OP_BASE[0];
    let mut sound = Sound::new().with(&[coarse], 3.0);
    sound.set(LFO_TARGET, Target::RatioA.number().into());
    sound.set(LFO_STEPS_ON, 1.0);
    sound.set(LFO_STEP_COUNT, 3.0);
    sound.set(LFO_AMOUNT, 1.0);
    let whole = |sound: &Sound| reach::whole(coarse, 3.0, &sound.patch()).unwrap();
    assert_eq!(whole(&sound), (3.0, 3.0));
    sound.set(LFO_STEP_BASE, 0.69);
    sound.set(LFO_STEP_BASE + 1, 0.12);
    // Not played.
    sound.set(LFO_STEP_BASE + 3, -1.0);
    assert_eq!(whole(&sound), (3.0, 14.0));
    sound.set(LFO_STEP_BASE + 2, -0.0625);
    assert_eq!(whole(&sound), (2.0, 14.0));
    // Upside down, and as far down as ratios go.
    sound.set(LFO_AMOUNT, -1.0);
    assert_eq!(whole(&sound), (1.0, 4.0));
    // The half ratio is not led to, and only up from it.
    sound.set(coarse, 0.0);
    assert_eq!(reach::whole(coarse, 0.0, &sound.patch()), Some((0.0, 1.0)));
}

#[test]
fn every_source_names_the_parameter_of_its_amount() {
    let names: Vec<(String, &str)> = Mover::all()
        .map(|mover| (mover.name().to_string(), param(mover.amount_param()).name))
        .collect();
    assert_eq!(names.len(), 12);
    assert_eq!(names[0], ("lfo".to_string(), "LFO Amount"));
    assert_eq!(names[1], ("lfo".to_string(), "LFO Amount 2"));
    assert_eq!(names[2], ("velocity".to_string(), "Velocity Amount 1"));
    assert_eq!(names[11], ("mod wheel".to_string(), "Mod Wheel Amount 2"));
}
