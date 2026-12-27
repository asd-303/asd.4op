//! Texts a person may type for a value. The texts hosts are given are covered where the
//! host's side is.

use asd4op_engine::env::{EnvParams, EnvShape};
use asd4op_engine::params::*;
use asd4op_engine::{
    FilterPatch, FilterType, Global, Lfo, LfoRate, LfoShape, Looping, PitchEnvelope, Playing,
    Random, Route, SaturationCurve, Shaper, ShaperCurve, Steps, Target, Unison, VoiceMode,
};

fn milliseconds(text: &str) -> Option<f64> {
    let ms = time_to_ms(parse_value(Kind::Time, text)?);
    Some((ms * 1000.0).round() / 1000.0)
}

#[test]
fn units_are_understood() {
    assert_eq!(milliseconds("1.2 s"), Some(1200.0));
    assert_eq!(milliseconds("1.2 s"), milliseconds("1200 ms"));
    assert_eq!(milliseconds("1.2s"), milliseconds("1200"));
    let hz = |text| parse_value(Kind::Hz, text).map(|v| fixed_hz(v).round());
    assert_eq!(hz("0.5 kHz"), Some(500.0));
    assert_eq!(hz("0.5 kHz"), hz("500"));
}

#[test]
fn capital_and_small_letters_mean_the_same() {
    assert_eq!(milliseconds("1.2 S"), Some(1200.0));
    assert_eq!(milliseconds("35 Ms"), Some(35.0));
    assert_eq!(parse_value(Kind::Db, "-6 DB"), Some(-6.0));
    for text in ["500 hz", "0.5 khz", "0.5 KHZ"] {
        let hz = parse_value(Kind::Hz, text).map(|v| fixed_hz(v).round());
        assert_eq!(hz, Some(500.0), "{text}");
    }
    assert_eq!(parse_value(Kind::Coarse, "X3"), Some(3.0));
    assert_eq!(parse_value(Kind::Degrees, "90 DEG"), Some(90.0));
}

#[test]
fn the_screens_minus_and_multiplication_signs_are_understood() {
    assert_eq!(parse_value(Kind::Db, "−7.2 dB"), Some(-7.2));
    assert_eq!(parse_value(Kind::Db, "-7.2 dB"), Some(-7.2));
    assert_eq!(parse_value(Kind::Multiplier, "× 10"), Some(2.0));
    assert_eq!(parse_value(Kind::Coarse, "×2"), Some(2.0));
    assert_eq!(parse_value(Kind::Coarse, "2"), Some(2.0));
}

#[test]
fn a_decimal_comma_means_the_same_as_a_point() {
    for (kind, comma, point) in [
        (Kind::Time, "12,5", "12.5"),
        (Kind::Time, "1,2 s", "1.2 s"),
        (Kind::Db, "−7,2 dB", "-7.2 dB"),
        (Kind::Level, "−7,2 dB", "-7.2 dB"),
        (Kind::Level, "62,5 %", "62.5 %"),
        (Kind::SignedPercent, "-12,5 %", "-12.5 %"),
        (Kind::Coarse, "×0,5", "x0.5"),
        (Kind::Cutoff, "2,5 kHz", "2.5 kHz"),
        (Kind::LfoRate, "0,25 Hz", "0.25 Hz"),
        (Kind::GlideTime, "0,5 s", "0.5 s"),
        (Kind::Beats, "1,5 beats", "1.5 beats"),
        (Kind::Cents, "7,5 ct", "7.5 ct"),
        (Kind::Pan, "12,5 L", "12.5 l"),
        (Kind::Pan, "-12,5", "-12.5"),
    ] {
        let value = parse_value(kind, comma);
        assert!(value.is_some(), "{comma}");
        assert_eq!(value, parse_value(kind, point), "{comma}");
    }
}

#[test]
fn a_k_alone_is_a_thousand_hertz() {
    for kind in [Kind::Hz, Kind::Cutoff] {
        for text in ["1k", "1 K", "1,0k"] {
            let value = parse_value(kind, text);
            assert_eq!(value, parse_value(kind, "1 kHz"), "{text}");
            assert!(value.is_some(), "{text}");
        }
        assert_eq!(parse_value(kind, "k"), None);
    }
    assert_eq!(parse_value(Kind::Time, "1k"), None);
}

