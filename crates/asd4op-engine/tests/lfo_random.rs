//! Random levels in place of the LFO's shape: when they come, how they are spread, and which note
//! has which.

use asd4op_engine::env::EnvParams;
use asd4op_engine::{
    Engine, Lfo, LfoRate, LfoShape, OP_A, Patch, Playing, Random, Route, Rules, Steps, Target,
    Transport, VoiceMode, key_to_hz,
};

const SR: f32 = 48_000.0;
const AMOUNT: f32 = 0.4;
/// How far a jump gets in a second: from one end to the other in 2 ms.
const SPEED: f64 = 1000.0;

fn free(hz: f32) -> LfoRate {
    LfoRate::Free { hz }
}

const SIXTEENTH: LfoRate = LfoRate::Synced { beats: 0.25 };

/// Operator A alone, half as loud as it gets, with random levels on the volume.
fn on_volume(random: Random, rate: LfoRate) -> Patch {
    let mut patch = Patch {
        gain: 0.5,
        // So that an amount to the volume is added to it.
        rules: Rules::FIRST,
        lfo: Lfo {
            random: Some(random),
            rate,
            amount: AMOUNT,
            target: Target::Volume,
            ..Lfo::default()
        },
        ..Patch::default()
    };
    for op in &mut patch.ops {
        op.level = 0.0;
        op.env = EnvParams {
            attack_s: 0.0,
            decay_s: 0.0,
            sustain: 1.0,
            release_s: 0.005,
        };
    }
    patch.ops[OP_A].level = 1.0;
    patch
}

/// The same with a wave that stands still at its crest: every sample is the volume.
fn steady(random: Random, rate: LfoRate) -> Patch {
    let mut patch = on_volume(random, rate);
    patch.ops[OP_A].ratio = 0.0;
    patch.ops[OP_A].phase = 90.0;
    patch
}

/// Where the LFO of [`steady`] is at each sample.
fn wave_of(sound: &[f32]) -> Vec<f64> {
    let level = |sample: &f32| f64::from((sample - 0.5) / AMOUNT);
    sound.iter().map(level).collect()
}

fn engine_at(sample_rate: f32, patch: &Patch) -> Engine {
    let mut engine = Engine::new(sample_rate);
    engine.set_patch(patch);
    engine
}

fn engine(patch: &Patch) -> Engine {
    engine_at(SR, patch)
}

fn render(engine: &mut Engine, length: usize, block: usize) -> Vec<f32> {
    let mut out = vec![0.0; length];
    for block in out.chunks_mut(block) {
        engine.render(block);
    }
    out
}

fn note(patch: &Patch, key: u8, length: usize) -> Vec<f32> {
    let mut engine = engine(patch);
    engine.note_on(key, 1.0);
    render(&mut engine, length, 512)
}

fn at_beat(engine: &mut Engine, beats: f64, tempo: f64) {
    engine.set_transport(&Transport {
        tempo: Some(tempo),
        tempo_step: 0.0,
        beats: Some(beats),
    });
}

/// The level of each cycle in which the sound arrives at one, from the times of the samples in
/// cycles.
fn levels(wave: &[f64], times: &[f64]) -> Vec<f64> {
    let number = |time: &f64| (time + 1e-6).floor();
    (1..wave.len())
        .filter(|n| number(&times[*n]) > number(&times[n - 1]))
        .map(|n| wave[n - 1])
        .collect()
}

/// Checks every sample: a level begins at the first sample of its cycle, is on its way there no longer
/// than its share of 2 ms, and is held until the next.
#[track_caller]
fn assert_held(wave: &[f64], times: &[f64], sample_rate: f32, what: &str) -> Vec<f64> {
    let levels = levels(wave, times);
    let number = |time: f64| (time + 1e-6).floor() as i64;
    let first = number(times[0]);
    let way = SPEED / f64::from(sample_rate);
    let mut now = levels[0];
    for (n, (wave, time)) in wave.iter().zip(times).enumerate() {
        let Some(level) = levels.get((number(*time) - first) as usize) else {
            break;
        };
        assert!((wave - now).abs() < 1e-4, "{what}, {n}: {wave}, not {now}");
        now += (level - now).clamp(-way, way);
    }
    let pairs = levels.windows(2);
    let jumps = pairs.filter(|pair| (pair[1] - pair[0]).abs() > 0.02);
    assert!(jumps.count() * 10 > levels.len() * 8, "{what}: {levels:?}");
    levels
}

