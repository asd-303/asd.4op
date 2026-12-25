//! Hard sync: an operator that another one starts again in each of its cycles has the pitch of that
//! one, folds nothing, and changes nothing else.

mod spectrum;

use asd4op_engine::env::EnvParams;
use asd4op_engine::heard::{Heard, Obstacle};
use asd4op_engine::params::{
    ENV_BASE, Kind, OP_SYNC, choices, format_value, param, parse_value, patch as patch_of,
};
use asd4op_engine::reach::Mover;
use asd4op_engine::{
    Engine, Levels, MatrixSource, NUM_OPS, OP_A, OP_B, OP_C, OP_D, OpPatch, Patch, Route, Rules,
    Shape, Source, Target, VoiceMode, key_to_hz,
};
use spectrum::{REACH, energy_off_partials, is_off_partials, windowed_spectrum};
use std::f64::consts::TAU;

const RATES: [f32; 2] = [44_100.0, 48_000.0];
const SR: f32 = 48_000.0;
const LEN: usize = 1 << 15;
/// C sharp 4 and C 6.
const KEYS: [u8; 2] = [61, 84];
/// None of them whole.
const RATIOS: [f64; 9] = [0.37, 1.13, 1.25, 1.5, 1.73, 2.37, 3.7, 5.21, 7.77];

const HELD: EnvParams = EnvParams {
    attack_s: 0.0,
    decay_s: 0.0,
    sustain: 1.0,
    release_s: 0.05,
};

/// A alone is heard, and B, which is silent, starts it again.
fn synced(shape: Shape, ratio: f64) -> Patch {
    let mut patch = Patch::default();
    for op in &mut patch.ops {
        op.env = HELD;
        op.level = 0.0;
        op.ratio = 1.0;
    }
    patch.algorithm = 11;
    patch.gain = 0.5;
    patch.ops[OP_A].level = 1.0;
    patch.ops[OP_A].ratio = ratio as f32;
    patch.ops[OP_A].wave.shape = shape;
    patch.ops[OP_A].sync = Some(OP_B);
    patch
}

fn without(patch: &Patch) -> Patch {
    let mut patch = *patch;
    for op in &mut patch.ops {
        op.sync = None;
    }
    patch
}

fn fix(op: &mut OpPatch, hz: f64) {
    op.fixed = true;
    op.fixed_hz = hz as f32;
    op.fixed_multi = 1.0;
}

/// The odd bin of a spectrum of `len` samples that is nearest to a key.
fn bin_of(key: u8, rate: f32, len: usize) -> usize {
    let bins = key_to_hz(key) * len as f32 / rate;
    2 * (bins / 2.0) as usize + 1
}

/// With A and B at fixed frequencies: B at a bin of the spectrum, and A so many times above.
fn at_bin(patch: &Patch, bin: usize, rate: f32, len: usize) -> Patch {
    let mut patch = *patch;
    let hz = bin as f64 * f64::from(rate) / len as f64;
    let ratio = f64::from(patch.ops[OP_A].ratio);
    fix(&mut patch.ops[OP_A], hz * ratio);
    fix(&mut patch.ops[OP_B], hz);
    patch
}

fn engine(patch: &Patch, rate: f32) -> Engine {
    let mut engine = Engine::new(rate);
    engine.set_patch(patch);
    engine
}

fn render(engine: &mut Engine, len: usize) -> Vec<f32> {
    let mut sound = vec![0.0; len];
    for block in sound.chunks_mut(256) {
        engine.render(block);
    }
    sound
}

/// A long note, after its first moments.
fn held(patch: &Patch, rate: f32, key: u8, len: usize) -> Vec<f32> {
    let mut engine = engine(patch, rate);
    engine.note_on(key, 1.0);
    render(&mut engine, 4096);
    render(&mut engine, len)
}