#[test]
fn text_that_is_no_number_has_no_value() {
    let long = "9".repeat(100_000);
    let wrong = [
        "",
        " ",
        "-",
        "−",
        "x",
        "ms",
        "abc",
        "1 2",
        "1..2",
        ",",
        "1,,2",
        "1,000,5",
        "1,000.5",
        "nan",
        "inf",
        "-infinity",
        "1e999",
        &long,
        "nan s",
        "inf ms",
        "12 parsecs",
        "\u{0}",
        "٣",
    ];
    for def in PARAMS.iter().filter(|def| def.kind != Kind::Switch) {
        for text in wrong {
            let value = parse_value(def.shown_as, text);
            let start: String = text.chars().take(12).collect();
            assert_eq!(value, None, "{}: {start:?}", def.name);
        }
    }
}

#[test]
fn hosts_get_the_same_texts_as_ever() {
    for (kind, value, text) in [
        (Kind::Db, -7.2, "-7.2 dB"),
        (Kind::Coarse, 2.0, "x2"),
        (Kind::Fine, 250.0, "+250"),
        (Kind::Multiplier, 0.0, "x0.1"),
        (Kind::Time, 0.1, "2.0 ms"),
    ] {
        assert_eq!(format_value(kind, value), text);
    }
}

#[test]
fn a_patch_reads_the_table_by_id() {
    let defaults = patch(|id| param(id).default);
    assert_eq!(defaults.algorithm, 4);
    let louder = patch(|id| if id == 10 { 0.75 } else { param(id).default });
    assert_eq!(louder.ops[1].level, 0.75);
    assert_eq!(louder.ops[0], defaults.ops[0]);
}

fn level(text: &str) -> Option<f64> {
    parse_value(Kind::Level, text)
}

#[test]
fn only_the_operators_levels_are_shown_in_decibels() {
    let shown_so: Vec<&str> = PARAMS
        .iter()
        .filter(|def| def.shown_as != def.kind)
        .map(|def| def.name)
        .collect();
    assert_eq!(shown_so, ["A Level", "B Level", "C Level", "D Level"]);
    for id in OP_BASE.map(|base| base + 2) {
        assert_eq!(param(id).shown_as, Kind::Level);
    }
}

#[test]
fn a_level_is_written_in_decibels() {
    for (value, text) in [
        (1.0, "0.0 dB"),
        (0.999, "0.0 dB"),
        (0.99, "-0.1 dB"),
        (0.5, "-6.0 dB"),
        (0.35, "-9.1 dB"),
        (0.001, "-60.0 dB"),
        (0.0, "-∞ dB"),
        // Hosts may ask about values outside the range.
        (2.0, "6.0 dB"),
        (-1.0, "-∞ dB"),
    ] {
        assert_eq!(format_value(Kind::Level, value), text, "{value}");
    }
}

#[test]
fn every_level_text_stands_for_a_level_with_the_same_text() {
    let even = (0..=10_000).map(|step| f64::from(step) / 10_000.0);
    let loud = (0..=1000).map(|step| 1.0 - f64::from(step) * 1e-5);
    // Down past the smallest number there is.
    let small = (0..=70_000).map(|step| 10f64.powf(f64::from(step) / -200.0));
    for value in even.chain(loud).chain(small) {
        let text = format_value(Kind::Level, value);
        let back = level(&text).unwrap_or_else(|| panic!("cannot read {text:?}"));
        assert!((0.0..=1.0).contains(&back), "{text:?} is {back}");
        assert_eq!(format_value(Kind::Level, back), text, "{value}");
        // The plugin keeps values with the precision of `f32`.
        let kept = f64::from(back as f32);
        assert_eq!(format_value(Kind::Level, kept), text, "{value} kept");
    }
}