const BLOCKS: [usize; 6] = [1, 7, 16, 100, 512, 20_000];
const RATES: [f32; 4] = [22_050.0, 44_100.0, 48_000.0, 96_000.0];

#[test]
fn a_new_level_comes_with_every_cycle_whatever_the_block_size() {
    for sample_rate in RATES {
        for hz in [3.7, 20.0] {
            let mut all = Vec::new();
            for block in BLOCKS {
                let mut engine = engine_at(sample_rate, &steady(Random::Held, free(hz)));
                engine.note_on(60, 1.0);
                let sound = render(&mut engine, 2 * sample_rate as usize, block);
                let time = |n: usize| n as f64 * f64::from(hz) / f64::from(sample_rate);
                let times: Vec<f64> = (0..sound.len()).map(time).collect();
                let what = format!("{hz} Hz in {block} at {sample_rate}");
                all.push(assert_held(&wave_of(&sound), &times, sample_rate, &what));
            }
            for levels in &all {
                assert_eq!(levels.len(), (2.0 * hz) as usize - usize::from(hz == 20.0));
                for (level, first) in levels.iter().zip(&all[0]) {
                    assert!((level - first).abs() < 1e-6);
                }
            }
        }
    }
}

#[test]
fn in_time_with_the_song_the_jumps_are_on_the_beat_for_every_note() {
    for sample_rate in RATES {
        for (block, key) in BLOCKS.into_iter().zip(50..) {
            let mut engine = engine_at(sample_rate, &steady(Random::Held, SIXTEENTH));
            engine.note_on(key, 1.0);
            let (mut sound, mut times) = (Vec::new(), Vec::new());
            let mut start = 2.9;
            for (tempo, samples) in [(140.0, 30_000), (93.7, 40_000)] {
                let beats = |n: usize| start + n as f64 * tempo / 60.0 / f64::from(sample_rate);
                for from in (0..samples).step_by(block) {
                    at_beat(&mut engine, beats(from), tempo);
                    let length = block.min(samples - from);
                    sound.extend(render(&mut engine, length, block));
                }
                times.extend((0..samples).map(|n| beats(n) / 0.25));
                start = beats(samples);
            }
            let what = format!("key {key} in {block} at {sample_rate}");
            assert_held(&wave_of(&sound), &times, sample_rate, &what);
        }
    }
}

#[test]
fn the_phase_moves_the_jumps() {
    let mut patch = steady(Random::Held, free(10.0));
    patch.lfo.phase = 90.0;
    let sound = note(&patch, 60, 48_000);
    let times: Vec<f64> = (0..48_000).map(|n| 0.25 + n as f64 / 4800.0).collect();
    assert_held(&wave_of(&sound), &times, SR, "a quarter on");
}

/// The highest of the levels' own products, 1 for the same levels.
fn likeness(a: &[f64], b: &[f64]) -> f64 {
    let product = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    product(a, b) / (product(a, a) * product(b, b)).sqrt()
}

/// So many levels of a held key, in time with the song from a beat on.
fn synced_levels(engine: &mut Engine, key: u8, beats: f64, count: usize) -> Vec<f64> {
    at_beat(engine, beats, 120.0);
    engine.note_on(key, 1.0);
    // An eighth of a second each.
    let sound = render(engine, 6000 * count, 512);
    engine.note_off(key);
    render(engine, 4800, 480);
    let wave = wave_of(&sound);
    (1..=count).map(|n| wave[6000 * n - 1]).collect()
}

#[test]
fn two_notes_do_not_move_alike() {
    // By themselves: one after the other, which is the same as beside each other.
    let mut first = engine(&steady(Random::Held, free(8.0)));
    let mut by_themselves = Vec::new();
    let mut with_the_song = Vec::new();
    let mut second = engine(&steady(Random::Held, SIXTEENTH));
    for key in [60, 61, 64, 67, 72] {
        by_themselves.push(synced_levels(&mut first, key, 0.0, 64));
        with_the_song.push(synced_levels(&mut second, key, 0.0, 64));
    }
    for all in [by_themselves, with_the_song] {
        for (n, one) in all.iter().enumerate() {
            for other in &all[n + 1..] {
                let alike = likeness(one, other);
                assert!(alike.abs() < 0.45, "{alike}");
            }
        }
    }
}

