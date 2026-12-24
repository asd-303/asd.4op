//! The rules that a sound sounds by: the ways that old and new sounds part, and that nothing clicks
//! when one takes the place of the other.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{Engine, MatrixSource, Patch, Route, Rules, Shape, Target, VoiceMode};

const SR: f32 = 48_000.0;

/// A low note with all that the rules are about: a saw that a sine modulates, drive, and a volume
/// that the velocity turns down.
fn sound(rules: Rules) -> Patch {
    let mut patch = Patch {
        gain: 0.4,
        rules,
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.05,
        };
    }
    patch.ops[0].wave.shape = Shape::Triangle;
    patch.ops[0].wave.harmonics = 3;
    patch.ops[1].level = 0.05;
    patch.filter.on = true;
    patch.filter.hz = 2000.0;
    patch.filter.drive = 0.3;
    patch.matrix.0[MatrixSource::Velocity as usize][0] = Route {
        target: Target::Volume,
        amount: -0.2,
    };
    patch
}

fn render(engine: &mut Engine, samples: usize) -> Vec<f32> {
    let mut sound = vec![0.0; samples];
    for block in sound.chunks_mut(256) {
        engine.render(block);
    }
    sound
}

fn sounding(patch: &Patch) -> Engine {
    let mut engine = Engine::new(SR);
    engine.set_patch(patch);
    engine.note_on(36, 1.0);
    engine
}

fn largest_step(sound: &[f32]) -> f32 {
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |most, s| most.max(s.abs()))
}

#[test]
fn a_new_sound_has_the_newest_rules() {
    assert_eq!(Patch::default().rules, Rules::NEWEST);
    assert_eq!(Rules::NEWEST.number(), 1);
    assert_eq!(Rules::FIRST.number(), 0);
}

#[test]
fn the_volume_is_added_to_or_a_factor() {
    for (rules, gain, offset, expected) in [
        (Rules::FIRST, 0.25, 0.5, 0.75),
        (Rules::FIRST, 0.25, 1.0, 1.0),
        (Rules::FIRST, 0.25, -0.25, 0.0),
        (Rules::NEWEST, 0.25, 0.5, 0.375),
        (Rules::NEWEST, 0.25, 1.0, 0.5),
        (Rules::NEWEST, 0.25, 1.5, 0.5),
        (Rules::NEWEST, 1.0, 1.0, 2.0),
        (Rules::NEWEST, 0.25, -0.25, 0.1875),
        (Rules::NEWEST, 0.25, -1.0, 0.0),
    ] {
        let moved = rules.moved(Target::Volume, gain, offset);
        assert!(
            (moved - expected).abs() < 1e-6,
            "{gain} by {offset}: {moved}"
        );
        assert_eq!(rules.moved(Target::Volume, gain, 0.0), gain);
        // The others are the same.
        let level = rules.moved(Target::LevelA, 0.25, 0.5);
        assert_eq!(level, Target::LevelA.moved(0.25, 0.5));
    }
}

/// The knob goes past the old limit in a sound with the first rules too. What is set there is never
/// pulled back to that limit.
#[test]
fn an_old_sound_keeps_its_limits_but_not_below_what_is_set() {
    for (target, base, offset, first, newest) in [
        (Target::RatioA, 14.0, 0.25, 16.0, 18.0),
        (Target::RatioB, 16.0, 1.0, 16.0, 32.0),
        (Target::RatioC, 20.0, 0.1, 20.0, 22.0),
        (Target::RatioD, 20.0, 0.01, 20.0, 20.0),
        (Target::RatioA, 40.0, 1.0, 40.0, 48.0),
        (Target::RatioB, 48.0, 1.0, 48.0, 48.0),
        (Target::RatioC, 20.0, -0.125, 18.0, 18.0),
        (Target::RatioD, 20.0, -0.5, 12.0, 12.0),
        (Target::RatioA, 3.0, -1.0, 1.0, 1.0),
        (Target::RatioB, 0.5, -1.0, 0.5, 0.5),
        (Target::Volume, 1.5, 0.1, 1.5, 1.65),
        (Target::Volume, 1.5, -0.1, 1.4, 1.35),
        (Target::Volume, 1.5, -1.0, 0.5, 0.0),
        (Target::Volume, 0.9, 0.5, 1.0, 1.35),
    ] {
        for (rules, expected) in [(Rules::FIRST, first), (Rules::NEWEST, newest)] {
            let moved = rules.moved(target, base, offset);
            assert!(
                (moved - expected).abs() < 1e-6,
                "{rules:?}, {target:?} {base} by {offset}: {moved}"
            );
        }
    }
}