#[test]
fn a_level_can_be_typed_in_decibels_or_percent() {
    assert_eq!(level("0"), Some(1.0));
    assert_eq!(level("-20"), Some(0.1));
    for text in ["-20 dB", "-20DB", "−20 dB", " -20.0 "] {
        assert_eq!(level(text), level("-20"), "{text}");
    }
    assert_eq!(level("50 %"), Some(0.5));
    assert_eq!(level("50%"), Some(0.5));
    assert_eq!(level("0 %"), Some(0.0));
    for text in ["-inf", "-∞", "−∞", "-Inf dB", "-∞ dB", "−∞ dB", "−∞dB"] {
        assert_eq!(level(text), Some(0.0), "{text}");
    }
}

#[test]
fn a_level_typed_too_loud_or_too_quiet_stops_at_the_end() {
    for text in ["6", "+6 dB", "1e300"] {
        assert_eq!(level(text), Some(1.0), "{text}");
    }
    assert_eq!(level("-1e300"), Some(0.0));
}

#[test]
fn a_text_that_is_no_level_has_no_value() {
    for text in [
        "", "dB", "%", "nan", "nan dB", "inf", "∞", "+∞ dB", "-inf %", "-∞ %", "--∞", "-∞ -6",
        "-6 dB dB", "50 % dB", "-6 ms", "loud", "1e999",
    ] {
        assert_eq!(level(text), None, "{text:?}");
    }
}

#[test]
fn semitones_are_written_with_their_direction() {
    for (value, text) in [
        (12.0, "+12.0 st"),
        (-7.5, "-7.5 st"),
        (0.0, "0.0 st"),
        (-0.04, "0.0 st"),
        (0.04, "0.0 st"),
    ] {
        assert_eq!(format_value(Kind::Semitones, value), text, "{value}");
    }
    for text in ["+12.0 st", "12", "+12", "12 ST"] {
        assert_eq!(parse_value(Kind::Semitones, text), Some(12.0), "{text}");
    }
    assert_eq!(parse_value(Kind::Semitones, "−7.5 st"), Some(-7.5));
}

#[test]
fn the_pitches_are_all_or_one_operators() {
    let expected = [
        ("all", Target::Pitch),
        ("A", Target::PitchA),
        ("B", Target::PitchB),
        ("C", Target::PitchC),
        ("D", Target::PitchD),
    ];
    for (number, (text, target)) in (1..).zip(expected) {
        let value = f64::from(number);
        assert_eq!(format_value(Kind::Pitches, value), text);
        assert_eq!(parse_value(Kind::Pitches, text), Some(value));
        assert_eq!(
            parse_value(Kind::Pitches, &text.to_uppercase()),
            Some(value)
        );
        let patch = patch(|id| {
            if id == PITCH_TARGET {
                value
            } else {
                param(id).default
            }
        });
        assert_eq!(patch.pitch_envelope.target, target);
    }
    assert_eq!(parse_value(Kind::Pitches, "E"), None);
}

#[test]
fn the_pitch_envelope_reads_its_parameters() {
    let default = patch(|id| param(id).default).pitch_envelope;
    assert_eq!((default.on, default.amount), (true, 0.0));
    let read = patch(|id| match id {
        PITCH_ON => 0.0,
        PITCH_AMOUNT => -24.0,
        PITCH_ATTACK => 1.0,
        PITCH_DECAY => 0.5,
        PITCH_TARGET => 3.0,
        PITCH_INITIAL => 96.0,
        PITCH_SUSTAIN => 12.0,
        PITCH_END => -1.0,
        PITCH_RELEASE => 1.0,
        PITCH_ATTACK_CURVE => 0.25,
        PITCH_DECAY_CURVE => -0.5,
        PITCH_RELEASE_CURVE => 0.75,
        PITCH_LOOP => 3.0,
        PITCH_LOOP_STEP => 15.0,
        PITCH_TIME_BY_VELOCITY => -0.3,
        PITCH_TIME_BY_KEY => 0.4,
        _ => param(id).default,
    });
    let expected = PitchEnvelope {
        on: false,
        amount: -24.0,
        attack_s: 60.0,
        decay_s: 1.25,
        initial: 96.0,
        sustain: 12.0,
        end: -1.0,
        release_s: 60.0,
        attack_curve: 0.25,
        decay_curve: -0.5,
        release_curve: 0.75,
        looping: Looping::Synced(0.5),
        time_by_velocity: -0.3,
        time_by_key: 0.4,
        target: Target::PitchB,
    };
    assert_eq!(read.pitch_envelope, expected);
}