#[test]
fn notes_held_together_have_the_values_that_they_have_alone() {
    let patch = steady(Random::Held, SIXTEENTH);
    let mut both = engine(&patch);
    both.note_on(60, 1.0);
    both.note_on(67, 1.0);
    let both = render(&mut both, 48_000, 512);
    let (one, other) = (note(&patch, 60, 48_000), note(&patch, 67, 48_000));
    assert!(one != other);
    for ((both, one), other) in both.iter().zip(one).zip(other) {
        assert!((both - one - other).abs() < 1e-5);
    }
}

#[test]
fn the_song_sounds_the_same_from_the_same_place_whatever_was_played_before() {
    let patch = steady(Random::Held, SIXTEENTH);
    let mut fresh = engine(&patch);
    let expected = synced_levels(&mut fresh, 64, 33.0, 40);
    let mut played = engine(&patch);
    for (key, beats) in [(40, 0.0), (64, 12.3), (90, 100.0)] {
        assert!(synced_levels(&mut played, key, beats, 40) != expected);
    }
    let again = synced_levels(&mut played, 64, 33.0, 40);
    for (a, b) in again.iter().zip(&expected) {
        assert!((a - b).abs() < 1e-6, "{a}, not {b}");
    }
    // From a later place on it goes on as it did.
    let later = synced_levels(&mut played, 64, 38.0, 20);
    for (a, b) in later.iter().zip(&expected[20..]) {
        assert!((a - b).abs() < 1e-6, "{a}, not {b}");
    }
}

#[test]
fn a_render_from_the_start_is_the_same_every_time() {
    for random in Random::ALL {
        let patch = on_volume(random, free(9.0));
        let play = |engine: &mut Engine| {
            let mut sound = Vec::new();
            for key in [50, 57, 50, 62] {
                engine.note_on(key, 0.8);
                sound.extend(render(engine, 9000, 300));
            }
            sound
        };
        let mut engine = engine(&patch);
        let first = play(&mut engine);
        engine.reset();
        // Free-running phases go on, so only what the LFO does is compared, on a wave that starts anew.
        assert!(first == play(&mut self::engine(&patch)), "{random:?}");
        let again = play(&mut engine);
        assert!(first == again, "{random:?} after a reset");
    }
}

#[test]
fn a_solo_voice_goes_on_in_legato_and_starts_anew_in_mono() {
    for rate in [free(8.0), SIXTEENTH] {
        let play = |mode: VoiceMode, second: bool| {
            let mut patch = steady(Random::Held, rate);
            patch.playing = Playing {
                mode,
                ..Playing::default()
            };
            let mut engine = engine(&patch);
            engine.note_on(60, 1.0);
            let mut sound = render(&mut engine, 20_000, 512);
            if second {
                engine.note_on(67, 1.0);
            }
            sound.extend(render(&mut engine, 60_000, 512));
            if second {
                engine.note_off(67);
            }
            sound.extend(render(&mut engine, 60_000, 512));
            sound
        };
        let alone = play(VoiceMode::Legato, false);
        assert!(play(VoiceMode::Legato, true) == alone, "{rate:?}");
        let mono = play(VoiceMode::Mono, true);
        assert_eq!(mono[..20_000], alone[..20_000]);
        let part = |sound: &[f32], from: usize| wave_of(&sound[from..from + 60_000]);
        assert!(likeness(&part(&mono, 20_000), &part(&alone, 20_000)) < 0.8);
        // The key that is still held comes back as a note of its own, or as what its key has.
        let back = likeness(&part(&mono, 80_000), &part(&alone, 80_000));
        assert_eq!(back > 0.999, rate == SIXTEENTH, "{rate:?}: {back}");
        let twice = likeness(&part(&mono, 80_000), &part(&mono, 20_000));
        assert!(twice < 0.8, "{rate:?}: {twice}");
    }
}

#[test]
fn the_levels_are_spread_evenly() {
    const BINS: usize = 20;
    // Many levels of one note, and the first levels of many.
    let long = (0..128).flat_map(|seed| (0..1000).map(move |n| (seed, f64::from(n))));
    let many = (0..128_000).map(|n| (n * 7919, -3.0));
    for all in [long.collect::<Vec<_>>(), many.collect()] {
        let values = all
            .iter()
            .map(|(seed, cycles)| Random::Held.at(*seed, *cycles));
        let values: Vec<f32> = values.collect();
        let mut bins = [0usize; BINS];
        for value in &values {
            assert!((-1.0..=1.0).contains(value));
            bins[((value + 1.0) / 2.0 * BINS as f32).min(BINS as f32 - 1.0) as usize] += 1;
        }
        let expected = values.len() / BINS;
        for count in bins {
            // Five times what chance makes.
            assert!(count.abs_diff(expected) < 400, "{bins:?}");
        }
        let neighbours: f32 = values.windows(2).map(|pair| pair[0] * pair[1]).sum();
        let neighbours = neighbours * 3.0 / values.len() as f32;
        assert!(neighbours.abs() < 0.015, "{neighbours}");
    }
}

