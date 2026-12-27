//! The screen's main states, shared by the tests and the benchmark. The values are those of
//! the design's mockup, so pictures of the two can be laid side by side.

use asd4op_engine::env::{EnvParams, EnvShape, Looping};
use asd4op_engine::params::{
    ENV_BASE, FILTER_DRIVE, FILTER_ENV, FILTER_ENVELOPE, FILTER_FREQUENCY, FILTER_LADDER,
    FILTER_ON, FILTER_RESONANCE, FILTER_SATURATION, FILTER_SATURATION_CURVE, FILTER_TYPE,
    LFO_AMOUNT, LFO_TARGET, LFO_TARGET_2, OP_BASE, OP_SYNC, OP_WAVE_BASE, PITCH_LOOP_STEP,
    matrix_amount, matrix_target, param, time_to_ms,
};
use asd4op_engine::reach::Mover;
use asd4op_engine::wave::{sine_levels, starting_levels};
use asd4op_engine::{
    FilterPatch, FilterType, FmKind, Global, Lfo, LfoRate, LfoShape, Matrix, MatrixSource, NUM_OPS,
    OP_A, OP_B, OP_C, OpPatch, Patch, PitchEnvelope, Playing, Random, Route, Rules, Series, Shape,
    Shaper, ShaperCurve, Steps, Target, Unison, VoiceMode, Wave,
};
use asd4op_ui::{
    Accent, Button, Controls, Copying, Deletion, Display, Input, KeyboardView, Knob, Modifiers,
    Page, Played, Point, PointedBar, PointedKnob, PresetCategory, PresetField, PresetProblem,
    PresetSheet, PresetView, Readout, Readouts, SavePanel, Selection, SheetContent, TextField,
    View,
};
use std::time::Instant;

fn operator(ratio: f32, level: f32, env: [f32; 4], feedback: f32, phase: f32) -> OpPatch {
    let [attack_s, decay_s, sustain, release_s] = env;
    OpPatch {
        ratio,
        level,
        env: EnvParams {
            attack_s,
            decay_s,
            sustain,
            release_s,
        },
        feedback,
        phase,
        ..OpPatch::default()
    }
}