#[test]
fn a_target_is_written_as_its_name() {
    for expected in Target::working() {
        let (name, value) = (expected.name(), f64::from(expected.number()));
        assert_eq!(target(value), expected);
        assert_eq!(format_value(Kind::Target, value), name);
        for text in [name, &name.to_uppercase(), &format!(" {name} ")] {
            assert_eq!(parse_value(Kind::Target, text), Some(value), "{text}");
        }
    }
    // Hosts may ask about values between the steps and outside the range.
    for (value, name) in [
        (1.4, "pitch"),
        (-3.0, "none"),
        (99.0, "none"),
        (f64::NAN, "none"),
    ] {
        assert_eq!(format_value(Kind::Target, value), name, "{value}");
    }
    for text in ["", "3", "loudness", "A", "none (99)"] {
        assert_eq!(parse_value(Kind::Target, text), None, "{text}");
    }
}

/// Recorded automation depends on the range, so it never changes.
#[test]
fn there_is_room_for_targets_to_come() {
    assert_eq!(LAST_TARGET, 31.0);
    let working: Vec<u8> = Target::working().map(Target::number).collect();
    for number in (0..=31).filter(|number| !working.contains(number)) {
        let value = f64::from(number);
        assert_eq!(target(value), Target::None, "{number}");
        let text = format_value(Kind::Target, value);
        assert_eq!(text, format!("none ({number})"));
        assert_eq!(parse_value(Kind::Target, &text), Some(value), "kept");
    }
}

#[test]
fn a_percentage_in_both_directions_shows_its_sign() {
    for (value, text) in [
        (1.0, "+100 %"),
        (0.35, "+35 %"),
        (0.004, "0 %"),
        (0.0, "0 %"),
        (-0.004, "0 %"),
        (-0.35, "-35 %"),
        (-1.0, "-100 %"),
    ] {
        assert_eq!(format_value(Kind::SignedPercent, value), text, "{value}");
    }
    for (text, value) in [("+35 %", 0.35), ("35", 0.35), ("−35%", -0.35), ("-0", 0.0)] {
        assert_eq!(
            parse_value(Kind::SignedPercent, text),
            Some(value),
            "{text}"
        );
    }
}

#[test]
fn the_rate_of_the_lfo_is_written_in_hertz() {
    for (value, text) in [(0.0, "0.020 Hz"), (0.5, "0.632 Hz"), (1.0, "20.0 Hz")] {
        assert_eq!(format_value(Kind::LfoRate, value), text);
    }
    let default = param(LFO_RATE).default;
    assert_eq!(format_value(Kind::LfoRate, default), "5.00 Hz");
    let hz = |text| parse_value(Kind::LfoRate, text).map(|v| (lfo_hz(v) * 1000.0).round());
    assert_eq!(hz("2.5 Hz"), Some(2500.0));
    assert_eq!(hz("2.5"), Some(2500.0));
    assert_eq!(hz("0.1 HZ"), Some(100.0));
    // Out of range stops at the end.
    assert_eq!(hz("1 kHz"), Some(20_000.0));
    assert_eq!(hz("0.001"), Some(20.0));
    assert_eq!(hz("0"), None);
    assert_eq!(hz("-1 Hz"), None);
}