/// What the rules say of a moved ratio is what sounds.
#[test]
fn a_moved_ratio_sounds_by_the_rules_of_its_sound() {
    let play = |rules, ratio, amount| {
        let mut patch = Patch {
            rules,
            ..Patch::default()
        };
        patch.ops[1].level = 0.0;
        patch.ops[0].ratio = ratio;
        patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
            target: Target::RatioA,
            amount,
        };
        let mut engine = Engine::new(SR);
        engine.set_patch(&patch);
        engine.mod_wheel(1.0);
        engine.note_on(36, 1.0);
        render(&mut engine, 4800)
    };
    for (rules, ratio, led) in [
        (Rules::FIRST, 14.0, 16.0),
        (Rules::FIRST, 20.0, 20.0),
        (Rules::NEWEST, 14.0, 18.0),
        (Rules::NEWEST, 46.0, 48.0),
    ] {
        let (moved, set) = (play(rules, ratio, 0.25), play(rules, led, 0.0));
        let steps = moved.iter().zip(&set).map(|(a, b)| (a - b).abs());
        let furthest = steps.fold(0.0, f32::max);
        assert!(furthest < 1e-3, "{rules:?} {ratio}: {furthest}");
    }
}

#[test]
fn a_number_from_a_newer_version_plays_by_the_newest_rules() {
    let play = |rules| render(&mut sounding(&sound(rules)), 9600);
    assert_eq!(play(Rules::from_number(7)), play(Rules::NEWEST));
    assert_ne!(play(Rules::FIRST), play(Rules::NEWEST));
}

/// The values stay, so that all that changes is the way they sound.
#[test]
fn other_rules_under_a_note_do_not_click() {
    for (before, after) in [(Rules::FIRST, Rules::NEWEST), (Rules::NEWEST, Rules::FIRST)] {
        // Anywhere in the wave.
        for wait in [4800, 4900, 5000, 5100, 5200] {
            let mut engine = sounding(&sound(before));
            let first = render(&mut engine, wait);
            engine.set_patch(&sound(after));
            let mut change = vec![first[wait - 1]];
            change.extend(render(&mut engine, 4800));
            let old = render(&mut sounding(&sound(before)), 9600);
            let new = render(&mut sounding(&sound(after)), 9600);
            // As steep as either of them, and the way from one volume to the other in 5 ms.
            let way = (peak(&new) - peak(&old)).abs() / (0.005 * SR);
            let steepest = largest_step(&old).max(largest_step(&new));
            let step = largest_step(&change);
            assert!(
                step < 1.1 * steepest + way,
                "{after:?}: {step}, not {steepest}"
            );
            // And it arrives.
            let share = peak(&change[2400..]) / peak(&new[4800..]);
            assert!((share - 1.0).abs() < 0.02, "{after:?}: {share}");
        }
    }
}

/// A note that goes on from the one before it would keep the way it began.
#[test]
fn a_note_after_other_rules_sounds_as_one_after_silence() {
    for (before, after) in [(Rules::FIRST, Rules::NEWEST), (Rules::NEWEST, Rules::FIRST)] {
        let solo = |rules| {
            let mut patch = sound(rules);
            patch.playing.mode = VoiceMode::Mono;
            patch
        };
        let mut engine = Engine::new(SR);
        let mut silent = Engine::new(SR);
        engine.set_patch(&solo(before));
        engine.note_on(36, 1.0);
        for engine in [&mut engine, &mut silent] {
            render(engine, 1000);
            engine.set_patch(&solo(after));
            render(engine, 1000);
            engine.note_on(43, 1.0);
            // The note before fades out.
            render(engine, 1000);
        }
        let expected = render(&mut silent, 4800);
        assert!(peak(&expected) > 0.1);
        assert_eq!(render(&mut engine, 4800), expected, "{after:?}");
    }
}