pub fn envelope() -> View {
    let mut readouts = Readouts::default();
    for (knob, position, text) in [
        (Knob::Attack, 0.06, "4.3 ms"),
        (Knob::Decay, 0.36, "933 ms"),
        (Knob::Sustain, 0.3, "30 %"),
        (Knob::Release, 0.3, "540 ms"),
        (Knob::Coarse, 0.125, "2"),
        (Knob::Fine, 0.0, "0"),
        (Knob::Frequency, 0.5, "44.7 Hz"),
        (Knob::Multiplier, 0.5, "× 1"),
        (Knob::Level, 0.66, "−7.2 dB"),
        (Knob::LevelByVelocity, 0.5, "0 %"),
        (Knob::LevelByKey, 0.5, "0 %"),
        (Knob::Feedback, 0.2, "20 %"),
        (Knob::Phase, 0.0, "0°"),
        (Knob::Sync, 0.0, "off"),
        (Knob::Fm, 0.0, "phase"),
        (Knob::VOLUME, 0.72, "−13.4 dB"),
        (Knob::VOLUME_BY_VELOCITY, 1.0, "100 %"),
        (Knob::GLIDE, 0.0, "0.0 ms"),
        (Knob::TONE, 0.5, "0 %"),
        (Knob::SPREAD, 0.0, "0 %"),
        (Knob::ByVelocity, 0.5, "0 %"),
        (Knob::ByKey, 0.5, "0 %"),
        (Knob::ENVELOPE_TIME, 0.667, "100 %"),
    ] {
        readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    View {
        patch: Patch {
            ops: [
                operator(1.0, 1.0, [0.02, 2.5, 0.7, 1.82], 0.0, 0.0),
                operator(2.0, 0.66, [0.004_32, 0.933, 0.3, 0.54], 0.2, 0.0),
                operator(3.5, 0.8, [0.54, 2.21, 0.4, 3.33], 0.0, 90.0),
                operator(7.0, 0.45, [0.001_28, 0.213, 0.12, 0.16], 0.3, 0.0),
            ],
            algorithm: 3,
            gain: 0.21,
            lfo: Lfo::default(),
            pitch_envelope: PitchEnvelope::default(),
            matrix: Matrix::default(),
            filter: FilterPatch::default(),
            playing: Playing::default(),
            global: Global::default(),
            envelope_time: 1.0,
            rules: Rules::default(),
        },
        drawn: [sine_levels(); NUM_OPS],
        phases: [[0.0; 64]; NUM_OPS],
        bar: None,
        step: None,
        point: Vec::new(),
        copying: None,
        pointed: None,
        selected: OP_B,
        display: Display::Envelope,
        targets: None,
        choosing: None,
        colours_open: false,
        version: "1.2.3",
        shows_address: false,
        accent: Accent::Acid,
        readouts,
        filter_envelope: false,
        keyboard: None,
        presets: PresetView {
            current: Some("glass bell".to_string()),
            can_save: true,
            ..PresetView::default()
        },
    }
}

/// A sound that was copied from one operator to all others.
pub fn equal_envelopes() -> View {
    let mut view = envelope();
    view.patch.ops = [view.patch.ops[OP_B]; NUM_OPS];
    view
}

/// An operator whose ratio is not a whole one: between its knobs stands what they make together.
pub fn fine() -> View {
    let mut view = envelope();
    let op = &mut view.patch.ops[view.selected];
    (op.fine, op.ratio) = (1.498, 2.996);
    view.readouts[Knob::Fine] = Readout {
        position: 0.498,
        text: "498".to_string(),
    };
    view
}

/// Operator A, which others modulate, on a fixed frequency, with B switched off.
pub fn fixed() -> View {
    let mut view = envelope();
    view.selected = OP_A;
    view.patch.ops[OP_A].fixed = true;
    view.patch.ops[OP_A].retrigger = false;
    view.patch.ops[OP_B].on = false;
    view.presets.changed = true;
    for (knob, position, text) in [
        (Knob::Attack, 0.1, "20 ms"),
        (Knob::Decay, 0.5, "2.50 s"),
        (Knob::Sustain, 0.7, "70 %"),
        (Knob::Release, 0.45, "1.82 s"),
        (Knob::Level, 1.0, "0.0 dB"),
        (Knob::Feedback, 0.0, "0 %"),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// Three operators reach the output, and the first of them is switched off.
pub fn operator_off() -> View {
    let mut view = envelope();
    view.patch.algorithm = 9;
    view.patch.ops[OP_A].on = false;
    view
}

pub fn algorithms() -> View {
    View {
        display: Display::Algorithms,
        ..envelope()
    }
}

/// The sound a new asd.4op starts with.
pub fn main() -> View {
    View {
        patch: Patch::default(),
        display: Display::Page(Page::Main),
        ..envelope()
    }
}

/// Spread is turned up, but notes have copies instead.
pub fn spread_in_unison() -> View {
    let mut view = main();
    view.patch.global.spread = 0.6;
    view.patch.global.unison.voices = 7;
    view.readouts[Knob::SPREAD] = Readout {
        position: 0.6,
        text: "60 %".to_string(),
    };
    view
}

/// One voice, whose notes all glide in a quarter of a second.
pub fn playing() -> View {
    let mut view = main();
    view.patch.playing = Playing {
        mode: VoiceMode::Legato,
        glide_s: 0.2592,
        glide_always: true,
    };
    view.readouts[Knob::GLIDE] = Readout {
        position: 0.6,
        text: "259.2 ms".to_string(),
    };
    view
}

/// A kick: from far above the note in three falls onto it, whatever the length of the note.
pub fn pitch() -> View {
    let mut view = View {
        display: Display::Page(Page::Pitch),
        ..main()
    };
    view.patch.pitch_envelope = PitchEnvelope {
        initial: 96.0,
        amount: 60.0,
        sustain: 12.0,
        end: 0.0,
        attack_s: 0.003,
        decay_s: 0.04,
        release_s: 0.06,
        decay_curve: 0.4,
        release_curve: 0.4,
        ..PitchEnvelope::default()
    };
    for (knob, position, text) in [
        (Knob::PITCH_ATTACK, 0.111, "3.0 ms"),
        (Knob::PITCH_DECAY, 0.211, "40.0 ms"),
        (Knob::PITCH_SUSTAIN, 0.5625, "+12.0 st"),
        (Knob::PITCH_RELEASE, 0.234, "60.0 ms"),
        (Knob::PITCH_BY_VELOCITY, 0.5, "0 %"),
        (Knob::PITCH_BY_KEY, 0.5, "0 %"),
        (Knob::PITCH_INITIAL, 1.0, "+96.0 st"),
        (Knob::PITCH_AMOUNT, 1.0, "+60.0 st"),
        (Knob::PITCH_END, 0.5, "0.0 st"),
        (Knob::PITCH_TARGET, 0.0, "all"),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// A movement of a semitone around the note, on every eighth of the song.
pub fn pitch_small() -> View {
    let mut view = pitch();
    view.patch.pitch_envelope = PitchEnvelope {
        initial: -0.5,
        amount: 1.0,
        sustain: -1.0,
        end: 0.5,
        attack_s: 0.05,
        decay_s: 0.4,
        release_s: 0.3,
        decay_curve: 0.0,
        looping: Looping::Synced(0.5),
        ..PitchEnvelope::default()
    };
    for (knob, position, text) in [
        (Knob::PITCH_ATTACK, 0.224, "50.0 ms"),
        (Knob::PITCH_DECAY, 0.376, "400.0 ms"),
        (Knob::PITCH_SUSTAIN, 0.495, "−1.0 st"),
        (Knob::PITCH_RELEASE, 0.35, "300.0 ms"),
        (Knob::PITCH_INITIAL, 0.497, "−0.5 st"),
        (Knob::PITCH_AMOUNT, 0.508, "+1.0 st"),
        (Knob::PITCH_END, 0.503, "+0.5 st"),
        (
            Knob::OfPage {
                param: PITCH_LOOP_STEP,
                name: "length",
            },
            15.0 / 21.0,
            "1/8",
        ),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

pub fn matrix() -> View {
    let mut view = View {
        display: Display::Page(Page::Matrix),
        ..envelope()
    };
    for source in MatrixSource::ALL {
        let (first, second) = match source {
            MatrixSource::Velocity => ((Target::LevelA, 60), (Target::Feedback, 28)),
            MatrixSource::Key => ((Target::PitchB, 40), (Target::None, 0)),
            MatrixSource::Aftertouch => ((Target::LevelB, 24), (Target::None, 0)),
            MatrixSource::Bend => ((Target::Pitch, 100), (Target::Volume, -100)),
            MatrixSource::ModWheel => ((Target::FmDepth, 50), (Target::LevelC, -30)),
        };
        for (route, (target, percent)) in [first, second].into_iter().enumerate() {
            let amount = percent as f32 / 100.0;
            view.patch.matrix.0[source as usize][route] = Route { target, amount };
            let knob = Knob::OfPage {
                param: matrix_amount(source, route),
                name: "amount",
            };
            view.readouts[knob] = Readout {
                position: (amount + 1.0) / 2.0,
                text: match percent {
                    1.. => format!("+{percent} %"),
                    _ => format!("{percent} %").replace('-', "−"),
                },
            };
        }
    }
    view
}

/// A sine on operator B's level.
pub fn lfo() -> View {
    let mut view = main();
    view.display = Display::Page(Page::Lfo);
    view.patch.lfo = Lfo {
        amount: 0.6,
        target: Target::LevelB,
        ..Lfo::default()
    };
    for (knob, position, text) in [
        (Knob::LFO_RATE, 0.8, "5.00 Hz"),
        (Knob::LFO_SYNCED_RATE, 0.57, "1/4"),
        (Knob::LFO_AMOUNT, 0.8, "+60 %"),
        (Knob::LFO_AMOUNT_2, 0.5, "0 %"),
        (Knob::LFO_PHASE, 0.0, "0°"),
        (Knob::LFO_FADE_IN, 0.35, "300.1 ms"),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// Half open, with an envelope that opens it further.
pub fn filter() -> View {
    let mut view = View {
        display: Display::Page(Page::Filter),
        ..envelope()
    };
    view.patch.filter = FilterPatch {
        on: true,
        hz: 2190.0,
        resonance: 0.35,
        drive: 0.1,
        envelope: 0.3,
        ..FilterPatch::default()
    };
    for (knob, position, text) in [
        (Knob::FILTER_ATTACK, 0.1, "2.0 ms"),
        (Knob::FILTER_DECAY, 0.416, "599 ms"),
        (Knob::FILTER_SUSTAIN, 0.6, "60 %"),
        (Knob::FILTER_RELEASE, 0.35, "300 ms"),
        (Knob::FILTER_FREQUENCY, 0.68, "2.19 kHz"),
        (Knob::FILTER_RESONANCE, 0.35, "35 %"),
        (Knob::FILTER_DRIVE, 0.1, "10 %"),
        (Knob::FILTER_SATURATION, 0.0, "0 %"),
        (Knob::FILTER_ENVELOPE, 0.65, "+30 %"),
        (Knob::FILTER_BY_VELOCITY, 0.5, "0 %"),
        (Knob::FILTER_BY_KEY, 0.5, "0 %"),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

fn moved_by(mut view: View, routes: &[(MatrixSource, usize, Target, f32)]) -> View {
    for (source, route, target, amount) in routes {
        view.patch.matrix.0[*source as usize][*route] = Route {
            target: *target,
            amount: *amount,
        };
    }
    view
}

/// The mod wheel opens the filter. Nothing else is moved.
pub fn range() -> View {
    let routes = [(MatrixSource::ModWheel, 0, Target::FilterFrequency, 0.4)];
    moved_by(filter(), &routes)
}

/// The LFO moves B's level up, as far as it goes, and down.
pub fn range_both_ways() -> View {
    let mut view = envelope();
    view.patch.lfo = Lfo {
        amount: 0.4,
        target: Target::LevelB,
        ..Lfo::default()
    };
    view
}

/// The LFO's steps on A's ratio, up from 3 to 14.
pub fn range_of_a_ratio() -> View {
    let mut view = envelope();
    view.selected = OP_A;
    view.patch.ops[OP_A].ratio = 3.0;
    view.patch.lfo = riff();
    view.readouts[Knob::Coarse] = Readout {
        position: 3.0 / 16.0,
        text: "3".to_string(),
    };
    view.pointed = Some(PointedKnob {
        knob: Knob::Coarse,
        mover: None,
        dragged: false,
    });
    view
}

/// From a ratio of 3 to 5, 6, 9 and 14, a sixteenth each.
fn riff() -> Lfo {
    let mut steps = Steps {
        on: true,
        ..Steps::default()
    };
    let levels = [
        0.0, 0.12, 0.19, 0.38, 0.0, 0.69, 0.19, 0.12, 0.0, 0.38, -0.12, 0.69, 0.0, 0.19, 0.12, 0.38,
    ];
    steps.levels = levels;
    Lfo {
        steps,
        rate: LfoRate::Synced { beats: 0.25 },
        amount: 1.0,
        target: Target::RatioA,
        ..Lfo::default()
    }
}

/// Four sources on the filter's frequency, two of which lead to the same place, and one on its
/// resonance.
pub fn range_several() -> View {
    let mut view = moved_by(
        filter(),
        &[
            (MatrixSource::Velocity, 0, Target::FilterFrequency, 0.2),
            (MatrixSource::Aftertouch, 0, Target::FilterFrequency, 0.2),
            (MatrixSource::ModWheel, 0, Target::FilterFrequency, -0.7),
            (MatrixSource::ModWheel, 1, Target::Resonance, -0.2),
        ],
    );
    view.patch.lfo = Lfo {
        amount: 0.3,
        target: Target::FilterFrequency,
        ..Lfo::default()
    };
    view
}

/// The same with the pointer on the frequency's dial.
pub fn range_pointer_on_knob() -> View {
    View {
        pointed: Some(PointedKnob {
            knob: Knob::FILTER_FREQUENCY,
            mover: None,
            dragged: false,
        }),
        ..range_several()
    }
}

/// The same with the pointer on the end of the aftertouch.
pub fn range_pointer_on_end() -> View {
    View {
        pointed: Some(PointedKnob {
            knob: Knob::FILTER_FREQUENCY,
            mover: Some(Mover::Matrix(MatrixSource::Aftertouch, 0)),
            dragged: false,
        }),
        ..range_several()
    }
}

/// B's envelope starts above nothing, curves, ends above nothing, and loops in time with the
/// song; its times grow shorter with the velocity.
pub fn shaped() -> View {
    let mut view = envelope();
    view.patch.ops[OP_B].env_shape = EnvShape {
        initial: 0.3,
        peak: 0.9,
        end: 0.15,
        attack_curve: 0.6,
        decay_curve: -0.5,
        release_curve: 0.4,
        looping: Looping::Synced(0.25),
        time_by_velocity: 0.4,
        time_by_key: 0.0,
    };
    view.patch.ops[OP_B].env.sustain = 0.5;
    for (knob, position, text) in [
        (Knob::Sustain, 0.5, "50 %"),
        (Knob::ByVelocity, 0.7, "+40 %"),
        (
            Knob::OfPage {
                param: ENV_BASE[OP_B] + 8,
                name: "length",
            },
            18.0 / 21.0,
            "1/16",
        ),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// The filter's envelope, which loops by the beat and is longer on low keys.
pub fn filter_envelope() -> View {
    let mut view = filter();
    view.filter_envelope = true;
    view.patch.filter.env = EnvParams {
        attack_s: 0.08,
        decay_s: 0.4,
        sustain: 0.35,
        release_s: 0.9,
    };
    view.patch.filter.env_shape = EnvShape {
        decay_curve: 0.4,
        looping: Looping::Beats(1.5),
        time_by_key: 0.5,
        ..EnvShape::default()
    };
    for (knob, position, text) in [
        (Knob::FILTER_ATTACK, 0.37, "80.0 ms"),
        (Knob::FILTER_DECAY, 0.38, "400.0 ms"),
        (Knob::FILTER_SUSTAIN, 0.35, "35 %"),
        (Knob::FILTER_RELEASE, 0.46, "900.0 ms"),
        (Knob::FILTER_BY_KEY, 0.75, "+50 %"),
        (
            Knob::OfPage {
                param: ENV_BASE[FILTER_ENV] + 7,
                name: "length",
            },
            0.573,
            "1.50 beats",
        ),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// A square in time with the song, switched off.
pub fn lfo_synced_and_off() -> View {
    let mut view = lfo();
    view.patch.lfo.on = false;
    view.patch.lfo.shape = LfoShape::Square;
    view.patch.lfo.rate = LfoRate::Synced { beats: 1.0 };
    view
}

/// Sixteen steps on A's ratio, a sixteenth each, with the pointer on one of them.
pub fn lfo_steps() -> View {
    let mut view = lfo();
    view.patch.lfo = riff();
    view.step = Some(5);
    for (knob, position, text) in [
        (Knob::LFO_SYNCED_RATE, 18.0 / 21.0, "1/16"),
        (Knob::LFO_STEPS, 1.0, "16"),
        (Knob::LFO_AMOUNT, 1.0, "+100 %"),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// Five steps at a rate of their own.
pub fn lfo_steps_free() -> View {
    let mut view = lfo_steps();
    view.patch.lfo.rate = LfoRate::Free { hz: 5.0 };
    view.patch.lfo.steps.count = 5;
    view.step = None;
    view.readouts[Knob::LFO_STEPS] = Readout {
        position: 4.0 / 15.0,
        text: "5".to_string(),
    };
    view
}

/// Sample and hold in time with the song on the filter, and a little on the volume.
pub fn lfo_held() -> View {
    let mut view = lfo();
    view.patch.filter.on = true;
    view.patch.lfo = Lfo {
        random: Some(Random::Held),
        rate: LfoRate::Synced { beats: 0.25 },
        amount: 0.8,
        target: Target::FilterFrequency,
        second: Route {
            target: Target::Volume,
            amount: -0.2,
        },
        ..Lfo::default()
    };
    for (knob, position, text) in [
        (Knob::LFO_SYNCED_RATE, 18.0 / 21.0, "1/16"),
        (Knob::LFO_AMOUNT, 0.9, "+80 %"),
        (Knob::LFO_AMOUNT_2, 0.4, "−20 %"),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// Smooth noise at a rate of its own, whose second target is off.
pub fn lfo_smooth() -> View {
    let mut view = lfo_held();
    view.patch.filter.on = false;
    view.patch.lfo.random = Some(Random::Smooth);
    view.patch.lfo.rate = LfoRate::Free { hz: 5.0 };
    let routes = view.patch.lfo.routes();
    view.patch.lfo.second = routes[0];
    (view.patch.lfo.target, view.patch.lfo.amount) = (routes[1].target, routes[1].amount);
    let own = view.readouts[Knob::LFO_AMOUNT].clone();
    view.readouts[Knob::LFO_AMOUNT] = view.readouts[Knob::LFO_AMOUNT_2].clone();
    view.readouts[Knob::LFO_AMOUNT_2] = own;
    view
}

/// The sheet is open for the LFO's second target.
pub fn lfo_choosing() -> View {
    let mut view = lfo_held();
    view.targets = Some(Target::Volume);
    view.choosing = Some(LFO_TARGET_2);
    view
}

/// A saw upside down, which climbs from beat to beat.
pub fn lfo_rising() -> View {
    let mut view = lfo();
    view.patch.lfo = Lfo {
        shape: LfoShape::Saw,
        rate: LfoRate::Synced { beats: 1.0 },
        amount: -0.8,
        target: Target::Volume,
        ..Lfo::default()
    };
    view.readouts[Knob::LFO_AMOUNT] = Readout {
        position: 0.1,
        text: "−80 %".to_string(),
    };
    view
}

/// Switched off, with another type and the steep slope.
pub fn filter_off() -> View {
    let mut view = filter();
    view.patch.filter.on = false;
    view.patch.filter.filter_type = FilterType::Band;
    view.patch.filter.steep = true;
    view.patch.filter.envelope = 0.0;
    view.readouts[Knob::FILTER_ENVELOPE] = Readout {
        position: 0.5,
        text: "0 %".to_string(),
    };
    view
}

/// The filter page with these values, as the controls show it.
fn filter_with(values: &[(usize, f64)]) -> View {
    let values = [values, &[(FILTER_ON, 1.0)]].concat();
    let (controls, value) = changed(on_page(Page::Filter), &values);
    controls.view(&value)
}

/// A ladder of four poles, below where it would sound by itself, and an envelope that opens it.
pub fn ladder() -> View {
    filter_with(&[
        (FILTER_LADDER, 4.0),
        (FILTER_FREQUENCY, 0.52),
        (FILTER_RESONANCE, 0.5),
        (FILTER_DRIVE, 0.25),
        (FILTER_ENVELOPE, 0.3),
    ])
}

/// So much resonance that the ladder makes a tone of its own.
pub fn ladder_sounding() -> View {
    filter_with(&[
        (FILTER_LADDER, 4.0),
        (FILTER_FREQUENCY, 0.56),
        (FILTER_RESONANCE, 0.9),
    ])
}

/// The saturation with its curve, which works while the filter is off.
pub fn saturation() -> View {
    filter_with(&[(FILTER_ON, 0.0), (FILTER_SATURATION, 0.45)])
}

/// Poles and a curve that only a newer asd.4op knows. The filter plays as a high-pass, and the curve is
/// warm.
pub fn filter_unknown() -> View {
    filter_with(&[
        (FILTER_TYPE, 1.0),
        (FILTER_LADDER, 7.0),
        (FILTER_SATURATION, 0.3),
        (FILTER_SATURATION_CURVE, 9.0),
    ])
}

/// The sheet of targets over a page.
pub fn targets() -> View {
    View {
        targets: Some(Target::LevelB),
        ..main()
    }
}

pub fn colours() -> View {
    View {
        colours_open: true,
        accent: Accent::Violet,
        ..envelope()
    }
}

/// The same over the topmost operator there is, and the browser could not be opened.
pub fn downloads_address() -> View {
    let mut view = View {
        shows_address: true,
        accent: Accent::Acid,
        ..colours()
    };
    view.patch.algorithm = 1;
    view
}

/// The second of three pages, with the current preset on it.
pub fn presets() -> View {
    let names = [
        "fog",
        "glass bell",
        "hollow",
        "iron",
        "a name too long for its tile",
        "kick",
        "low choir",
        "marimba",
        "night bus",
        "organ",
        "pluck",
        "rain",
    ];
    let mut view = View {
        display: Display::Presets,
        ..envelope()
    };
    view.presets.sheet = PresetSheet {
        names: names.map(String::from).to_vec(),
        page: 1,
        pages: 3,
        content: SheetContent::Category(PresetCategory::All),
        has_own: true,
        ..PresetSheet::default()
    };
    view
}

/// The same page, on which most are factory sounds. The current one is of the user.
pub fn presets_factory() -> View {
    let mut view = presets();
    let own = ["glass bell", "kick", "night bus"];
    let sheet = &mut view.presets.sheet;
    sheet.factory = sheet.names.clone();
    sheet.factory.retain(|name| !own.contains(&name.as_str()));
    view
}

/// The first page, where the sound of a new asd.4op comes first and is the one that plays.
pub fn presets_first_page() -> View {
    let mut view = presets_factory();
    view.presets.current = None;
    let sheet = &mut view.presets.sheet;
    sheet.new_sound = true;
    sheet.names.pop();
    sheet.page = 0;
    view
}

/// All presets of one kind, for a user without any of their own.
pub fn presets_kind() -> View {
    let names = [
        "lead bright swarm",
        "lead hard stab",
        "lead harmonic steps",
        "lead hopping fm riff",
        "lead singing glide",
        "lead squelch seesaw",
        "lead sync steps",
        "lead talking growl",
        "lead two vowels",
        "lead warm saws",
        "lead wild saws",
    ];
    let mut view = presets();
    view.presets.current = Some("lead hard stab".to_string());
    let sheet = &mut view.presets.sheet;
    sheet.names = names.map(String::from).to_vec();
    sheet.factory = sheet.names.clone();
    sheet.content = SheetContent::Category(PresetCategory::Kind("lead"));
    sheet.current_category = Some(PresetCategory::Kind("lead"));
    sheet.has_own = false;
    (sheet.page, sheet.pages) = (0, 1);
    view
}

/// The categories, for a user without presets who plays a factory sound.
pub fn presets_overview() -> View {
    let mut view = presets_kind();
    let sheet = &mut view.presets.sheet;
    sheet.content = SheetContent::Overview;
    sheet.names.clear();
    sheet.factory.clear();
    view
}

/// The categories, for a user who plays a preset of their own that is of no kind.
pub fn presets_overview_mine() -> View {
    let mut view = presets_overview();
    view.presets.current = Some("glass bell".to_string());
    let sheet = &mut view.presets.sheet;
    sheet.has_own = true;
    sheet.current_category = Some(PresetCategory::Mine);
    view
}

/// A preset has just replaced a sound with changes.
pub fn way_back() -> View {
    let mut view = envelope();
    view.presets.current = Some("hollow".to_string());
    view.presets.way_back = true;
    view
}

/// The presets found for the text in the search.
fn searched(text: &str, names: &[&str]) -> View {
    let mut view = presets();
    view.presets.sheet = PresetSheet {
        new_sound: text.is_empty(),
        names: names.iter().map(|name| name.to_string()).collect(),
        factory: Vec::new(),
        page: 0,
        pages: 1,
        content: if text.is_empty() {
            SheetContent::Category(PresetCategory::All)
        } else {
            SheetContent::Found
        },
        current_category: None,
        has_own: !names.is_empty(),
        search: PresetField {
            text: text.to_string(),
            typing: true,
            selected: false,
        },
        problem: None,
    };
    view
}

pub fn presets_found() -> View {
    searched("be", &["bell", "berry bass", "glass bell", "tin bell"])
}

pub fn presets_not_found() -> View {
    searched("widest words of a search", &[])
}

/// A new asd.4op whose user has yet to save something and is about to search.
pub fn no_presets() -> View {
    let mut view = searched("", &[]);
    view.presets.current = None;
    view
}

/// "save" has just been pressed for a changed sound.
pub fn saving() -> View {
    let mut view = main();
    view.presets.changed = true;
    view.presets.saving = Some(SavePanel {
        name: PresetField {
            text: "glass bell".to_string(),
            typing: true,
            selected: true,
        },
        replaces: true,
        deletion: Deletion::Offered,
        problem: None,
    });
    view
}

/// Another name, too long for the field, that could not be saved, over the sheet of presets.
pub fn saving_failed() -> View {
    let mut view = presets();
    view.presets.changed = true;
    view.presets.saving = Some(SavePanel {
        name: PresetField {
            text: "WIDE WIDE WIDE WIDE WIDE".to_string(),
            typing: true,
            selected: false,
        },
        replaces: false,
        deletion: Deletion::Sure,
        problem: Some(PresetProblem::BadName),
    });
    view
}

/// B's wave, a saw of 23 partials.
pub fn wave() -> View {
    let mut view = View {
        display: Display::Wave,
        ..envelope()
    };
    view.patch.ops[OP_B].wave = Wave {
        shape: Shape::Saw,
        harmonics: 23,
        ..Wave::default()
    };
    view.readouts[Knob::Harmonics] = Readout {
        position: 0.4,
        text: "23".to_string(),
    };
    view
}

/// B's wave drawn from the partials of a saw, of which it plays the odd ones up to 32. The
/// pointer is on the fifth bar.
pub fn drawn() -> View {
    let mut view = wave();
    view.patch.ops[OP_B].wave = Wave {
        shape: Shape::Drawn,
        partials: 32,
        series: Series::Odd,
        ..Wave::default()
    };
    view.drawn[OP_B] = starting_levels(Shape::Saw);
    for (knob, position, text) in [(Knob::Partials, 0.5, "32"), (Knob::Series, 0.5, "odd")] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view.bar = Some(PointedBar {
        place: 4,
        value: "20.0 %".to_string(),
        typing: None,
    });
    view
}

/// The partials of a triangle with the phases that give it its corners, turned back by 30 degrees.
pub fn drawn_phases() -> View {
    let mut view = drawn();
    view.bar = None;
    view.drawn[OP_B] = starting_levels(Shape::Triangle);
    let turned = |n: usize| if n % 4 == 3 { 180 } else { 0 } + 360 * 64 - 30 * n;
    view.phases[OP_B] = std::array::from_fn(|place| (turned(place + 1) % 360) as f32);
    view
}

/// The same, with the level of the third bar being typed, and every bar as high as it gets.
pub fn drawn_typed() -> View {
    let mut view = drawn();
    view.drawn[OP_B] = [1.0; 64];
    view.bar = Some(PointedBar {
        place: 2,
        value: "100.0 %".to_string(),
        typing: Some(TextField {
            text: "62.5".to_string(),
            selected: false,
        }),
    });
    view
}

/// B is a sine, which has no settings of its own, and is off.
pub fn sine_off() -> View {
    let mut view = wave();
    view.patch.ops[OP_B].wave = Wave::default();
    view.patch.ops[OP_B].on = false;
    view
}

/// B raises the frequency of A.
pub fn fm_up() -> View {
    let mut view = wave();
    view.patch.ops[OP_B].fm = FmKind::Up;
    view.readouts[Knob::Fm].text = "up".to_string();
    view
}

/// B acts on A in a way that only a newer asd.4op knows, in the fullest row of knobs.
pub fn fm_unknown() -> View {
    let mut view = drawn();
    view.readouts[Knob::Fm].text = "phase (3)".to_string();
    view
}

/// The screen of a new asd.4op after some values were changed, as its controls show it.
fn changed(selection: Selection, values: &[(usize, f64)]) -> (Controls, impl Fn(usize) -> f64) {
    let values = values.to_vec();
    let mut controls = Controls::new(Accent::Acid);
    controls.select(selection);
    let value = move |id| {
        let own = values.iter().find(|(own, _)| *own == id);
        own.map_or(param(id).default, |(_, value)| *value)
    };
    (controls, value)
}

fn on_page(page: Page) -> Selection {
    Selection {
        page: Some(page),
        ..Selection::default()
    }
}

/// A is a saw that C starts again.
pub fn synced() -> View {
    let selection = Selection {
        wave: true,
        ..Selection::default()
    };
    let values = [(OP_WAVE_BASE[OP_A], 1.0), (OP_SYNC[OP_A], 3.0)];
    let (controls, value) = changed(selection, &values);
    controls.view(&value)
}

/// C and D are at level 0, so nothing passes their wires.
pub fn new_sound() -> View {
    let (controls, value) = changed(Selection::default(), &[]);
    controls.view(&value)
}

/// Four sources of a new sound whose targets do nothing, each for a reason of its own, and one that
/// is heard.
pub fn dead_routes() -> View {
    let routes = [
        (MatrixSource::Velocity, Target::LevelB, 0.4),
        (MatrixSource::Key, Target::PitchC, 0.3),
        (MatrixSource::Aftertouch, Target::UnisonWidth, -0.6),
        (MatrixSource::Bend, Target::RatioB, 0.02),
        (MatrixSource::ModWheel, Target::FilterFrequency, -0.5),
    ];
    let mut values = vec![
        (matrix_target(MatrixSource::ModWheel, 1), 6.0),
        (matrix_amount(MatrixSource::ModWheel, 1), 1.0),
    ];
    for (source, target, amount) in routes {
        values.push((matrix_target(source, 0), target.number().into()));
        values.push((matrix_amount(source, 0), amount));
    }
    let (controls, value) = changed(on_page(Page::Matrix), &values);
    controls.view(&value)
}

/// The LFO is set to the filter, which is off.
pub fn dead_lfo() -> View {
    let target = Target::FilterFrequency.number().into();
    let values = [(LFO_TARGET, target), (LFO_AMOUNT, 0.6)];
    let (controls, value) = changed(on_page(Page::Lfo), &values);
    controls.view(&value)
}

/// The peak of A's envelope has been dragged down to 80 %.
pub fn dragged_point() -> View {
    let values = [(ENV_BASE[OP_A] + 1, 0.8), (OP_BASE[OP_A] + 3, 0.22)];
    let (mut controls, value) = changed(Selection::default(), &values);
    let seconds = time_to_ms(0.22) / 1000.0;
    let peak = Point::new(308.0 + 390.0 * (seconds / 10.0).cbrt(), 137.2);
    let modifiers = Modifiers::default();
    controls.handle(
        Input::Press {
            at: peak,
            button: Button::Left,
            modifiers,
            time: Instant::now(),
        },
        &value,
    );
    controls.view(&value)
}

/// The pointer is on the sustain of the filter's envelope, beside whose title there is little room.
pub fn filter_point() -> View {
    let mut view = filter_envelope();
    view.point = vec![
        ("sustain", "35 %".to_string()),
        ("decay", "400.0 ms".to_string()),
    ];
    view
}

/// Wires from a full, a low and a silent modulator, and feedback that is heard and that is not.
pub fn feedback() -> View {
    let mut view = envelope();
    view.patch.algorithm = 4;
    let levels = [(1.0, 0.3), (1.0, 0.0), (0.25, 0.6), (0.0, 0.4)];
    for (op, (level, feedback)) in view.patch.ops.iter_mut().zip(levels) {
        op.level = level;
        op.feedback = feedback;
    }
    view
}

/// B on its way to C, to copy it there.
pub fn copying() -> View {
    let mut view = new_sound();
    view.copying = Some(Copying {
        from: OP_B,
        to: Some(OP_C),
        at: Point::new(158.0, 206.0),
    });
    view
}

pub fn all() -> [(&'static str, View); 70] {
    [
        ("envelope", envelope()),
        ("equal-envelopes", equal_envelopes()),
        ("wave", wave()),
        ("synced", synced()),
        ("fm-up", fm_up()),
        ("fm-unknown", fm_unknown()),
        ("drawn", drawn()),
        ("drawn-typed", drawn_typed()),
        ("drawn-phases", drawn_phases()),
        ("sine-off", sine_off()),
        ("shaped", shaped()),
        ("fine", fine()),
        ("fixed", fixed()),
        ("operator-off", operator_off()),
        ("algorithms", algorithms()),
        ("pitch", pitch()),
        ("pitch-small", pitch_small()),
        ("main", main()),
        ("playing", playing()),
        ("matrix", matrix()),
        ("lfo", lfo()),
        ("lfo-synced", lfo_synced_and_off()),
        ("lfo-rising", lfo_rising()),
        ("lfo-steps", lfo_steps()),
        ("lfo-steps-free", lfo_steps_free()),
        ("lfo-held", lfo_held()),
        ("lfo-smooth", lfo_smooth()),
        ("lfo-choosing", lfo_choosing()),
        ("filter", filter()),
        ("filter-off", filter_off()),
        ("ladder", ladder()),
        ("ladder-sounding", ladder_sounding()),
        ("saturation", saturation()),
        ("filter-unknown", filter_unknown()),
        ("global", global()),
        ("soft-top", soft_top()),
        ("fixed-start", fixed_start()),
        ("fixed-start-alone", fixed_start_alone()),
        ("spread-in-unison", spread_in_unison()),
        ("filter-envelope", filter_envelope()),
        ("range", range()),
        ("range-both-ways", range_both_ways()),
        ("range-of-a-ratio", range_of_a_ratio()),
        ("range-several", range_several()),
        ("range-pointer-on-knob", range_pointer_on_knob()),
        ("range-pointer-on-end", range_pointer_on_end()),
        ("targets", targets()),
        ("colours", colours()),
        ("downloads-address", downloads_address()),
        ("presets", presets()),
        ("presets-factory", presets_factory()),
        ("presets-first-page", presets_first_page()),
        ("presets-kind", presets_kind()),
        ("presets-overview", presets_overview()),
        ("presets-overview-mine", presets_overview_mine()),
        ("way-back", way_back()),
        ("presets-found", presets_found()),
        ("presets-not-found", presets_not_found()),
        ("saving", saving()),
        ("saving-failed", saving_failed()),
        ("no-presets", no_presets()),
        ("new-sound", new_sound()),
        ("dead-routes", dead_routes()),
        ("dead-lfo", dead_lfo()),
        ("dragged-point", dragged_point()),
        ("filter-point", filter_point()),
        ("feedback", feedback()),
        ("copying", copying()),
        ("keyboard", keyboard()),
        ("keyboard-played", keyboard_played()),
    ]
}

/// The shaper on, bending softly, an octave down, eight voices, a little to the left with
/// the high keys further right, and each note a little apart, in seven copies.
pub fn global() -> View {
    let mut view = View {
        display: Display::Page(Page::Global),
        ..envelope()
    };
    view.patch.global = Global {
        transpose: -12.0,
        voices: 8,
        pan: -0.2,
        key_pan: 0.3,
        random_pan: 0.25,
        shaper: Shaper {
            on: true,
            curve: ShaperCurve::Soft,
            drive: 0.6,
            mix: 0.8,
        },
        unison: Unison {
            voices: 7,
            detune: 35.0,
            width: 0.8,
            fixed_start: false,
        },
        ..Global::default()
    };
    for (knob, position, text) in [
        (Knob::SHAPER_DRIVE, 0.6, "60 %"),
        (Knob::SHAPER_MIX, 0.8, "80 %"),
        (Knob::TRANSPOSE, 0.375, "−12 st"),
        (Knob::VOICES, 7.0 / 31.0, "8"),
        (Knob::PAN, 0.4, "20 L"),
        (Knob::KEY_PAN, 0.65, "+30 %"),
        (Knob::RANDOM_PAN, 0.25, "25 %"),
        (Knob::UNISON_VOICES, 6.0 / 7.0, "7"),
        (Knob::UNISON_DETUNE, 0.35, "35.0 ct"),
        (Knob::UNISON_WIDTH, 0.8, "80 %"),
    ] {
        view.readouts[knob] = Readout {
            position,
            text: text.to_string(),
        };
    }
    view
}

/// The soft top is on, and the shaper is not.
pub fn soft_top() -> View {
    let mut view = global();
    view.patch.global.soft_top = true;
    view.patch.global.shaper.on = false;
    view
}

/// The copies start at the same points on every note.
pub fn fixed_start() -> View {
    let mut view = global();
    view.patch.global.unison.fixed_start = true;
    view
}

/// The same is on, but the note has no copies.
pub fn fixed_start_alone() -> View {
    let mut view = fixed_start();
    view.patch.global.unison.voices = 1;
    view.readouts[Knob::UNISON_VOICES] = Readout {
        position: 0.0,
        text: "1".to_string(),
    };
    view
}

/// The keyboard is shown, and nobody plays.
pub fn keyboard() -> View {
    View {
        keyboard: Some(KeyboardView {
            lowest: 36,
            played: Played::default(),
        }),
        ..envelope()
    }
}

/// An octave further down, a chord with a black key in it is held. Pitch bend moves the pitch and
/// is turned down a little; the modulation wheel is up, but has no target.
pub fn keyboard_played() -> View {
    let mut view = keyboard();
    view.patch.matrix.0[MatrixSource::Bend as usize][0] = Route {
        target: Target::Pitch,
        amount: 0.2,
    };
    view.keyboard = Some(KeyboardView {
        lowest: 24,
        played: Played {
            keys: 1 << 38 | 1 << 45 | 1 << 54 | 1 << 60,
            bend: -0.4,
            mod_wheel: 0.6,
        },
    });
    view
}