#[test]
fn smooth_noise_goes_through_the_same_levels_without_a_corner() {
    const PARTS: usize = 1000;
    for seed in [0, 60, u32::MAX] {
        for cycle in [-7, 0, 1, 4000] {
            let at = |part: usize| {
                let cycles = f64::from(cycle) + part as f64 / PARTS as f64;
                f64::from(Random::Smooth.at(seed, cycles))
            };
            let level = |cycle: i32| f64::from(Random::Held.at(seed, f64::from(cycle)));
            let (from, to) = (level(cycle), level(cycle + 1));
            assert!((at(0) - from).abs() < 1e-6);
            assert!((at(PARTS / 2) - (from + to) / 2.0).abs() < 1e-6);
            assert!((at(PARTS) - to).abs() < 1e-6);
            for part in 1..3 * PARTS {
                let (before, now, after) = (at(part - 1), at(part), at(part + 1));
                // The steepest is one and a half times the straight line between 1 and -1.
                assert!((after - now).abs() < 3.01 / PARTS as f64);
                // At a corner the slope would change by as much as it is.
                let bend = (after - 2.0 * now + before).abs();
                assert!(bend < 12.5 / (PARTS * PARTS) as f64 + 2e-7, "{bend}");
            }
        }
    }
}

#[test]
fn smooth_noise_is_heard_at_the_set_rate_whatever_the_block_size() {
    for sample_rate in RATES {
        for block in BLOCKS {
            let mut engine = engine_at(sample_rate, &steady(Random::Smooth, free(5.0)));
            engine.note_on(60, 1.0);
            let sound = render(&mut engine, 2 * sample_rate as usize + 1, block);
            let wave = wave_of(&sound);
            let cycle = sample_rate as usize / 5;
            for (n, pair) in wave
                .chunks(cycle)
                .collect::<Vec<_>>()
                .windows(2)
                .enumerate()
            {
                let (from, to) = (pair[0][0], pair[1][0]);
                for eighth in 1..8 {
                    let share = f64::from(eighth) / 8.0;
                    let expected = from + (to - from) * share * share * (3.0 - 2.0 * share);
                    let wave = pair[0][cycle * eighth as usize / 8];
                    let what = format!("{n} in {block} at {sample_rate}");
                    assert!((wave - expected).abs() < 2e-3, "{what}: {wave} {expected}");
                }
            }
        }
    }
}

#[test]
fn in_time_with_the_song_smooth_noise_is_the_held_levels_with_ways_between() {
    let held = note(&steady(Random::Held, SIXTEENTH), 60, 96_000);
    let smooth = note(&steady(Random::Smooth, SIXTEENTH), 60, 96_000);
    let (held, smooth) = (wave_of(&held), wave_of(&smooth));
    for cycle in 1..16 {
        let (level, wave) = (held[6000 * cycle + 5000], smooth[6000 * cycle]);
        assert!((level - wave).abs() < 1e-3, "{cycle}: {wave}, not {level}");
    }
}

/// What it plays is what the same levels drawn as steps play, on every target: at the same samples,
/// rounded where steps are and not where they are not.
#[test]
fn held_levels_sound_like_the_same_levels_drawn_as_steps() {
    let read = wave_of(&note(&steady(Random::Held, free(20.0)), 60, 38_400));
    let mut steps = Steps {
        on: true,
        ..Steps::default()
    };
    for (n, level) in steps.levels.iter_mut().enumerate() {
        *level = read[2400 * n + 1200] as f32;
    }
    for target in Target::working().skip(1) {
        let mut patch = on_volume(Random::Held, free(20.0));
        patch.lfo.target = target;
        patch.lfo.amount = 0.3;
        patch.filter.on = true;
        for op in &mut patch.ops {
            (op.level, op.ratio, op.feedback) = (0.4, 6.0, 0.2);
        }
        let mut drawn = patch;
        drawn.lfo.random = None;
        drawn.lfo.steps = steps;
        let (random, drawn) = (note(&patch, 40, 36_000), note(&drawn, 40, 36_000));
        let off = |(a, b): (&f32, &f32)| (a - b).abs();
        let furthest = random.iter().zip(&drawn).map(off).fold(0.0, f32::max);
        // The levels were read out of a sound, so they are a rounding error off.
        assert!(furthest < 5e-3, "{target:?}: {furthest}");
    }
}

