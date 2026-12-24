//! What the screen shows as heard is what sounds: every answer is compared with the samples.

use asd4op_engine::env::EnvParams;
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::reach::Mover;
use asd4op_engine::{
    Engine, LfoRate, MatrixSource, NUM_ALGORITHMS, NUM_OPS, OP_A, OP_B, OP_C, OP_D, Patch, Route,
    Rules, Shape, Target, algorithm,
};

const WHEEL: Mover = Mover::Matrix(MatrixSource::ModWheel, 0);

/// Everything there is a target for is at work, and nothing is at its limit.
fn patch() -> Patch {
    let mut patch = Patch::default();
    for op in &mut patch.ops {
        op.level = 0.5;
        op.ratio = 2.0;
        op.feedback = 0.2;
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.1,
        };
    }
    patch.filter.on = true;
    patch.filter.resonance = 0.4;
    patch.lfo.amount = 0.3;
    patch.lfo.target = Target::FmDepth;
    patch.pitch_envelope.amount = 12.0;
    patch.global.unison.voices = 3;
    patch.global.unison.width = 0.5;
    patch
}

fn route(patch: &mut Patch, source: MatrixSource, route: usize, target: Target, amount: f32) {
    patch.matrix.0[source as usize][route] = Route { target, amount };
}

fn plays(patch: &Patch, wheel: f32) -> Vec<f32> {
    let mut engine = Engine::new(48_000.0);
    engine.set_patch(patch);
    engine.mod_wheel(wheel);
    engine.note_on(57, 0.8);
    let (mut left, mut right) = (vec![0.0; 6000], vec![0.0; 6000]);
    engine.render_stereo(&mut left, &mut right);
    left.extend(right);
    left
}

/// Whether two renderings differ by more than rounding. The filter keeps its frequency in octaves, and
/// next to the highest there is, with full resonance, their last bit makes up to 2e-4.
fn differ(x: &[f32], y: &[f32]) -> bool {
    x.iter().zip(y).any(|(x, y)| (x - y).abs() > 1e-3)
}

/// Compares what is said about the wheel with what turning it does.
fn assert_true(patch: &Patch, state: &str) -> Option<Obstacle> {
    let changes = differ(&plays(patch, 0.0), &plays(patch, 1.0));
    let obstacle = Heard::of(patch).obstacle(WHEEL);
    assert_eq!(changes, obstacle.is_none(), "{state}: {obstacle:?}");
    assert_eq!(Heard::of(patch).moves(WHEEL), changes, "{state}");
    obstacle
}

