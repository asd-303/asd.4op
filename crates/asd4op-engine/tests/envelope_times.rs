//! How long the times of the envelopes are: up to 20 s in a sound with the first rules, up to 60 s in
//! one with the newest, and the same in both where the knob is in its lower half.

use asd4op_engine::env::{Env, EnvParams, EnvRates, EnvShape};
use asd4op_engine::params::{Kind, PARAMS, ParamDef, param};
use asd4op_engine::{Engine, Patch, PitchEnvelope, Rules};

const BOTH: [Rules; 2] = [Rules::FIRST, Rules::NEWEST];

fn times() -> impl Iterator<Item = &'static ParamDef> {
    PARAMS.iter().filter(|def| def.kind == Kind::Time)
}

/// Every time in a patch that a knob sets, in seconds.
fn seconds(patch: &Patch) -> Vec<f32> {
    let of = |env: &EnvParams| [env.attack_s, env.decay_s, env.release_s];
    let pitch = &patch.pitch_envelope;
    let mut all: Vec<f32> = patch.ops.iter().flat_map(|op| of(&op.env)).collect();
    all.extend(of(&patch.filter.env));
    all.extend([pitch.attack_s, pitch.decay_s, pitch.release_s]);
    all.push(patch.lfo.fade_in_s);
    all
}

/// With every time of the table at a place of its knob.
fn with_times_at(rules: Rules, place: f64) -> Patch {
    rules.patch(|id| {
        let def = param(id);
        if def.kind == Kind::Time {
            place
        } else {
            def.default
        }
    })
}

#[test]
fn every_time_goes_to_20_s_or_to_60_s() {
    assert_eq!(times().count(), 19);
    for (rules, longest) in [
        (Rules::FIRST, 20.0),
        (Rules::NEWEST, 60.0),
        (Rules::from_number(7), 60.0),
    ] {
        let patch = with_times_at(rules, 1.0);
        assert_eq!(patch.rules, rules);
        assert_eq!(seconds(&patch), [longest; 19], "{rules:?}");
    }
}

/// To the last bit, as asd.4op 0.1.0 made them.
#[test]
fn an_old_sound_keeps_its_times() {
    for step in 0..=1000 {
        let place = f64::from(step as f32 / 1000.0);
        let then = (20_000.0 * place.powi(4) / 1000.0) as f32;
        let now = seconds(&with_times_at(Rules::FIRST, place));
        assert_eq!(now, [then; 19], "at {place}");
    }
}

/// So what a sound does not say, and what a knob goes back to, is the same time in all of them.
#[test]
fn short_times_and_the_defaults_have_the_same_place_in_every_sound() {
    for ms in [0.0, 0.1, 1.0, 10.0, 100.0, 1000.0, 1250.0] {
        let places = BOTH.map(|rules| rules.ms_to_time(ms));
        assert_eq!(places[0], places[1], "{ms} ms");
    }
    for def in times() {
        let ms = BOTH.map(|rules| rules.time_to_ms(def.default));
        assert_eq!(ms[0], ms[1], "{}", def.name);
    }
}

#[test]
fn a_knob_leads_smoothly_through_all_its_times_and_back() {
    const STEPS: u32 = 10_000;
    for rules in BOTH {
        let ms = |step: u32| rules.time_to_ms(f64::from(step) / f64::from(STEPS));
        for step in 0..=STEPS {
            let place = f64::from(step) / f64::from(STEPS);
            let back = rules.ms_to_time(ms(step));
            assert!(
                (back - place).abs() < 1e-9,
                "{rules:?}: {back}, not {place}"
            );
        }
        // From 1 ms on: how many times longer the time is after each step.
        let growth: Vec<f64> = (1000..STEPS).map(|n| ms(n + 1) / ms(n)).collect();
        for pair in growth.windows(2) {
            assert!(pair[1] > 1.0 && (pair[1] / pair[0] - 1.0).abs() < 1e-5);
        }
        // No hundredth of the way is ever more than a tenth of the time.
        assert!(growth.iter().skip(4000).all(|by| *by < 1.001));
    }
}

#[test]
fn a_text_is_read_and_written_by_the_rules_of_the_sound() {
    for (rules, place, text) in [
        (Rules::FIRST, 1.0, "20.00 s"),
        (Rules::NEWEST, 1.0, "60.00 s"),
        (Rules::FIRST, 0.1, "2.0 ms"),
        (Rules::NEWEST, 0.1, "2.0 ms"),
    ] {
        assert_eq!(rules.format_value(Kind::Time, place), text);
        let back = rules.parse_value(Kind::Time, text).unwrap();
        assert!((back - place).abs() < 1e-3, "{text}: {back}");
    }
    for (typed, first, newest) in [
        ("12 s", "12.00 s", "12.00 s"),
        ("45 s", "20.00 s", "45.00 s"),
        ("2 min", "", ""),
        ("90000", "20.00 s", "60.00 s"),
    ] {
        for (rules, expected) in BOTH.into_iter().zip([first, newest]) {
            let value = rules.parse_value(Kind::Time, typed);
            let text = value.map_or(String::new(), |v| rules.format_value(Kind::Time, v));
            assert_eq!(text, expected, "{typed}, {rules:?}");
        }
    }
    // The glide has a range of its own.
    for rules in BOTH {
        assert_eq!(rules.format_value(Kind::GlideTime, 1.0), "2.00 s");
    }
}

