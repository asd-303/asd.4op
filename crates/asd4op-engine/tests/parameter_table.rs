//! Parameters are found by their ids, which may leave gaps.

use asd4op_engine::params::*;
use asd4op_engine::{MAX_STEPS, Matrix, MatrixSource, ROUTES, Route, Target};

#[test]
fn ids_grow_from_one_parameter_to_the_next() {
    for pair in PARAMS.windows(2) {
        assert!(pair[0].id < pair[1].id, "{}", pair[1].name);
    }
    // Saved in projects since before ids could leave gaps.
    let first: Vec<usize> = PARAMS[..58].iter().map(|def| def.id).collect();
    assert_eq!(first, (0..58).collect::<Vec<_>>());
}

#[test]
fn a_parameter_is_found_by_its_id_across_gaps() {
    let def = |id, name| ParamDef {
        id,
        name,
        module: "",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        kind: Kind::Percent,
        shown_as: Kind::Percent,
    };
    let table = [def(0, "a"), def(1, "b"), def(100, "c"), def(249, "d")];
    for (index, def) in table.iter().enumerate() {
        assert_eq!(position(&table, def.id), Some(index), "{}", def.name);
    }
    for id in [2, 99, 101, 250, usize::MAX] {
        assert_eq!(position(&table, id), None, "{id}");
    }
    assert_eq!(position(&[], 0), None);
}

#[test]
fn the_constants_name_the_parameters_they_say() {
    assert_eq!(param(GAIN).name, "Gain");
    assert_eq!(param(ALGORITHM).name, "Algorithm");
    for (x, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
        assert_eq!(param(OP_BASE[x]).name, format!("{letter} Coarse"));
        assert_eq!(param(OP_EXTRA_BASE[x]).name, format!("{letter} On"));
        assert_eq!(param(OP_FEEDBACK[x]).name, format!("{letter} Feedback"));
    }
}

#[test]
fn the_parameters_of_an_operator_are_all_there_and_in_the_same_order() {
    let setting = |id: usize| param(id).name.split_once(' ').unwrap().1;
    let first: Vec<&str> = operator_params(0).map(setting).collect();
    for (x, letter) in ["A", "B", "C", "D"].into_iter().enumerate() {
        let settings: Vec<&str> = operator_params(x).map(setting).collect();
        assert_eq!(settings, first);
        let mut ids: Vec<usize> = operator_params(x).collect();
        ids.sort_unstable();
        let module = format!("Operator {letter}");
        let own = PARAMS.iter().filter(|def| def.module == module);
        assert_eq!(ids, own.map(|def| def.id).collect::<Vec<_>>());
    }
}

#[test]
fn the_pitch_envelope_keeps_its_parameters() {
    let expected = [
        (100, "Pitch On", (0.0, 1.0, 1.0), Kind::Switch),
        (101, "Pitch Amount", (-60.0, 60.0, 0.0), Kind::Semitones),
        (102, "Pitch Attack", (0.0, 1.0, 0.0), Kind::Time),
        (103, "Pitch Decay", (0.0, 1.0, 0.266), Kind::Time),
        (104, "Pitch Target", (1.0, 5.0, 1.0), Kind::Pitches),
        (105, "Pitch Initial", (-96.0, 96.0, 0.0), Kind::Semitones),
        (106, "Pitch Sustain", (-96.0, 96.0, 0.0), Kind::Semitones),
        (107, "Pitch End", (-96.0, 96.0, 0.0), Kind::Semitones),
        (108, "Pitch Release", (0.0, 1.0, 0.266), Kind::Time),
        (
            109,
            "Pitch Attack Curve",
            (-1.0, 1.0, 0.0),
            Kind::SignedPercent,
        ),
        (
            110,
            "Pitch Decay Curve",
            (-1.0, 1.0, 1.0),
            Kind::SignedPercent,
        ),
        (
            111,
            "Pitch Release Curve",
            (-1.0, 1.0, 1.0),
            Kind::SignedPercent,
        ),
        (112, "Pitch Loop", (0.0, 4.0, 4.0), Kind::Loop),
        (113, "Pitch Loop Beats", (0.0, 1.0, 0.5), Kind::Beats),
        (114, "Pitch Loop Step", (0.0, 21.0, 12.0), Kind::NoteLength),
        (
            115,
            "Pitch Time by Velocity",
            (-1.0, 1.0, 0.0),
            Kind::SignedPercent,
        ),
        (
            116,
            "Pitch Time by Key",
            (-1.0, 1.0, 0.0),
            Kind::SignedPercent,
        ),
    ];
    let own = PARAMS.iter().filter(|def| (100..120).contains(&def.id));
    let own: Vec<_> = own
        .map(|def| (def.id, def.name, (def.min, def.max, def.default), def.kind))
        .collect();
    assert_eq!(own, expected);
}