/// The places are saved in projects, so they never change.
#[test]
fn a_note_length_is_written_the_way_musicians_do() {
    let lengths = [
        ("4 bars", 16.0),
        ("2 bars D", 12.0),
        ("4 bars T", 32.0 / 3.0),
        ("2 bars", 8.0),
        ("1 bar D", 6.0),
        ("2 bars T", 16.0 / 3.0),
        ("1 bar", 4.0),
        ("1/2 D", 3.0),
        ("1 bar T", 8.0 / 3.0),
        ("1/2", 2.0),
        ("1/4 D", 1.5),
        ("1/2 T", 4.0 / 3.0),
        ("1/4", 1.0),
        ("1/8 D", 0.75),
        ("1/4 T", 2.0 / 3.0),
        ("1/8", 0.5),
        ("1/16 D", 0.375),
        ("1/8 T", 1.0 / 3.0),
        ("1/16", 0.25),
        ("1/32 D", 0.1875),
        ("1/16 T", 1.0 / 6.0),
        ("1/32", 0.125),
    ];
    let def = param(LFO_SYNCED_RATE);
    assert_eq!((def.min, def.max), (0.0, lengths.len() as f64 - 1.0));
    for (place, (name, beats)) in lengths.into_iter().enumerate() {
        let place = place as f64;
        assert_eq!(format_value(Kind::NoteLength, place), name);
        assert_eq!(note_beats(place), beats, "{name}");
        for text in [name.to_string(), name.to_lowercase(), format!(" {name}")] {
            assert_eq!(parse_value(Kind::NoteLength, &text), Some(place), "{text}");
        }
    }
    for (text, name) in [
        ("1/8 dotted", "1/8 D"),
        ("1/8.", "1/8 D"),
        ("1/8t", "1/8 T"),
        ("1/8 Triplet", "1/8 T"),
        ("2 bar", "2 bars"),
    ] {
        let value = parse_value(Kind::NoteLength, text).unwrap();
        assert_eq!(format_value(Kind::NoteLength, value), name, "{text}");
    }
    for text in ["1/3", "1/64", "bar", "4", "1/4 D T", "1 / "] {
        assert_eq!(parse_value(Kind::NoteLength, text), None, "{text}");
    }
    assert_eq!(format_value(Kind::NoteLength, 1e300), "1/32");
    assert_eq!(format_value(Kind::NoteLength, f64::NAN), "4 bars");
}

#[test]
fn the_shape_of_the_lfo_is_written_by_its_name() {
    for shape in LfoShape::ALL {
        let value = f64::from(shape.number());
        assert_eq!(format_value(Kind::LfoShape, value), shape.name());
        let capital = shape.name().to_uppercase();
        assert_eq!(parse_value(Kind::LfoShape, &capital), Some(value));
    }
    assert_eq!(parse_value(Kind::LfoShape, "noise"), None);
}

#[test]
fn the_random_levels_of_the_lfo_are_written_by_their_names() {
    for (number, random, text) in [
        (0, None, "off"),
        (1, Some(Random::Held), "sample & hold"),
        (2, Some(Random::Smooth), "smooth noise"),
    ] {
        let value = f64::from(number);
        assert_eq!(Random::from_number(number), random);
        assert_eq!(random.map_or(0, Random::number), number);
        assert_eq!(format_value(Kind::Random, value), text);
        assert_eq!(parse_value(Kind::Random, text), Some(value));
        assert_eq!(parse_value(Kind::Random, &text.to_uppercase()), Some(value));
        assert_eq!(
            patch(|id| match id {
                LFO_RANDOM => value + 0.2,
                _ => param(id).default,
            })
            .lfo
            .random,
            random
        );
    }
    for text in ["", "noise", "on", "3"] {
        assert_eq!(parse_value(Kind::Random, text), None, "{text}");
    }
}

/// Those that a later asd.4op may have are kept with a text of their own, and play as off.
#[test]
fn an_unknown_number_of_random_levels_is_off_and_keeps_its_text() {
    let lfo_with = |number: f64| {
        patch(|id| match id {
            LFO_RANDOM => number,
            _ => param(id).default,
        })
        .lfo
    };
    assert_eq!(param(LFO_RANDOM).max, LAST_RANDOM);
    assert_eq!(choices(LFO_RANDOM), Some(&[0.0, 1.0, 2.0][..]));
    for number in 3..=LAST_RANDOM as u8 {
        assert_eq!(Random::from_number(number), None);
        let value = f64::from(number);
        assert_eq!(lfo_with(value), lfo_with(0.0));
        let text = format!("off ({number})");
        assert_eq!(format_value(Kind::Random, value), text);
        assert_eq!(parse_value(Kind::Random, &text), Some(value));
    }
}