/// How long an envelope takes from the key to its peak and from there to its sustain, in seconds.
fn attack_and_decay(shape: &EnvShape, rate: f32) -> [f64; 2] {
    let times = EnvParams {
        attack_s: 60.0,
        decay_s: 60.0,
        sustain: 0.0,
        release_s: 0.1,
    };
    let rates = EnvRates::shaped(&times, shape, rate, 1.0).by(Rules::NEWEST);
    // The exponential has fallen by 60 dB then, and goes on.
    let end = if shape.decay_curve == 1.0 { 1e-3 } else { 0.0 };
    let mut env = Env::default();
    env.gate_on(&rates);
    let mut stages = [0.0; 2];
    let most = (100.0 * rate) as usize;
    for (stage, seconds) in stages.iter_mut().enumerate() {
        let there = |level: f32| {
            if stage == 0 {
                level >= 1.0
            } else {
                level <= end
            }
        };
        let samples = (1..most).find(|_| there(env.next(&rates)));
        *seconds = samples.map_or(f64::INFINITY, |n| n as f64 / f64::from(rate));
    }
    stages
}

/// Each sample adds so little to a level that rounding could make a long stage much longer.
#[test]
fn a_minute_takes_a_minute_at_every_sample_rate() {
    let mut wrong = Vec::new();
    for rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for curve in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let shape = EnvShape {
                // To the peak the exponential goes on for longer than its time.
                attack_curve: if curve == 1.0 { 0.0 } else { curve },
                decay_curve: curve,
                ..EnvShape::default()
            };
            for (stage, took) in ["attack", "decay"]
                .into_iter()
                .zip(attack_and_decay(&shape, rate))
            {
                if (took - 60.0).abs() > 0.1 {
                    wrong.push(format!("{stage}, curve {curve}, {rate} Hz: {took:.2} s"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The level and the frequency of a note after so many seconds.
fn heard_after(patch: &Patch, seconds: usize) -> (f32, f64) {
    const SR: usize = 48_000;
    let mut engine = Engine::new(SR as f32);
    engine.set_patch(patch);
    engine.note_on(69, 1.0);
    let mut sound = vec![0.0; SR];
    for _ in 0..=seconds {
        engine.render(&mut sound);
    }
    // The beginning of the last second.
    let sound = &sound[..SR / 10];
    let level = sound.iter().fold(0.0, |most: f32, s| most.max(s.abs()));
    let crossings: Vec<f64> = (1..sound.len())
        .filter(|n| sound[n - 1] <= 0.0 && sound[*n] > 0.0)
        .map(|n| n as f64 - f64::from(sound[n] / (sound[n] - sound[n - 1])))
        .collect();
    let cycles = (crossings.len() - 1) as f64;
    let length = crossings[crossings.len() - 1] - crossings[0];
    (level, cycles * SR as f64 / length)
}

/// Slowly at first: after half of a minute 3.07 % of the way is gone. Rounded away it would be none.
#[test]
fn the_slow_beginning_of_a_long_decay_is_heard() {
    let mut patch = Patch {
        gain: 1.0,
        ..Patch::default()
    };
    patch.ops[1].level = 0.0;
    let env = &mut patch.ops[0].env;
    (env.attack_s, env.decay_s, env.sustain) = (0.0, 60.0, 0.0);
    patch.ops[0].env_shape.decay_curve = -1.0;
    let gone = 1.0 / (1.0 + 1000f64.sqrt());
    let (level, _) = heard_after(&patch, 30);
    assert!((f64::from(level) - (1.0 - gone)).abs() < 2e-3, "{level}");

    patch.ops[0].env.sustain = 1.0;
    patch.pitch_envelope = PitchEnvelope {
        initial: 12.0,
        amount: 12.0,
        sustain: -12.0,
        attack_s: 0.0,
        decay_s: 60.0,
        decay_curve: -1.0,
        ..PitchEnvelope::default()
    };
    let (_, hz) = heard_after(&patch, 30);
    let semitones = 12.0 * (hz / 440.0).log2();
    assert!(
        (semitones - (12.0 - 24.0 * gone)).abs() < 0.02,
        "{semitones}"
    );
}

/// What rounding does to a sound with the first rules is a part of it.
#[test]
fn a_long_stage_of_an_old_sound_stays_as_it_is() {
    let times = EnvParams {
        attack_s: 20.0,
        ..EnvParams::default()
    };
    let rates = EnvRates::shaped(&times, &EnvShape::default(), 48_000.0, 1.0);
    let [mut old, mut plain, mut new] = [Env::default(); 3];
    let mut differs = false;
    let of_rules = [Rules::FIRST, Rules::NEWEST].map(|rules| rates.by(rules));
    old.gate_on(&of_rules[0]);
    plain.gate_on(&rates);
    new.gate_on(&of_rules[1]);
    for _ in 0..480_000 {
        let level = plain.next(&rates);
        assert_eq!(old.next(&of_rules[0]), level);
        differs |= new.next(&of_rules[1]) != level;
    }
    assert!(differs);
}