type State = (&'static str, fn(&mut Patch));

const STATES: &[State] = &[
    ("everything at work", |_| ()),
    ("the filter off", |p| p.filter.on = false),
    ("the lfo off", |p| p.lfo.on = false),
    ("the lfo at 0", |p| p.lfo.amount = 0.0),
    ("the lfo without a target", |p| p.lfo.target = Target::None),
    ("the lfo in the filter, which is off", |p| {
        p.lfo.target = Target::Resonance;
        p.filter.on = false;
    }),
    ("the lfo in sync", |p| {
        p.lfo.rate = LfoRate::Synced { beats: 0.25 };
    }),
    ("steps at 0", |p| p.lfo.steps.on = true),
    ("the pitch envelope off", |p| p.pitch_envelope.on = false),
    ("the pitch envelope on a silent operator", |p| {
        p.pitch_envelope.target = Target::PitchD;
        p.ops[OP_D].level = 0.0;
    }),
    ("a note alone", |p| p.global.unison.voices = 1),
    ("A off", |p| p.ops[OP_A].on = false),
    ("B off", |p| p.ops[OP_B].on = false),
    ("A at 0", |p| p.ops[OP_A].level = 0.0),
    ("C at 0", |p| p.ops[OP_C].level = 0.0),
    ("C and D at 0", |p| {
        p.ops[OP_C].level = 0.0;
        p.ops[OP_D].level = 0.0;
    }),
    ("everything at the top", |p| {
        for op in &mut p.ops {
            op.level = 1.0;
            op.feedback = 1.0;
            op.ratio = 16.0;
        }
        p.gain = 1.0;
        p.filter.hz = 20_000.0;
        p.filter.resonance = 1.0;
        p.lfo.amount = 1.0;
        p.lfo.rate = LfoRate::Free { hz: 20.0 };
        p.pitch_envelope.amount = 60.0;
        p.global.unison.width = 1.0;
        p.global.unison.detune = 100.0;
    }),
    ("the filter open, closed by its envelope", |p| {
        p.filter.hz = 20_000.0;
        p.filter.envelope = -0.5;
    }),
    ("A noise", |p| p.ops[OP_A].wave.shape = Shape::Noise),
    ("all noise", |p| {
        for op in &mut p.ops {
            op.wave.shape = Shape::Noise;
        }
    }),
    ("A fixed", |p| p.ops[OP_A].fixed = true),
    ("without feedback", |p| {
        p.ops.iter_mut().for_each(|op| op.feedback = 0.0);
    }),
];

#[test]
fn a_source_with_an_obstacle_changes_no_sample_and_any_other_does() {
    for (name, change) in STATES {
        for number in [1, 4, 8, 11] {
            let mut patch = patch();
            patch.algorithm = number;
            change(&mut patch);
            for target in Target::working().skip(1) {
                for amount in [0.6, -0.6] {
                    route(&mut patch, MatrixSource::ModWheel, 0, target, amount);
                    let state = format!("{name}, {number}, {} {amount}", target.name());
                    assert_true(&patch, &state);
                }
            }
        }
    }
}

#[test]
fn the_obstacle_is_named() {
    let named = |target, amount, change: fn(&mut Patch)| {
        let mut patch = Patch::default();
        route(&mut patch, MatrixSource::ModWheel, 0, target, amount);
        change(&mut patch);
        assert_true(&patch, target.name())
    };
    // In a new sound.
    let nothing: fn(&mut Patch) = |_| ();
    for (target, amount, obstacle) in [
        (Target::FilterFrequency, -0.5, Some(Obstacle::Off)),
        (Target::LevelA, 1.0, Some(Obstacle::AtLimit)),
        (Target::LevelA, -0.5, None),
        (Target::LevelC, 0.5, None),
        (Target::LevelC, -0.5, Some(Obstacle::AtLimit)),
        (Target::PitchC, 0.5, Some(Obstacle::Unheard)),
        (Target::UnisonWidth, -0.5, Some(Obstacle::OneVoice)),
        (Target::RatioB, 0.02, Some(Obstacle::TooLittle)),
        (Target::RatioB, 0.1, None),
    ] {
        assert_eq!(named(target, amount, nothing), obstacle, "{target:?}");
    }
    let fixed = named(Target::RatioA, 0.5, |p| p.ops[OP_A].fixed = true);
    assert_eq!(fixed, Some(Obstacle::Fixed));
    let off = named(Target::PitchB, 0.5, |p| p.ops[OP_B].on = false);
    assert_eq!(off, Some(Obstacle::Off));
    let top = named(Target::RatioA, -0.02, |p| p.ops[OP_A].ratio = 16.0);
    assert_eq!(top, Some(Obstacle::TooLittle));
}

/// Before an amount is set, the screen says already what would be in the way.
#[test]
fn without_an_amount_only_what_is_off_or_silent_is_in_the_way() {
    let mut patch = Patch::default();
    for (target, obstacle) in [
        (Target::FilterFrequency, Some(Obstacle::Off)),
        (Target::LevelA, None),
        (Target::LfoAmount, None),
        (Target::None, None),
    ] {
        route(&mut patch, MatrixSource::ModWheel, 0, target, 0.0);
        let heard = Heard::of(&patch);
        assert_eq!(heard.obstacle(WHEEL), obstacle, "{target:?}");
        assert!(!heard.moves(WHEEL));
    }
}

#[test]
fn the_limits_are_those_of_the_sounds_rules() {
    let named = |rules, gain, amount| {
        let mut patch = Patch {
            gain,
            rules,
            ..Patch::default()
        };
        route(
            &mut patch,
            MatrixSource::ModWheel,
            0,
            Target::Volume,
            amount,
        );
        assert_true(&patch, "volume")
    };
    let limit = Some(Obstacle::AtLimit);
    // At full gain an amount that is added leads no further, and a share does.
    assert_eq!(named(Rules::FIRST, 1.0, 0.5), limit);
    assert_eq!(named(Rules::NEWEST, 1.0, 0.5), None);
    assert_eq!(named(Rules::FIRST, 1.0, -0.5), None);
    assert_eq!(named(Rules::NEWEST, 0.25, 1.0), None);
}

#[test]
fn other_sources_make_room_at_a_limit() {
    let mut patch = Patch::default();
    route(&mut patch, MatrixSource::ModWheel, 0, Target::LevelA, 0.5);
    assert!(Heard::of(&patch).obstacle(WHEEL).is_some());
    route(&mut patch, MatrixSource::Velocity, 0, Target::LevelA, -0.4);
    assert_eq!(assert_true(&patch, "velocity turns A down"), None);
    // The source's own other route does not, if it leads back no further than the limit.
    let mut patch = Patch::default();
    route(&mut patch, MatrixSource::ModWheel, 0, Target::LevelA, 0.5);
    route(&mut patch, MatrixSource::ModWheel, 1, Target::LevelA, 0.3);
    let both = assert_true(&patch, "both routes up");
    assert_eq!(both, Some(Obstacle::AtLimit));
    // Together they do nothing, but either of them does something to the other.
    route(&mut patch, MatrixSource::ModWheel, 1, Target::LevelA, -0.5);
    assert_eq!(Heard::of(&patch).obstacle(WHEEL), None);
}

#[test]
fn a_source_that_raises_a_silent_operator_makes_it_heard() {
    let mut patch = Patch::default();
    assert!(!Heard::of(&patch).operator(OP_C));
    route(&mut patch, MatrixSource::ModWheel, 0, Target::LevelC, 0.5);
    assert!(Heard::of(&patch).operator(OP_C) && Heard::of(&patch).wire(OP_C, OP_A));
    // So does one that turns up the amount of the LFO on it.
    let mut patch = Patch::default();
    patch.lfo.target = Target::LevelC;
    route(
        &mut patch,
        MatrixSource::ModWheel,
        0,
        Target::LfoAmount,
        0.5,
    );
    let heard = Heard::of(&patch);
    assert!(heard.operator(OP_C) && heard.moves(WHEEL) && heard.moves(Mover::Lfo));
}

#[test]
fn the_lfo_moves_something_or_not() {
    let moves = |change: fn(&mut Patch)| {
        let mut patch = Patch::default();
        patch.lfo.amount = 0.5;
        change(&mut patch);
        let moves = Heard::of(&patch).moves(Mover::Lfo);
        let mut still = patch;
        still.lfo.on = false;
        assert_eq!(moves, plays(&patch, 0.0) != plays(&still, 0.0));
        moves
    };
    assert!(moves(|_| ()));
    assert!(!moves(|p| p.lfo.on = false));
    assert!(!moves(|p| p.lfo.amount = 0.0));
    assert!(!moves(|p| p.lfo.target = Target::None));
    assert!(!moves(|p| p.lfo.target = Target::Resonance));
    assert!(!moves(|p| p.lfo.target = Target::LfoRate));
    assert!(!moves(|p| p.lfo.steps.on = true));
    // It goes both ways, so a limit on one side does not stop it.
    assert!(moves(|p| p.lfo.target = Target::LevelA));
}

/// Switches every operator off in turn, in every algorithm, with others off, at 0, or noise.
#[test]
fn an_operator_is_heard_if_switching_it_off_changes_the_sound() {
    for number in 1..=NUM_ALGORITHMS as u8 {
        for silent in 0..1 << NUM_OPS {
            for change in [
                |patch: &mut Patch, x: usize| patch.ops[x].on = false,
                |patch: &mut Patch, x: usize| patch.ops[x].level = 0.0,
                |patch: &mut Patch, x: usize| patch.ops[x].wave.shape = Shape::Noise,
            ] {
                let mut patch = patch();
                patch.algorithm = number;
                patch.lfo.amount = 0.0;
                for x in (0..NUM_OPS).filter(|x| silent & (1 << x) != 0) {
                    change(&mut patch, x);
                }
                let heard = Heard::of(&patch);
                let whole = plays(&patch, 0.0);
                let state = format!("algorithm {number}, {silent:04b}");
                for x in 0..NUM_OPS {
                    let mut without = patch;
                    without.ops[x].on = false;
                    let differs = plays(&without, 0.0) != whole;
                    assert_eq!(heard.operator(x), differs, "{state}, {x}");
                    let carrier = algorithm(number).carriers & (1 << x) != 0;
                    assert_eq!(heard.carrier(x), carrier && differs, "{state}, {x}");
                    // What it is heard in is what it has an open wire to.
                    let wired = (0..NUM_OPS).any(|to| heard.wire(x, to));
                    assert_eq!(heard.operator(x), wired || heard.carrier(x), "{state}, {x}");

                    let mut straight = patch;
                    straight.ops[x].feedback = 0.0;
                    let differs = plays(&straight, 0.0) != whole;
                    assert_eq!(heard.feedback(x), Some(differs), "{state}, {x}");
                    assert_eq!(Heard::of(&straight).feedback(x), None);
                }
            }
        }
    }
}
