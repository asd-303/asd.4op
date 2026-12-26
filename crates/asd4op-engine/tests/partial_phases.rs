//! Each partial of a drawn wave has a phase of its own: partial n sounds as
//! `level × sin(2πn × cycles + phase)`.

use asd4op_engine::env::EnvParams;
use asd4op_engine::wave::{MAX_PARTIALS, limited_phases, sine_levels, starting_levels};
use asd4op_engine::{
    Engine, Levels, NUM_OPS, OP_A, OP_B, Patch, Phases, Rules, Series, Shape, Tap, Wave,
};
use std::f64::consts::TAU;

const RATES: [f32; 5] = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];
const NO_PHASES: Phases = [0.0; MAX_PARTIALS];

/// Operator A alone with a drawn wave, held at full level from its first sample.
fn alone(hz: f32, series: Series) -> Patch {
    let mut patch = Patch::default();
    patch.ops[OP_B].level = 0.0;
    let a = &mut patch.ops[OP_A];
    a.fixed = true;
    a.fixed_hz = hz;
    a.fixed_multi = 1.0;
    a.env = EnvParams {
        attack_s: 0.0,
        decay_s: 0.1,
        sustain: 1.0,
        release_s: 0.05,
    };
    a.level = 1.0;
    a.wave = Wave {
        shape: Shape::Drawn,
        series,
        ..Wave::default()
    };
    patch
}

fn play(engine: &mut Engine, patch: &Patch, samples: usize) -> Vec<f32> {
    engine.set_patch(patch);
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    let mut sound = vec![0.0; samples];
    engine.render(&mut sound);
    sound
}

fn played(levels: &Levels, phases: &Phases, patch: &Patch, rate: f32) -> Vec<f32> {
    let mut engine = Engine::new(rate);
    engine.drawn_waves().set_partials(OP_A, levels, phases);
    play(&mut engine, patch, 4096)
}

fn bits(sound: &[f32]) -> Vec<u32> {
    sound.iter().map(|sample| sample.to_bits()).collect()
}

/// Levels and phases without a pattern, of few enough partials for every rate.
fn mixed() -> (Levels, Phases) {
    let below = |place: usize, value: f32| if place < 20 { value } else { 0.0 };
    (
        std::array::from_fn(|place| below(place, ((place * 37) % 101) as f32 / 1000.0)),
        std::array::from_fn(|place| below(place, ((place * 131) % 360) as f32 + 0.25)),
    )
}

#[test]
fn every_partial_sounds_at_its_phase() {
    let (levels, phases) = mixed();
    let hz = 375.0;
    for rate in RATES {
        for series in Series::ALL {
            let sound = played(&levels, &phases, &alone(hz, series), rate);
            let expected = |sample: usize| {
                let cycles = f64::from(hz) * sample as f64 / f64::from(rate);
                let partials = (1..=MAX_PARTIALS).filter(|n| series.contains(*n));
                let values = partials.map(|n| {
                    let phase = f64::from(phases[n - 1]).to_radians();
                    f64::from(levels[n - 1]) * (TAU * n as f64 * cycles + phase).sin()
                });
                values.sum::<f64>()
            };
            // The first samples are those of the attack.
            let from = (0.005 * rate) as usize;
            for (sample, heard) in sound.iter().enumerate().skip(from) {
                let off = (f64::from(*heard) - expected(sample)).abs();
                assert!(off < 2e-3, "{rate} {series:?}, sample {sample}: {off}");
            }
        }
    }
}

#[test]
fn without_phases_nothing_changes() {
    let saw = starting_levels(Shape::Saw);
    let patch = alone(220.0, Series::All);
    for rate in RATES {
        let mut engine = Engine::new(rate);
        engine.drawn_waves().set_levels(OP_A, &saw);
        let before = play(&mut engine, &patch, 4096);
        let after = played(&saw, &NO_PHASES, &patch, rate);
        assert_eq!(bits(&before), bits(&after), "{rate}");
    }
}