/// The most a low note may step from sample to sample while the LFO, at 100 %, goes from one end to
/// the other in 2 ms.
fn largest_step_without_a_click() -> f32 {
    std::f32::consts::TAU * key_to_hz(24) / SR + 2.0 / (0.002 * SR) + 1e-3
}

fn largest_step(sound: &[f32]) -> f32 {
    let steps = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    steps.fold(0.0, f32::max)
}

#[test]
fn no_level_clicks_and_neither_does_turning_them_on_under_a_note() {
    let with = |random: Option<Random>, steps: bool, rate: LfoRate| {
        let mut patch = on_volume(Random::Held, rate);
        patch.lfo.random = random;
        patch.lfo.shape = LfoShape::Square;
        patch.lfo.steps.on = steps;
        patch.lfo.steps.levels[0] = 1.0;
        patch.lfo.amount = 1.0;
        patch
    };
    let ways = [
        with(None, false, free(20.0)),
        with(None, true, free(20.0)),
        with(Some(Random::Held), false, free(20.0)),
        with(Some(Random::Smooth), false, free(20.0)),
        with(Some(Random::Held), false, SIXTEENTH),
        with(Some(Random::Smooth), false, SIXTEENTH),
    ];
    for (a, before) in ways.iter().enumerate() {
        for (b, after) in ways.iter().enumerate() {
            let mut engine = engine(before);
            engine.note_on(24, 1.0);
            let mut sound = render(&mut engine, 7001, 77);
            for _ in 0..12 {
                engine.set_patch(after);
                sound.extend(render(&mut engine, 5003, 77));
                engine.set_patch(before);
                sound.extend(render(&mut engine, 3001, 512));
            }
            let step = largest_step(&sound);
            assert!(step <= largest_step_without_a_click(), "{a} to {b}: {step}");
        }
    }
}

#[test]
fn a_key_pressed_again_and_a_voice_that_is_taken_away_do_not_click() {
    let mut patch = on_volume(Random::Held, free(20.0));
    patch.lfo.amount = 1.0;
    let mut again = engine(&patch);
    let mut sound = Vec::new();
    for _ in 0..40 {
        again.note_on(24, 1.0);
        sound.extend(render(&mut again, 3777, 128));
    }
    assert!(largest_step(&sound) <= largest_step_without_a_click());

    patch.global.voices = 1;
    // It fades out in 5 ms while the new one begins at its crossing.
    let mut taken = engine(&patch);
    let mut sound = Vec::new();
    for key in [24, 25].into_iter().cycle().take(40) {
        taken.note_on(key, 1.0);
        sound.extend(render(&mut taken, 3777, 128));
    }
    let both = 2.0 * largest_step_without_a_click() + 1.0 / (0.005 * SR);
    assert!(largest_step(&sound) <= both);
}

#[test]
fn it_takes_the_place_of_the_shape_and_of_the_steps() {
    for random in Random::ALL {
        let patch = on_volume(random, free(7.0));
        let expected = note(&patch, 60, 48_000);
        let mut other = patch;
        other.lfo.shape = LfoShape::Saw;
        other.lfo.steps.on = true;
        other.lfo.steps.levels = [0.7; 16];
        assert!(note(&other, 60, 48_000) == expected, "{random:?}");
    }
}

#[test]
fn no_place_in_a_song_breaks_it() {
    for random in Random::ALL {
        for beats in [-1e300, -1e18, -5.3, 0.0, 9e15, 1e300, f64::NAN] {
            let mut patch = on_volume(random, LfoRate::Synced { beats: 0.125 });
            patch.lfo.second = Route {
                target: Target::RatioA,
                amount: 1.0,
            };
            let mut engine = engine(&patch);
            engine.note_on(60, 1.0);
            at_beat(&mut engine, beats, 1e3);
            let sound = render(&mut engine, 9000, 512);
            assert!(sound.iter().all(|s| s.is_finite()), "{random:?} {beats}");
        }
    }
}