#[test]
fn the_matrix_has_two_targets_with_amounts_for_each_source() {
    let mut id = 200;
    for source in MatrixSource::ALL {
        for route in 0..ROUTES {
            let (target, amount) = (matrix_target(source, route), matrix_amount(source, route));
            assert_eq!((target, amount), (id, id + 1));
            assert_eq!(param(target).kind, Kind::Target);
            assert_eq!(param(target).default, 0.0, "no target");
            assert_eq!((param(amount).min, param(amount).max), (-1.0, 1.0));
            for id in [target, amount] {
                let name = param(id).name.to_lowercase();
                assert!(name.starts_with(source.name()), "{name}");
                assert!(name.ends_with(&(route + 1).to_string()), "{name}");
            }

            let value = |id| match id {
                _ if id == target => 11.0,
                _ if id == amount => -0.25,
                _ => param(id).default,
            };
            let mut expected = Matrix::default();
            expected.0[source as usize][route] = Route {
                target: Target::FmDepth,
                amount: -0.25,
            };
            assert_eq!(patch(value).matrix, expected);
            id += 2;
        }
    }
    assert_eq!(patch(|id| param(id).default).matrix, Matrix::default());
}

/// Hosts know them by these, and projects hold their values, so none of it ever changes.
#[test]
fn the_parameters_of_the_lfo_are_frozen() {
    let expected = [
        (LFO_ON, 120, "LFO On", 1.0, 1.0, true),
        (LFO_SHAPE, 121, "LFO Shape", 3.0, 0.0, true),
        (LFO_RATE, 122, "LFO Rate", 1.0, hz_to_lfo(5.0), false),
        (LFO_SYNC, 123, "LFO Sync", 1.0, 0.0, true),
        (LFO_SYNCED_RATE, 124, "LFO Synced Rate", 21.0, 12.0, true),
        (LFO_AMOUNT, 125, "LFO Amount", 1.0, 0.0, false),
        (LFO_PHASE, 126, "LFO Phase", 360.0, 0.0, false),
        (LFO_FADE_IN, 127, "LFO Fade In", 1.0, 0.0, false),
        (LFO_TARGET, 128, "LFO Target", 31.0, 1.0, true),
        (LFO_STEPS_ON, 129, "LFO Steps On", 1.0, 0.0, true),
        (LFO_STEP_COUNT, 130, "LFO Step Count", 16.0, 16.0, true),
        (LFO_RANDOM, 147, "LFO Random", 15.0, 0.0, true),
        (LFO_TARGET_2, 148, "LFO Target 2", 31.0, 0.0, true),
        (LFO_AMOUNT_2, 149, "LFO Amount 2", 1.0, 0.0, false),
    ];
    for (id, number, name, max, default, stepped) in expected {
        let def = param(id);
        assert_eq!((id, def.name, def.module), (number, name, "LFO"));
        // Of these only the amounts go both ways.
        let min = match id {
            LFO_AMOUNT | LFO_AMOUNT_2 => -1.0,
            LFO_STEP_COUNT => 1.0,
            _ => 0.0,
        };
        assert_eq!((def.min, def.max), (min, max), "{name}");
        assert!((def.default - default).abs() < 1e-12, "{name}");
        assert_eq!(def.kind.is_stepped(), stepped, "{name}");
    }
    assert_eq!(LFO_STEP_BASE, 131);
    for step in 0..MAX_STEPS {
        let def = param(LFO_STEP_BASE + step);
        assert_eq!(def.name, format!("LFO Step {}", step + 1));
        assert_eq!((def.module, def.kind), ("LFO", Kind::SignedPercent));
        assert_eq!((def.min, def.max, def.default), (-1.0, 1.0, 0.0));
    }
    let own = PARAMS.iter().filter(|def| (120..150).contains(&def.id));
    assert_eq!(own.count(), expected.len() + MAX_STEPS);
}