#[test]
fn a_patch_has_the_lfo_of_the_table() {
    let defaults = patch(|id| param(id).default);
    assert_eq!(
        (defaults.lfo.on, defaults.lfo.amount, defaults.lfo.target),
        (true, 0.0, Target::Pitch)
    );
    let moved = patch(|id| match id {
        LFO_ON => 0.0,
        LFO_SHAPE => 2.0,
        LFO_RATE => 1.0,
        LFO_AMOUNT => 0.5,
        LFO_PHASE => 90.0,
        LFO_FADE_IN => 1.0,
        LFO_TARGET => 12.0,
        LFO_STEPS_ON => 1.0,
        LFO_STEP_COUNT => 5.0,
        // A sixteenth more with each.
        131..=146 => (id - LFO_STEP_BASE) as f64 / 16.0 - 0.5,
        LFO_RANDOM => 2.0,
        LFO_TARGET_2 => 20.0,
        LFO_AMOUNT_2 => -0.25,
        _ => param(id).default,
    });
    let expected = Lfo {
        on: false,
        shape: LfoShape::Square,
        steps: Steps {
            on: true,
            count: 5,
            levels: std::array::from_fn(|step| step as f32 / 16.0 - 0.5),
        },
        random: Some(Random::Smooth),
        rate: LfoRate::Free { hz: 20.0 },
        amount: 0.5,
        phase: 90.0,
        fade_in_s: 60.0,
        target: Target::Volume,
        second: Route {
            target: Target::RatioA,
            amount: -0.25,
        },
    };
    assert_eq!(moved.lfo, expected);
    let synced = patch(|id| match id {
        LFO_SYNC => 1.0,
        LFO_SYNCED_RATE => 9.0,
        _ => param(id).default,
    });
    assert_eq!(synced.lfo.rate, LfoRate::Synced { beats: 2.0 });
}

#[test]
fn a_cutoff_is_written_in_hz_and_khz() {
    for (value, text) in [
        (0.0, "20.0 Hz"),
        (hz_to_cutoff(437.0), "437 Hz"),
        (hz_to_cutoff(999.4), "999 Hz"),
        (hz_to_cutoff(999.6), "1.00 kHz"),
        (param(FILTER_FREQUENCY).default, "1.00 kHz"),
        (hz_to_cutoff(12_540.0), "12.5 kHz"),
        (1.0, "20.0 kHz"),
    ] {
        assert_eq!(format_value(Kind::Cutoff, value), text);
    }
    let hz = |text| parse_value(Kind::Cutoff, text).map(|v| cutoff_hz(v).round());
    for text in ["2500", "2500 Hz", "2.5 kHz", "2.5KHZ"] {
        assert_eq!(hz(text), Some(2500.0), "{text}");
    }
    // Beyond the ends of the knob.
    assert_eq!(hz("5"), Some(20.0));
    assert_eq!(hz("1e300"), Some(20_000.0));
    assert_eq!(hz("0"), None);
    assert_eq!(hz("-5"), None);
}

#[test]
fn a_filter_type_goes_by_its_name() {
    for (number, name) in ["low", "high", "band", "notch"].into_iter().enumerate() {
        assert_eq!(format_value(Kind::FilterType, number as f64), name);
        assert_eq!(parse_value(Kind::FilterType, name), Some(number as f64));
    }
    assert_eq!(parse_value(Kind::FilterType, " Band "), Some(2.0));
    assert_eq!(parse_value(Kind::FilterType, "comb"), None);
    // Hosts may ask about values outside the range.
    assert_eq!(format_value(Kind::FilterType, -3.0), "low");
    assert_eq!(format_value(Kind::FilterType, 99.0), "notch");
}