#[test]
fn half_a_cycle_turns_a_partial_over() {
    for partial in [1, 2, 7, 40] {
        let mut levels = [0.0; MAX_PARTIALS];
        levels[partial - 1] = 0.7;
        let mut phases = NO_PHASES;
        phases[partial - 1] = 180.0;
        let patch = alone(110.0, Series::All);
        let plain = played(&levels, &NO_PHASES, &patch, 48_000.0);
        let turned = played(&levels, &phases, &patch, 48_000.0);
        assert!(plain.iter().any(|sample| sample.abs() > 0.6));
        for (sample, (plain, turned)) in plain.iter().zip(&turned).enumerate() {
            assert_eq!(*turned, -plain, "partial {partial}, sample {sample}");
        }
    }
}

/// The classic triangle has every other partial of its odd ones turned over.
#[test]
fn a_triangle_can_be_drawn_with_its_own_outline() {
    let phases = std::array::from_fn(|place| if place % 4 == 2 { 180.0 } else { 0.0 });
    let drawn = alone(1500.0, Series::All);
    let mut classic = drawn.clone();
    classic.ops[OP_A].wave.shape = Shape::Triangle;
    let height = 8.0 / (std::f32::consts::PI * std::f32::consts::PI);
    let levels = starting_levels(Shape::Triangle).map(|level| level * height);
    let drawn = played(&levels, &phases, &drawn, 48_000.0);
    let classic = play(&mut Engine::new(48_000.0), &classic, 4096);
    let furthest = drawn.iter().zip(&classic);
    let furthest = furthest.fold(0.0f32, |most, (a, b)| most.max((a - b).abs()));
    assert!(furthest < 1e-3, "{furthest}");
}

#[test]
fn phases_are_within_a_turn() {
    let wild = [
        -90.0,
        360.0,
        450.0,
        f32::NAN,
        f32::INFINITY,
        -1e-9,
        359.75,
        -0.0,
    ];
    let limited = limited_phases(&wild);
    assert_eq!(
        limited[..9],
        [270.0, 0.0, 90.0, 0.0, 0.0, 0.0, 359.75, 0.0, 0.0]
    );
    assert!(limited.iter().all(|phase| phase.is_sign_positive()));
    assert_eq!(limited_phases(&limited), limited);
}

#[test]
fn new_levels_leave_the_phases_and_other_operators_as_they_are() {
    let engine = Engine::new(48_000.0);
    let waves = engine.drawn_waves();
    assert_eq!(waves.phases(OP_B), NO_PHASES);
    let (levels, phases) = mixed();
    waves.set_partials(OP_B, &levels, &phases);
    waves.set_levels(OP_B, &sine_levels());
    assert_eq!(waves.levels(OP_B), sine_levels());
    assert_eq!(waves.phases(OP_B), phases);
    assert_eq!(waves.phases(OP_A), NO_PHASES);
    // There is no such operator.
    waves.set_partials(NUM_OPS, &levels, &phases);
    assert_eq!(waves.phases(NUM_OPS), NO_PHASES);
}

/// By the first rules too, which 0.1.0 plays its sounds by.
#[test]
fn new_phases_while_a_note_sounds_fade_in_without_a_click() {
    for rules in [Rules::FIRST, Rules::NEWEST] {
        let (rate, hz) = (48_000.0, 200.0);
        let mut patch = alone(hz, Series::All);
        patch.rules = rules;
        let mut engine = Engine::new(rate);
        let mut phases = NO_PHASES;
        engine
            .drawn_waves()
            .set_partials(OP_A, &sine_levels(), &phases);
        let mut sound = play(&mut engine, &patch, 4096);
        for phase in [180.0, 90.0, 0.0] {
            phases[0] = phase;
            engine
                .drawn_waves()
                .set_partials(OP_A, &sine_levels(), &phases);
            let mut next = vec![0.0; 2000];
            engine.render(&mut next);
            sound.extend(next);
        }
        // Twice as steep as the sine: both ends of a fade, one after the other.
        let most = 2.0 * TAU * f64::from(hz) / f64::from(rate);
        let steps = sound[512..].windows(2).map(|pair| pair[1] - pair[0]);
        let steepest = steps.fold(0.0f32, |most, step| most.max(step.abs()));
        assert!(f64::from(steepest) < most, "{steepest} > {most}");
    }
}