#[test]
fn the_filters_parameters_never_change() {
    use Kind::*;
    let expected = [
        (FILTER_ON, 150, "Filter On", 0.0, 1.0, 0.0, Switch),
        (FILTER_TYPE, 151, "Filter Type", 0.0, 3.0, 0.0, FilterType),
        (
            FILTER_FREQUENCY,
            152,
            "Filter Frequency",
            0.0,
            1.0,
            hz_to_cutoff(1000.0),
            Cutoff,
        ),
        (
            FILTER_RESONANCE,
            153,
            "Filter Resonance",
            0.0,
            1.0,
            0.0,
            Percent,
        ),
        (FILTER_DRIVE, 154, "Filter Drive", 0.0, 1.0, 0.0, Percent),
        (
            FILTER_ENVELOPE,
            155,
            "Filter Envelope",
            -1.0,
            1.0,
            0.0,
            SignedPercent,
        ),
        (FILTER_ATTACK, 156, "Filter Attack", 0.0, 1.0, 0.1, Time),
        (FILTER_DECAY, 157, "Filter Decay", 0.0, 1.0, 0.416, Time),
        (
            FILTER_SUSTAIN,
            158,
            "Filter Sustain",
            0.0,
            1.0,
            0.6,
            Percent,
        ),
        (FILTER_RELEASE, 159, "Filter Release", 0.0, 1.0, 0.35, Time),
        (FILTER_STEEP, 160, "Filter 24 dB", 0.0, 1.0, 0.0, Switch),
        (
            FILTER_LADDER,
            161,
            "Filter Ladder",
            0.0,
            LAST_LADDER,
            0.0,
            Ladder,
        ),
        (
            FILTER_SATURATION,
            162,
            "Filter Saturation",
            0.0,
            1.0,
            0.0,
            Percent,
        ),
        (
            FILTER_SATURATION_CURVE,
            163,
            "Filter Saturation Curve",
            0.0,
            LAST_SATURATION_CURVE,
            1.0,
            SaturationCurve,
        ),
    ];
    for (constant, id, name, min, max, default, kind) in expected {
        let def = param(id);
        assert_eq!(constant, id);
        assert_eq!((def.name, def.module), (name, "Filter"));
        assert_eq!((def.min, def.max, def.kind), (min, max, kind), "{name}");
        assert!((def.default - default).abs() < 1e-12, "{name}");
    }
}

#[test]
fn the_parameters_of_playing_never_change() {
    use Kind::*;
    let expected = [
        (VOICE_MODE, 250, "Voice Mode", 2.0, 0.0, VoiceMode),
        (GLIDE_TIME, 251, "Glide Time", 1.0, 0.0, GlideTime),
        (GLIDE_ALWAYS, 252, "Glide Always", 1.0, 0.0, Switch),
    ];
    for (constant, id, name, max, default, kind) in expected {
        let def = param(id);
        assert_eq!(constant, id);
        assert_eq!((def.name, def.module), (name, "Playing"));
        assert_eq!((def.min, def.max, def.kind), (0.0, max, kind), "{name}");
        assert_eq!(def.default, default, "{name}");
        assert!(def.kind.is_stepped() != (kind == GlideTime), "{name}");
    }
}

#[test]
fn the_parameters_that_shape_the_whole_sound_never_change() {
    use Kind::*;
    let expected = [
        (SPREAD, 400, "Spread", 0.0, 1.0, 0.0, Percent),
        (TONE, 401, "Tone", -1.0, 1.0, 0.0, SignedPercent),
        (TRANSPOSE, 402, "Transpose", -48.0, 48.0, 0.0, Transpose),
        (PAN, 403, "Pan", -1.0, 1.0, 0.0, Pan),
        (KEY_PAN, 404, "Pan by Key", -1.0, 1.0, 0.0, SignedPercent),
        (RANDOM_PAN, 405, "Random Pan", 0.0, 1.0, 0.0, Percent),
        (SHAPER_ON, 406, "Shaper On", 0.0, 1.0, 0.0, Switch),
        (
            SHAPER_CURVE,
            407,
            "Shaper Curve",
            0.0,
            2.0,
            0.0,
            ShaperCurve,
        ),
        (SHAPER_DRIVE, 408, "Shaper Drive", 0.0, 1.0, 0.5, Percent),
        (SHAPER_MIX, 409, "Shaper Dry/Wet", 0.0, 1.0, 1.0, Percent),
        (VOICES, 410, "Voices", 1.0, 32.0, 16.0, Voices),
        (UNISON_VOICES, 411, "Unison Voices", 1.0, 8.0, 1.0, Voices),
        (UNISON_DETUNE, 412, "Unison Detune", 0.0, 100.0, 20.0, Cents),
        (UNISON_WIDTH, 413, "Unison Width", 0.0, 1.0, 1.0, Percent),
        (
            VOLUME_BY_VELOCITY,
            414,
            "Volume by Velocity",
            0.0,
            1.0,
            1.0,
            Percent,
        ),
        (SOFT_TOP, 415, "Soft Top", 0.0, 1.0, 0.0, Switch),
        (
            UNISON_FIXED_START,
            416,
            "Unison Fixed Start",
            0.0,
            1.0,
            0.0,
            Switch,
        ),
    ];
    for (constant, id, name, min, max, default, kind) in expected {
        let def = param(id);
        assert_eq!(constant, id);
        assert_eq!((def.name, def.module), (name, "Global"));
        assert_eq!((def.min, def.max, def.kind), (min, max, kind), "{name}");
        assert_eq!(def.default, default, "{name}");
        let stepped = matches!(kind, Transpose | Switch | ShaperCurve | Voices);
        assert_eq!(def.kind.is_stepped(), stepped, "{name}");
    }
    let own = PARAMS.iter().filter(|def| (400..430).contains(&def.id));
    assert_eq!(own.count(), expected.len());
}