#[test]
fn a_patch_reads_the_filter() {
    let filter = patch(|id| param(id).default).filter;
    assert!(!filter.on && !filter.steep);
    assert_eq!(filter.filter_type, FilterType::Low);
    assert!((filter.hz - 1000.0).abs() < 0.01, "{}", filter.hz);
    let filter = patch(|id| match id {
        FILTER_ON | FILTER_STEEP => 1.0,
        FILTER_TYPE => 3.0,
        FILTER_FREQUENCY => 0.0,
        FILTER_RESONANCE => 0.1,
        FILTER_DRIVE => 0.2,
        FILTER_LADDER => 3.0,
        FILTER_SATURATION => 0.4,
        FILTER_SATURATION_CURVE => 2.0,
        FILTER_ENVELOPE => -0.5,
        FILTER_ATTACK => ms_to_time(10.0),
        FILTER_DECAY => ms_to_time(20.0),
        FILTER_SUSTAIN => 0.3,
        FILTER_RELEASE => ms_to_time(40.0),
        id => param(id).default,
    })
    .filter;
    let close = |a: f32, b: f32| assert!((a / b - 1.0).abs() < 1e-6, "{a}, not {b}");
    close(filter.env.attack_s, 0.01);
    close(filter.env.decay_s, 0.02);
    close(filter.env.release_s, 0.04);
    let expected = FilterPatch {
        on: true,
        filter_type: FilterType::Notch,
        steep: true,
        hz: 20.0,
        resonance: 0.1,
        drive: 0.2,
        envelope: -0.5,
        env: EnvParams {
            sustain: 0.3,
            ..filter.env
        },
        // What projects from before hold.
        env_shape: EnvShape::default(),
        ladder: 3,
        saturation: 0.4,
        saturation_curve: SaturationCurve::Hard,
    };
    assert_eq!(filter, expected);
}

#[test]
fn a_voice_mode_goes_by_its_name() {
    for (number, name) in ["poly", "mono", "legato"].into_iter().enumerate() {
        assert_eq!(format_value(Kind::VoiceMode, number as f64), name);
        assert_eq!(parse_value(Kind::VoiceMode, name), Some(number as f64));
    }
    assert_eq!(parse_value(Kind::VoiceMode, " Mono "), Some(1.0));
    assert_eq!(parse_value(Kind::VoiceMode, "unison"), None);
    // Hosts may ask about values outside the range.
    assert_eq!(format_value(Kind::VoiceMode, -3.0), "poly");
    assert_eq!(format_value(Kind::VoiceMode, 99.0), "legato");
}

#[test]
fn glide_time_reads_in_milliseconds_and_seconds() {
    for (value, text) in [(0.0, "0.0 ms"), (0.5, "125.0 ms"), (1.0, "2.00 s")] {
        assert_eq!(format_value(Kind::GlideTime, value), text);
    }
    let seconds = |text| parse_value(Kind::GlideTime, text).map(glide_seconds);
    let close = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 1e-9, "{a:?}, not {b}");
    close(seconds("80 ms"), 0.08);
    close(seconds("80"), 0.08);
    close(seconds("1.5 s"), 1.5);
    // Beyond the ends of the knob.
    close(seconds("9 s"), 2.0);
    close(seconds("-5"), 0.0);
    for value in [0.0, 0.1, 0.37, 0.8, 1.0] {
        let back = parse_value(Kind::GlideTime, &format_value(Kind::GlideTime, value));
        assert!((back.unwrap() - value).abs() < 1e-3, "{value}");
    }
}

#[test]
fn a_patch_reads_the_way_of_playing() {
    assert_eq!(patch(|id| param(id).default).playing, Playing::default());
    let playing = patch(|id| match id {
        VOICE_MODE => 2.0,
        GLIDE_TIME => 0.5,
        GLIDE_ALWAYS => 1.0,
        id => param(id).default,
    })
    .playing;
    assert_eq!(playing.mode, VoiceMode::Legato);
    assert!(
        (playing.glide_s - 0.125).abs() < 1e-6,
        "{}",
        playing.glide_s
    );
    assert!(playing.glide_always);
    // Hosts may send fractional values to a stepped parameter.
    let mono = patch(|id| {
        if id == VOICE_MODE {
            1.3
        } else {
            param(id).default
        }
    });
    assert_eq!(mono.playing.mode, VoiceMode::Mono);
}

#[test]
fn transpose_is_written_in_whole_semitones() {
    for (value, text) in [
        (0.0, "0 st"),
        (12.0, "+12 st"),
        (-7.0, "-7 st"),
        (-0.3, "0 st"),
    ] {
        assert_eq!(format_value(Kind::Transpose, value), text);
    }
    for (text, value) in [("+12 st", 12.0), ("-7", -7.0), ("5 ST", 5.0), ("2.6", 3.0)] {
        assert_eq!(parse_value(Kind::Transpose, text), Some(value), "{text}");
    }
    assert_eq!(parse_value(Kind::Transpose, "up"), None);
}