fn note(patch: &Patch, len: usize) -> Vec<f32> {
    let mut engine = engine(patch, SR);
    engine.note_on(57, 1.0);
    render(&mut engine, len)
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

fn furthest(x: &[f32], y: &[f32]) -> f32 {
    let apart = x.iter().zip(y).map(|(x, y)| (x - y).abs());
    apart.fold(0.0, f32::max)
}

fn largest_step(sound: &[f32]) -> f32 {
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

fn peak(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |most, s| most.max(s.abs()))
}

/// The loudest that belongs to no partial of B, in decibels under the loudest partial.
fn loudest_off(sound: &[f32], bin: usize) -> f64 {
    let bins = windowed_spectrum(sound);
    let loudest = |off: bool| {
        // What stands still is no partial.
        let own = bins.iter().enumerate().skip(REACH + 1);
        own.filter(|(k, _)| is_off_partials(*k, bin) == off)
            .fold(0.0f64, |most, (_, a)| most.max(*a))
    };
    db(loudest(true) / loudest(false))
}

#[test]
fn nothing_folds_back() {
    for shape in [Shape::Sine, Shape::Saw] {
        for rate in RATES {
            for key in KEYS {
                let bin = bin_of(key, rate, LEN);
                let mut worst = (f64::NEG_INFINITY, 0.0, 0.0);
                for ratio in RATIOS {
                    for phase in [0.0, 100.0] {
                        let mut patch = at_bin(&synced(shape, ratio), bin, rate, LEN);
                        patch.ops[OP_A].phase = phase;
                        let off = loudest_off(&held(&patch, rate, key, LEN), bin);
                        if off > worst.0 {
                            worst = (off, ratio, phase);
                        }
                    }
                }
                let name = shape.name();
                println!("{name}, key {key} at {rate}: {worst:.1?}");
                assert!(worst.0 <= -70.0, "{name}, {key} at {rate}: {worst:?}");
            }
        }
    }
}

/// The sine rises by an octave in a second. The partials of a saw go as many times faster than its
/// first as their number says, and each partial of what is heard gets louder and softer with them. So
/// it rises more slowly, or that would be more than a [`REACH`] wide.
#[test]
fn nothing_folds_back_while_the_follower_moves() {
    const PART: usize = 1 << 13;
    let sources: [(Shape, Source); 2] = [
        (Shape::Sine, |moment, offsets| {
            offsets.add(Target::PitchA, moment.clock as f32 / SR);
        }),
        (Shape::Saw, |moment, offsets| {
            offsets.add(Target::PitchA, 0.02 * moment.clock as f32 / SR);
        }),
    ];
    for (shape, source) in sources {
        for key in KEYS {
            let bin = bin_of(key, SR, PART);
            let patch = at_bin(&synced(shape, 1.9), bin, SR, PART);
            let mut engine = engine(&patch, SR);
            engine.set_source(Some(source));
            engine.note_on(key, 1.0);
            render(&mut engine, 4096);
            let sound = render(&mut engine, 5 * PART);
            let parts = sound.chunks(PART).map(|part| loudest_off(part, bin));
            let worst = parts.fold(f64::NEG_INFINITY, f64::max);
            println!("{} moving, key {key}: {worst:.1} dB", shape.name());
            assert!(worst <= -70.0, "{}, {key}: {worst}", shape.name());
        }
    }
}

/// The partial of a sine that starts again in every cycle, `n` for that of the leader's frequency: the
/// share of its cosine and that of its sine.
fn exact_partial(ratio: f64, start: f64, n: usize) -> [f64; 2] {
    const STEPS: usize = 20_000;
    let mut sums = [0.0; 2];
    for step in 0..STEPS {
        let t = (step as f64 + 0.5) / STEPS as f64;
        let value = (TAU * (start + ratio * t)).sin();
        let turn = TAU * n as f64 * t;
        sums[0] += 2.0 * value * turn.cos() / STEPS as f64;
        sums[1] += 2.0 * value * turn.sin() / STEPS as f64;
    }
    sums
}

/// Every partial has the height and the place that a wave has that jumps at the exact moment. So
/// nothing is late, or FM by it would sound otherwise.
#[test]
fn it_starts_again_at_the_exact_moment() {
    for (rate, bin) in [(44_100.0, 207), (48_000.0, 207), (96_000.0, 103)] {
        for (ratio, phase) in [
            (1.37, 0.0),
            (2.5, 0.0),
            (6.3, 0.0),
            (0.4, 90.0),
            (2.2, 200.0),
        ] {
            let mut patch = at_bin(&synced(Shape::Sine, ratio), bin, rate, LEN);
            patch.ops[OP_A].phase = phase;
            let mut engine = engine(&patch, rate);
            engine.note_on(60, 1.0);
            let first = render(&mut engine, LEN);
            let second = render(&mut engine, LEN);
            assert_ne!(first, second);
            let hz = bin as f64 * f64::from(rate) / LEN as f64;
            for n in (1..).take_while(|n| *n as f64 * hz < 10_000.0) {
                let turn = TAU * (bin * n) as f64 / LEN as f64;
                let mut sums = [0.0; 2];
                for (at, sample) in second.iter().enumerate() {
                    let angle = turn * (at % LEN) as f64;
                    let sample = 2.0 * 2.0 * f64::from(*sample) / LEN as f64;
                    sums[0] += sample * angle.cos();
                    sums[1] += sample * angle.sin();
                }
                let exact = exact_partial(f64::from(ratio as f32), f64::from(phase) / 360.0, n);
                let height = |[cosine, sine]: [f64; 2]| cosine.hypot(sine);
                // As shares of a full sine. Above 4 kHz the way back from twice the rate moves the
                // partials a little, as it does without sync.
                let apart = if n as f64 * hz < 4000.0 {
                    height([sums[0] - exact[0], sums[1] - exact[1]])
                } else {
                    (height(sums) - height(exact)).abs()
                };
                assert!(
                    apart < 2e-3,
                    "{rate}, x{ratio} from {phase}, partial {n}: {sums:?}, not {exact:?}"
                );
            }
        }
    }
}

#[test]
fn the_pitch_is_the_leaders() {
    // B has 240 samples in a cycle.
    for shape in [Shape::Sine, Shape::Saw, Shape::Square, Shape::Triangle] {
        for ratio in [0.6, 1.4, 3.3] {
            let mut patch = synced(shape, ratio);
            fix(&mut patch.ops[OP_A], 200.0 * ratio);
            fix(&mut patch.ops[OP_B], 200.0);
            let sound = held(&patch, SR, 60, 4800);
            let apart = furthest(&sound[240..], &sound);
            assert!(apart < 1e-3, "{} x{ratio}: {apart}", shape.name());
            let own = held(&without(&patch), SR, 60, 4800);
            assert!(furthest(&own[240..], &own) > 0.1, "{}", shape.name());
        }
    }
}

/// The drawn wave has other partials than any other shape.
#[test]
fn a_drawn_wave_starts_again_too() {
    let mut patch = synced(Shape::Drawn, 1.4);
    fix(&mut patch.ops[OP_A], 280.0);
    fix(&mut patch.ops[OP_B], 200.0);
    let mut engine = engine(&patch, SR);
    let levels: Levels = std::array::from_fn(|place| if place < 5 { 0.2 } else { 0.0 });
    engine.drawn_waves().set_levels(OP_A, &levels);
    engine.note_on(60, 1.0);
    render(&mut engine, 4800);
    let sound = render(&mut engine, 4800);
    assert!(furthest(&sound[240..], &sound) < 1e-3);
    assert!(peak(&sound) > 0.1);
}

/// A wave that has just ended a cycle when it starts again goes on as it would.
#[test]
fn at_a_whole_ratio_nothing_changes() {
    // The way back from twice the rate moves the highest partials of the triangle a little.
    for (shape, most) in [(Shape::Sine, 2e-3), (Shape::Triangle, 6e-3)] {
        for ratio in [1.0, 2.0] {
            let patch = synced(shape, ratio);
            let (with, plain) = (note(&patch, 9600), note(&without(&patch), 9600));
            // The very first corner of a note has partials up to the end of the band.
            let start = furthest(&with[..200], &plain);
            let after = furthest(&with[200..], &plain[200..]);
            let apart = format!("{} x{ratio}: {start}, {after}", shape.name());
            assert!(start < 0.02 && after < most, "{apart}");
        }
    }
}

#[test]
fn a_sound_without_a_leader_is_as_it_was() {
    let plain = without(&synced(Shape::Saw, 1.4));
    let mut own = plain;
    own.ops[OP_A].sync = Some(OP_A);
    let mut earlier = plain;
    earlier.ops[OP_B].sync = Some(OP_A);
    earlier.ops[OP_D].sync = Some(OP_B);
    let mut none = plain;
    none.ops[OP_A].sync = Some(NUM_OPS);
    let mut off = synced(Shape::Saw, 1.4);
    off.ops[OP_B].on = false;
    let mut silent = plain;
    silent.ops[OP_B].on = false;
    assert_eq!(note(&off, 9600), note(&silent, 9600));
    for patch in [own, earlier, none] {
        assert_eq!(patch.leaders(), [None; NUM_OPS]);
        assert_eq!(note(&patch, 9600), note(&plain, 9600));
    }
    let mut noise = synced(Shape::Noise, 1.4);
    assert_eq!(noise.leaders(), [None; NUM_OPS]);
    let synced = note(&noise, 9600);
    noise.ops[OP_A].sync = None;
    assert_eq!(synced, note(&noise, 9600));
}

#[test]
fn a_leader_leads_at_any_level_and_as_any_wave() {
    let patch = synced(Shape::Saw, 1.4);
    assert_ne!(note(&patch, 9600), note(&without(&patch), 9600));
    for shape in [Shape::Saw, Shape::Noise] {
        let mut other = patch;
        other.ops[OP_B].wave.shape = shape;
        assert_eq!(note(&other, 9600), note(&patch, 9600));
    }
    // Its envelope is long over, and nothing moves its cycle but its pitch.
    let mut ended = patch;
    ended.ops[OP_B].level = 0.5;
    ended.ops[OP_B].env = EnvParams {
        attack_s: 0.0,
        decay_s: 0.01,
        sustain: 0.0,
        release_s: 0.0,
    };
    ended.ops[OP_B].feedback = 1.0;
    let ended = note(&ended, 48_000);
    assert_eq!(ended[24_000..], note(&patch, 48_000)[24_000..]);
}

#[test]
fn an_operator_that_is_restarted_itself_leads_by_its_own_frequency() {
    let mut patch = synced(Shape::Saw, 1.4);
    let alone = note(&patch, 9600);
    patch.ops[OP_B].sync = Some(OP_C);
    patch.ops[OP_C].ratio = 0.7;
    assert_eq!(patch.leaders(), [Some(OP_B), Some(OP_C), None, None]);
    assert_eq!(note(&patch, 9600), alone);
}

#[test]
fn the_block_size_does_not_change_the_sound() {
    let mut patch = synced(Shape::Saw, 1.4);
    patch.ops[OP_B].sync = Some(OP_D);
    patch.ops[OP_B].level = 0.5;
    patch.ops[OP_D].ratio = 0.3;
    patch.algorithm = 4;
    let play = |block: usize| {
        let mut engine = engine(&patch, SR);
        engine.note_on(57, 1.0);
        engine.note_on(64, 0.7);
        let mut sound = vec![0.0; 9600];
        for block in sound.chunks_mut(block) {
            engine.render(block);
        }
        sound
    };
    let whole = play(9600);
    for block in [1, 7, 16, 100, 512] {
        assert_eq!(play(block), whole, "{block}");
    }
}

#[test]
fn the_sample_rate_does_not_change_the_sound() {
    // At a higher rate the saw has more partials, and starting them again is heard in the low ones too.
    for (shape, most) in [(Shape::Sine, -60.0), (Shape::Saw, -45.0)] {
        let partials = |rate: f32| {
            let bin = (300.0 * LEN as f32 / rate).round() as usize;
            let patch = at_bin(&synced(shape, 2.37), bin, rate, LEN);
            let bins = windowed_spectrum(&held(&patch, rate, 60, LEN));
            (1..40).map(move |n| bins[n * bin]).collect::<Vec<_>>()
        };
        let expected = partials(48_000.0);
        let loudest = expected.iter().copied().fold(0.0, f64::max);
        for rate in [44_100.0, 88_200.0, 96_000.0, 192_000.0] {
            for (n, (own, expected)) in partials(rate).into_iter().zip(&expected).enumerate() {
                let apart = db((own - expected).abs() / loudest);
                let name = shape.name();
                assert!(apart < most, "{name} at {rate}, partial {}: {apart}", n + 1);
            }
        }
    }
}

#[test]
fn each_copy_of_unison_follows_its_own_copy_of_the_leader() {
    let mut patch = at_bin(&synced(Shape::Saw, 1.4), 2 * 101, SR, LEN);
    patch.global.unison.voices = 2;
    patch.global.unison.detune = 100.0;
    let bins = windowed_spectrum(&held(&patch, SR, 60, LEN));
    let loudest = bins.iter().copied().fold(0.0, f64::max);
    let copies = [-50.0, 50.0].map(|cents: f64| 202.0 * (cents / 1200.0).exp2());
    for (k, height) in bins.iter().enumerate().skip(REACH + 1) {
        let k = k as f64;
        let near = |own: &f64| (k / own - (k / own).round()).abs() * own;
        if copies.iter().all(|own| near(own) > REACH as f64 + 1.0) {
            let off = db(height / loudest);
            assert!(off < -70.0, "bin {k}: {off}");
        }
    }
}

/// At a whole ratio the sound is the same with it and without, so all that is heard of a change is
/// what the change itself does.
#[test]
fn turned_on_off_or_to_another_leader_under_a_note_nothing_clicks() {
    let mut patch = synced(Shape::Sine, 2.0);
    patch.filter.on = true;
    patch.filter.hz = 3000.0;
    patch.filter.drive = 0.2;
    let to = |leader: Option<usize>| {
        let mut patch = patch;
        patch.ops[OP_A].sync = leader;
        patch
    };
    let still = note(&to(None), 24_000);
    for wait in [2400, 2401, 2477, 2600, 2999] {
        for changes in [
            [None, Some(OP_B), None, Some(OP_C)],
            [Some(OP_B), None, Some(OP_B), Some(OP_C)],
            [Some(OP_C), Some(OP_D), Some(OP_B), None],
        ] {
            let mut engine = engine(&to(changes[0]), SR);
            engine.note_on(57, 1.0);
            let mut sound = render(&mut engine, wait);
            for leader in &changes[1..] {
                engine.set_patch(&to(*leader));
                sound.extend(render(&mut engine, wait));
            }
            let apart = furthest(&sound, &still);
            assert!(apart < 3e-3, "{changes:?} after {wait}: {apart}");
        }
    }
}

/// Where the sound does change, it is never steeper than the synced one itself.
#[test]
fn a_change_is_no_steeper_than_the_sound() {
    let on = synced(Shape::Sine, 1.4);
    let off = without(&on);
    let steepest = largest_step(&note(&on, 9600));
    for wait in 2400..2430 {
        for (before, after) in [(on, off), (off, on)] {
            let mut engine = engine(&before, SR);
            engine.note_on(57, 1.0);
            let mut sound = render(&mut engine, wait);
            engine.set_patch(&after);
            sound.extend(render(&mut engine, 2400));
            let step = largest_step(&sound);
            assert!(step < 1.05 * steepest, "{wait}: {step}, not {steepest}");
        }
    }
}

/// Every voice there is gets it, although there is not room to change all of them at the same moment.
#[test]
fn turned_on_under_many_notes_all_of_them_have_it() {
    let mut patch = synced(Shape::Saw, 1.4);
    patch.global.voices = 32;
    let play = |patch: &Patch| {
        let mut engine = engine(patch, SR);
        for key in 40..72 {
            engine.note_on(key, 0.2);
        }
        engine
    };
    let mut changed = play(&without(&patch));
    render(&mut changed, 4800);
    changed.set_patch(&patch);
    render(&mut changed, 9600);
    assert_eq!(changed.active_voices(), 32);
    let mut never = play(&patch);
    render(&mut never, 14_400);
    // Each restarts at once with its own leader, wherever it was before.
    let (sound, expected) = (render(&mut changed, 4800), render(&mut never, 4800));
    let apart = furthest(&sound, &expected) / peak(&expected);
    assert!(apart < 1e-3, "{apart}");
}

/// At a ratio of 2 the jump goes through zero, and a sweep passes it as evenly as any other place.
#[test]
fn a_sweep_through_a_whole_ratio_is_smooth() {
    let mut patch = synced(Shape::Sine, 1.9);
    fix(&mut patch.ops[OP_A], 380.0);
    fix(&mut patch.ops[OP_B], 200.0);
    let mut engine = engine(&patch, SR);
    engine.set_source(Some(|moment, offsets| {
        offsets.add(Target::PitchA, 0.1 * moment.clock as f32 / SR);
    }));
    engine.note_on(60, 1.0);
    let sound = render(&mut engine, 72_000);
    let cycles: Vec<&[f32]> = sound.chunks(240).skip(4).collect();
    let steps: Vec<f32> = cycles
        .windows(2)
        .map(|two| furthest(two[0], two[1]))
        .collect();
    let (least, most) = (
        steps.iter().copied().fold(f32::INFINITY, f32::min),
        steps.iter().copied().fold(0.0, f32::max),
    );
    assert!(most < 0.01 && most < 2.0 * least, "{least} to {most}");
}

/// What folds with FM into the follower is no more than without sync, or than the limit without FM.
#[test]
fn fm_into_the_follower_stays_as_clean() {
    for (shape, ratio, index) in [
        (Shape::Sine, 1.4, 0.1),
        (Shape::Sine, 3.7, 0.3),
        (Shape::Saw, 1.4, 0.1),
        (Shape::Saw, 2.37, 0.3),
        (Shape::Sine, 2.37, 1.0),
        (Shape::Saw, 2.37, 1.0),
    ] {
        for key in KEYS {
            let bin = bin_of(key, SR, LEN);
            let mut patch = at_bin(&synced(shape, ratio), bin, SR, LEN);
            patch.algorithm = 4;
            // C goes with B, so that all partials are B's.
            patch.ops[OP_C].level = index;
            let hz = f64::from(patch.ops[OP_B].fixed_hz);
            fix(&mut patch.ops[OP_C], 2.0 * hz);
            let with = energy_off_partials(&held(&patch, SR, key, LEN), bin);
            let mut plain = without(&patch);
            fix(&mut plain.ops[OP_A], hz * ratio.round());
            let plain = energy_off_partials(&held(&plain, SR, key, LEN), bin);
            println!(
                "{} x{ratio}, FM {index}, key {key}: {with:.1} dB, {plain:.1} dB without sync",
                shape.name()
            );
            assert!(with < plain.max(-70.0) + 3.0, "{with}, not {plain}");
        }
    }
}

/// A restarted operator with feedback, and one that modulates another by up to two radians, whose phase
/// its jumps then throw.
#[test]
fn feedback_and_a_restarted_modulator_fold_nothing() {
    for key in KEYS {
        let bin = bin_of(key, SR, LEN);
        let hz = bin as f64 * f64::from(SR) / LEN as f64;
        // All the way up feedback is noise, with sync or without.
        for feedback in [0.1, 0.3] {
            let mut patch = at_bin(&synced(Shape::Sine, 1.4), bin, SR, LEN);
            patch.ops[OP_A].feedback = feedback;
            let with = energy_off_partials(&held(&patch, SR, key, LEN), bin);
            println!("feedback {feedback}, key {key}: {with:.1} dB");
            assert!(with < -70.0, "feedback {feedback}, key {key}: {with}");
        }
        for level in [0.05, 0.2] {
            // C restarts B, which modulates A.
            let mut patch = at_bin(&synced(Shape::Sine, 1.0), bin, SR, LEN);
            patch.algorithm = 1;
            patch.ops[OP_A].sync = None;
            patch.ops[OP_B].sync = Some(OP_C);
            patch.ops[OP_B].level = level;
            fix(&mut patch.ops[OP_B], 1.4 * hz);
            fix(&mut patch.ops[OP_C], hz);
            let with = energy_off_partials(&held(&patch, SR, key, LEN), bin);
            println!("modulator at {level}, key {key}: {with:.1} dB");
            assert!(with < -70.0, "modulator at {level}, key {key}: {with}");
        }
    }
}

fn route(patch: &Patch, target: Target, amount: f32) -> Patch {
    let mut patch = *patch;
    patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route { target, amount };
    patch
}

/// What keeps the wheel from being heard at a target, compared with the samples.
fn obstacle(patch: &Patch, target: Target) -> Option<Obstacle> {
    let patch = route(patch, target, 0.4);
    let plays = |wheel: f32| {
        let mut engine = engine(&patch, SR);
        engine.mod_wheel(wheel);
        engine.note_on(57, 1.0);
        render(&mut engine, 4800)
    };
    let changes = furthest(&plays(0.0), &plays(1.0)) > 1e-3;
    let obstacle = Heard::of(&patch).obstacle(Mover::Matrix(MatrixSource::ModWheel, 0));
    assert_eq!(changes, obstacle.is_none(), "{target:?}: {obstacle:?}");
    obstacle
}

#[test]
fn a_silent_leader_is_heard_through_its_follower() {
    let mut patch = synced(Shape::Saw, 1.4);
    patch.algorithm = 7;
    // B is silent and modulates nothing.
    assert_eq!(obstacle(&patch, Target::PitchB), None);
    assert_eq!(obstacle(&patch, Target::RatioB), None);
    assert!(Heard::of(&patch).operator(OP_B));
    assert!(!Heard::of(&patch).carrier(OP_B));
    // Turning its level up is heard as B itself, and D's leads nowhere.
    assert_eq!(obstacle(&patch, Target::LevelD), Some(Obstacle::Unheard));
    assert_eq!(obstacle(&patch, Target::PitchD), Some(Obstacle::Unheard));
    // C leads A, and only through B, which is silent, would its level be heard.
    patch.ops[OP_A].sync = Some(OP_C);
    assert_eq!(obstacle(&patch, Target::PitchC), None);
    assert_eq!(obstacle(&patch, Target::LevelC), Some(Obstacle::Unheard));
    assert_eq!(obstacle(&patch, Target::PitchB), Some(Obstacle::Unheard));
    // Even as noise it has a frequency.
    patch.ops[OP_C].wave.shape = Shape::Noise;
    assert_eq!(obstacle(&patch, Target::PitchC), None);
    patch.ops[OP_C].fixed = true;
    assert_eq!(obstacle(&patch, Target::RatioC), Some(Obstacle::Fixed));
    patch.ops[OP_C].on = false;
    assert_eq!(obstacle(&patch, Target::PitchC), Some(Obstacle::Off));
    // The leader of what is not heard is not heard either.
    patch.ops[OP_C].on = true;
    patch.ops[OP_A].level = 0.0;
    assert_eq!(obstacle(&patch, Target::PitchC), Some(Obstacle::Unheard));
}

#[test]
fn a_note_ends_as_it_does_without() {
    let patch = synced(Shape::Saw, 1.4);
    let mut engine = engine(&patch, SR);
    engine.note_on(57, 1.0);
    render(&mut engine, 4800);
    engine.note_off(57);
    render(&mut engine, 4800);
    assert_eq!(engine.active_voices(), 0);
    assert_eq!(peak(&render(&mut engine, 4800)), 0.0);
}

/// One voice goes on from note to note, and its cycles with it.
#[test]
fn a_solo_voice_goes_on_through_other_notes_without_a_click() {
    let mut patch = synced(Shape::Sine, 1.4);
    let steepest = largest_step(&held(&patch, SR, 69, 4800));
    for mode in [VoiceMode::Mono, VoiceMode::Legato] {
        for glide in [0.0, 0.05] {
            patch.playing.mode = mode;
            patch.playing.glide_s = glide;
            let mut engine = engine(&patch, SR);
            engine.note_on(57, 1.0);
            let mut sound = render(&mut engine, 5000);
            engine.note_on(69, 1.0);
            sound.extend(render(&mut engine, 5000));
            engine.note_off(69);
            sound.extend(render(&mut engine, 5000));
            let step = largest_step(&sound);
            assert!(
                step < 1.05 * steepest,
                "{mode:?}, {glide}: {step}, not {steepest}"
            );
            assert_eq!(engine.active_voices(), 1);
        }
    }
}

#[test]
fn a_stolen_voice_fades_out() {
    let mut patch = synced(Shape::Sine, 1.4);
    patch.global.voices = 1;
    let steepest = largest_step(&held(&patch, SR, 69, 4800));
    let mut engine = engine(&patch, SR);
    engine.note_on(57, 1.0);
    let mut sound = render(&mut engine, 5001);
    engine.note_on(69, 1.0);
    sound.extend(render(&mut engine, 5000));
    assert_eq!(engine.active_voices(), 1);
    // Both of them sound for a moment.
    let step = largest_step(&sound);
    assert!(step < 2.0 * steepest, "{step}, not {steepest}");
}

/// Free or not, each starts again with the leader once that has come round.
#[test]
fn a_free_running_operator_is_restarted_too() {
    let mut patch = synced(Shape::Saw, 1.4);
    fix(&mut patch.ops[OP_A], 280.0);
    fix(&mut patch.ops[OP_B], 200.0);
    let expected = held(&patch, SR, 60, 4800);
    patch.ops[OP_A].retrigger = false;
    let mut engine = engine(&patch, SR);
    render(&mut engine, 1234);
    engine.note_on(60, 1.0);
    render(&mut engine, 4096);
    assert!(furthest(&render(&mut engine, 4800), &expected) < 1e-3);
}

#[test]
fn no_frequency_is_too_high_or_too_low() {
    for shape in [Shape::Sine, Shape::Saw, Shape::Square] {
        for leader in [0.1, 20.0, 5000.0, 14_000.0, 20_000.0, 23_999.0] {
            for follower in [0.1, 20.0, 700.0, 15_000.0, 20_000.0] {
                for rules in [Rules::FIRST, Rules::NEWEST] {
                    let mut patch = synced(shape, 1.0);
                    patch.rules = rules;
                    patch.ops[OP_A].phase = 90.0;
                    fix(&mut patch.ops[OP_A], follower);
                    fix(&mut patch.ops[OP_B], leader);
                    // As loud as the wave, and the ripple of what is left of its partials.
                    let peak = peak(&held(&patch, SR, 60, 4800)) / 0.5;
                    assert!(peak < 1.7, "{} {leader} {follower}: {peak}", shape.name());
                }
            }
        }
    }
}

#[test]
fn the_parameters_never_change() {
    let values = |set: &[(usize, f64)]| {
        patch_of(|id| {
            let own = set.iter().find(|(own, _)| *own == id);
            own.map_or(param(id).in_new_sound(), |(_, value)| *value)
        })
    };
    let own: [&[f64]; NUM_OPS] = [&[0.0, 2.0, 3.0, 4.0], &[0.0, 3.0, 4.0], &[0.0, 4.0], &[0.0]];
    for (x, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
        let id = OP_SYNC[x];
        let def = param(id);
        assert_eq!(id, 66 + x);
        assert_eq!(def.name, format!("{letter} Sync"));
        assert_eq!(def.module, format!("Operator {letter}"));
        assert_eq!((def.min, def.max, def.default), (0.0, 4.0, 0.0));
        assert_eq!((def.kind, def.in_new_sound()), (Kind::Sync, 0.0));
        assert!(def.kind.is_stepped());
        assert_eq!(choices(id), Some(own[x]));
        for (value, name) in ["off", "A", "B", "C", "D"].into_iter().enumerate() {
            let number = value as f64;
            assert_eq!(format_value(Kind::Sync, number), name);
            assert_eq!(parse_value(Kind::Sync, name), Some(number));
            let patch = values(&[(id, number)]);
            // What cannot lead counts as off.
            let leader = own[x].contains(&number).then_some(value).filter(|n| *n > 0);
            let mut expected = [None; NUM_OPS];
            expected[x] = leader.map(|n| n - 1);
            assert_eq!(patch.leaders(), expected, "{letter} {name}");
        }
    }
    assert_eq!(parse_value(Kind::Sync, " b "), Some(2.0));
    assert_eq!(parse_value(Kind::Sync, "E"), None);
    assert_eq!(choices(ENV_BASE[0]), None);
}