#[test]
fn pan_is_written_as_how_far_to_which_side() {
    for (value, text) in [(0.0, "C"), (-0.4, "40 L"), (1.0, "100 R"), (0.004, "C")] {
        assert_eq!(format_value(Kind::Pan, value), text);
    }
    for (text, value) in [
        ("C", 0.0),
        ("centre", 0.0),
        ("40 L", -0.4),
        ("l40", -0.4),
        ("25 r", 0.25),
        ("R 25", 0.25),
        ("-60", -0.6),
        ("30 %", 0.3),
    ] {
        let parsed = parse_value(Kind::Pan, text).unwrap();
        assert!((parsed - value).abs() < 1e-12, "{text}: {parsed}");
    }
    for text in ["left", "-5 L", "L R", "LL"] {
        assert_eq!(parse_value(Kind::Pan, text), None, "{text}");
    }
    for value in [-1.0, -0.37, 0.0, 0.5, 1.0] {
        let back = parse_value(Kind::Pan, &format_value(Kind::Pan, value)).unwrap();
        assert!((back - value).abs() < 1e-12, "{value}");
    }
}

#[test]
fn a_curve_of_the_shaper_goes_by_its_name() {
    for (number, name) in ["soft", "hard", "fold"].into_iter().enumerate() {
        assert_eq!(format_value(Kind::ShaperCurve, number as f64), name);
        assert_eq!(parse_value(Kind::ShaperCurve, name), Some(number as f64));
    }
    assert_eq!(parse_value(Kind::ShaperCurve, " Hard "), Some(1.0));
    assert_eq!(parse_value(Kind::ShaperCurve, "tube"), None);
    assert_eq!(format_value(Kind::ShaperCurve, 9.0), "fold");
}

#[test]
fn voices_are_a_whole_number() {
    assert_eq!(format_value(Kind::Voices, 16.0), "16");
    assert_eq!(parse_value(Kind::Voices, " 8 "), Some(8.0));
    assert_eq!(parse_value(Kind::Voices, "7.6"), Some(8.0));
    assert_eq!(parse_value(Kind::Voices, "many"), None);
}

#[test]
fn a_detune_is_in_cents() {
    assert_eq!(format_value(Kind::Cents, 20.0), "20.0 ct");
    assert_eq!(format_value(Kind::Cents, 7.25), "7.2 ct");
    for text in ["35 ct", "35", "35 cents", "35 Cents", " 35ct "] {
        assert_eq!(parse_value(Kind::Cents, text), Some(35.0), "{text}");
    }
    assert_eq!(parse_value(Kind::Cents, "1 cent"), Some(1.0));
    assert_eq!(parse_value(Kind::Cents, "ct"), None);
}

#[test]
fn a_patch_reads_what_shapes_the_whole_sound() {
    assert_eq!(patch(|id| param(id).default).global, Global::default());
    let global = patch(|id| match id {
        SPREAD => 0.25,
        TONE => -0.5,
        TRANSPOSE => -11.6,
        PAN => 0.75,
        KEY_PAN => -1.0,
        RANDOM_PAN => 0.4,
        SHAPER_ON => 1.0,
        SHAPER_CURVE => 1.8,
        SHAPER_DRIVE => 0.9,
        SHAPER_MIX => 0.3,
        VOICES => 4.4,
        UNISON_VOICES => 6.7,
        UNISON_DETUNE => 35.0,
        UNISON_WIDTH => 0.6,
        VOLUME_BY_VELOCITY => 0.2,
        SOFT_TOP => 1.0,
        UNISON_FIXED_START => 1.0,
        id => param(id).default,
    })
    .global;
    let expected = Global {
        spread: 0.25,
        tone: -0.5,
        transpose: -12.0,
        pan: 0.75,
        key_pan: -1.0,
        random_pan: 0.4,
        shaper: Shaper {
            on: true,
            curve: ShaperCurve::Fold,
            drive: 0.9,
            mix: 0.3,
        },
        voices: 4,
        unison: Unison {
            voices: 7,
            detune: 35.0,
            width: 0.6,
            fixed_start: true,
        },
        volume_by_velocity: 0.2,
        soft_top: true,
    };
    assert_eq!(global, expected);
}
