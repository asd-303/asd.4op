//! Load asd.4op through a real CLAP host (clack-host) and play notes.

use asd4op_clap::Synth;
use asd4op_clap::params::{
    ALGORITHM, LFO_STEP_BASE, LFO_STEP_COUNT, LFO_STEPS_ON, LFO_TARGET, OP_BASE, PAN, PARAMS,
    PITCH_DECAY_CURVE, PITCH_END, PITCH_INITIAL, PITCH_LOOP, PITCH_SUSTAIN, SPREAD, UNISON_DETUNE,
    UNISON_VOICES, UNISON_WIDTH, matrix_amount, matrix_target, param,
};
use asd4op_engine::{MatrixSource, Target};
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::Match;
use clack_host::events::event_types::{
    MidiEvent, NoteExpressionEvent, NoteExpressionType, NoteOffEvent, NoteOnEvent, ParamValueEvent,
};
use clack_host::factory::plugin::PluginFactory;
use clack_host::prelude::*;
use clack_plugin::entry::SinglePluginEntry;

// The frozen prototype render, shared with the engine's compatibility test.
#[path = "../../asd4op-engine/tests/prototype/mod.rs"]
mod prototype;
use prototype::{EnvParams, ProtoPatch};

const FRAMES: usize = 512;

struct Shared;
struct Main;
struct AudioH;
struct Handlers;

impl SharedHandler<'_> for Shared {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}
impl AudioProcessorHandler<'_> for AudioH {}
impl MainThreadHandler<'_> for Main {}
impl HostHandlers for Handlers {
    type Shared<'a> = Shared;
    type MainThread<'a> = Main;
    type AudioProcessor<'a> = AudioH;
}

struct Rig {
    plugin: PluginInstance<Handlers>,
    processor: Option<StartedPluginAudioProcessor<Handlers>>,
}

impl Rig {
    fn new() -> Self {
        let info = HostInfo::new("asd4op-test", "", "", "").unwrap();
        let entry = PluginEntry::load_from_clack::<SinglePluginEntry<Synth>>(c"").unwrap();
        let descriptor = entry
            .get_factory::<PluginFactory>()
            .unwrap()
            .plugin_descriptor(0)
            .unwrap();
        let mut plugin = PluginInstance::<Handlers>::new(
            |_| Shared,
            |_| Main,
            &entry,
            descriptor.id().unwrap(),
            &info,
        )
        .unwrap();
        let config = PluginAudioConfiguration {
            sample_rate: 48_000.0,
            min_frames_count: 1,
            max_frames_count: FRAMES as u32,
        };
        let processor = plugin.activate(|_, _| AudioH, config).unwrap();
        Self {
            processor: Some(processor.start_processing().unwrap()),
            plugin,
        }
    }

    /// Run one block with the given events; returns (left, right).
    fn block(&mut self, events: &EventBuffer) -> [Vec<f32>; 2] {
        let mut out = [vec![0f32; FRAMES], vec![0f32; FRAMES]];
        let mut outputs = AudioPorts::with_capacity(2, 1);
        let inputs = InputAudioBuffers::empty();
        let mut outs = outputs.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|b| b.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let mut out_events = EventBuffer::new();
        self.processor
            .as_mut()
            .unwrap()
            .process(
                &inputs,
                &mut outs,
                &events.as_input(),
                &mut out_events.as_output(),
                None,
                None,
            )
            .unwrap();
        out
    }

    fn params(&mut self) -> PluginParams {
        self.plugin
            .plugin_handle()
            .get_extension::<PluginParams>()
            .unwrap()
    }

    fn value(&mut self, id: usize) -> f64 {
        let params = self.params();
        params
            .get_value(&self.plugin.plugin_handle(), ClapId::new(id as u32))
            .unwrap()
    }

    fn values(&mut self) -> Vec<f64> {
        PARAMS.iter().map(|d| self.value(d.id)).collect()
    }

    /// Set parameters the way a host automates them: events into `process`.
    fn set(&mut self, values: &[(usize, f64)]) {
        let mut ev = EventBuffer::new();
        for &(id, v) in values {
            ev.push(&ParamValueEvent::new(
                0,
                ClapId::new(id as u32),
                Pckn::match_all(),
                v,
            ));
        }
        self.block(&ev);
    }

    fn save(&mut self) -> Vec<u8> {
        let handle = self.plugin.plugin_handle();
        let state = handle.get_extension::<PluginState>().unwrap();
        let mut out = Vec::new();
        state.save(&self.plugin.plugin_handle(), &mut out).unwrap();
        out
    }

    fn load(&mut self, mut blob: &[u8]) {
        let handle = self.plugin.plugin_handle();
        let state = handle.get_extension::<PluginState>().unwrap();
        state.load(&self.plugin.plugin_handle(), &mut blob).unwrap();
    }

    /// Play `key` for `len` samples, releasing it after `gate` samples; the left channel.
    fn play(&mut self, key: u16, gate: usize, len: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(len + FRAMES);
        while out.len() < len {
            let start = out.len();
            let mut ev = EventBuffer::new();
            let pckn = Pckn::new(0u16, 0u16, key, Match::All);
            if start == 0 {
                ev.push(&NoteOnEvent::new(0, pckn, 1.0));
            }
            if (start..start + FRAMES).contains(&gate) {
                ev.push(&NoteOffEvent::new((gate - start) as u32, pckn, 0.0));
            }
            let [l, _] = self.block(&ev);
            out.extend(l);
        }
        out.truncate(len);
        out
    }
}

/// Projects name the plugin by its id, so that one never changes again.
#[test]
fn hosts_find_the_synth_under_its_name() {
    let entry = PluginEntry::load_from_clack::<SinglePluginEntry<Synth>>(c"").unwrap();
    let factory = entry.get_factory::<PluginFactory>().unwrap();
    assert_eq!(factory.plugin_count(), 1);
    let descriptor = factory.plugin_descriptor(0).unwrap();
    assert_eq!(descriptor.id(), Some(c"dev.asd303.4op"));
    assert_eq!(descriptor.name(), Some(c"asd.4op"));
    assert_eq!(descriptor.vendor(), Some(c"ASD.303"));
}

/// A value for every parameter that differs from its default.
fn moved(id: usize) -> f64 {
    let d = param(id);
    let v = if d.kind.is_stepped() {
        if d.default == d.max { d.min } else { d.max }
    } else {
        d.min + 0.3 * (d.max - d.min)
    };
    assert_ne!(v, d.default, "{}", d.name);
    v
}

/// The (id, value) pairs of a state blob, read without the plugin's own loader.
fn state_entries(blob: &[u8]) -> Vec<(usize, f32)> {
    let word = |at: usize| <[u8; 4]>::try_from(&blob[at..at + 4]).unwrap();
    assert_eq!(&blob[0..4], b"OPAL");
    let count = u32::from_le_bytes(word(8)) as usize;
    (0..count)
        .map(|n| {
            let at = 12 + 8 * n;
            (
                u32::from_le_bytes(word(at)) as usize,
                f32::from_le_bytes(word(at + 4)),
            )
        })
        .collect()
}

/// The prototype's mapping from its 16 parameters to its patch (commit 4c2fcf9,
/// `Params::patch`), frozen like the render function it feeds.
fn prototype_patch(blob: &[u8]) -> ProtoPatch {
    let mut v = [0.0f64; 16];
    for (id, value) in state_entries(blob) {
        v[id] = value as f64;
    }
    let seconds = |knob: f64| (20_000.0 * knob.clamp(0.0, 1.0).powi(4) / 1000.0) as f32;
    let coarse = |c: f64| if c.round() < 1.0 { 0.5 } else { c.round() };
    let op = |base: usize| {
        (
            (coarse(v[base]) * (1.0 + v[base + 1] / 1000.0)) as f32,
            v[base + 2] as f32,
            EnvParams {
                attack_s: seconds(v[base + 3]),
                decay_s: seconds(v[base + 4]),
                sustain: v[base + 5] as f32,
                release_s: seconds(v[base + 6]),
            },
        )
    };
    let (a, b) = (op(1), op(8));
    ProtoPatch {
        ratio: [a.0, b.0],
        level: [a.1, b.1],
        env: [a.2, b.2],
        feedback: v[15] as f32,
        gain: 10f64.powf(v[0] / 20.0) as f32,
    }
}

const PROTOTYPE_MOVED: &[u8] = include_bytes!("fixtures/prototype-moved.state");

/// Move parameters that the prototype did not have, including ones that change how the next
/// note starts (start phase, routing), so a load must put them back.
fn move_new_params(rig: &mut Rig) {
    let moves: Vec<_> = PARAMS
        .iter()
        .filter(|d| d.id >= ALGORITHM)
        .map(|d| (d.id, moved(d.id)))
        .collect();
    rig.set(&moves);
}

impl Drop for Rig {
    fn drop(&mut self) {
        if let Some(p) = self.processor.take() {
            self.plugin.deactivate(p.stop_processing());
        }
    }
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, s| m.max(s.abs()))
}

fn note(on: bool, key: u16) -> EventBuffer {
    let mut ev = EventBuffer::new();
    let pckn = Pckn::new(0u16, 0u16, key, Match::All);
    if on {
        ev.push(&NoteOnEvent::new(0, pckn, 1.0));
    } else {
        ev.push(&NoteOffEvent::new(0, pckn, 0.0));
    }
    ev
}

#[test]
fn clap_note_makes_stereo_sound_then_stops() {
    let mut rig = Rig::new();
    let [l, r] = rig.block(&EventBuffer::new());
    assert_eq!(peak(&l), 0.0, "silent before any note");
    let [l, r2] = rig.block(&note(true, 60));
    assert!(peak(&l) > 0.01, "note on is audible");
    assert_eq!(l, r2, "both channels carry the sound");
    let _ = r;
    rig.block(&note(false, 60));
    for _ in 0..200 {
        rig.block(&EventBuffer::new()); // ~2 s, past the default 300 ms release
    }
    let [l, _] = rig.block(&EventBuffer::new());
    assert_eq!(peak(&l), 0.0, "silent after release");
}

#[test]
fn midi_dialect_note_works() {
    let mut rig = Rig::new();
    let mut ev = EventBuffer::new();
    ev.push(&MidiEvent::new(0, 0, [0x90, 64, 100]));
    let [l, _] = rig.block(&ev);
    assert!(peak(&l) > 0.01);
}

#[test]
fn gain_param_event_changes_level() {
    let mut loud = Rig::new();
    let mut quiet = Rig::new();
    let mut ev = note(true, 60);
    ev.push(&ParamValueEvent::new(
        0,
        ClapId::new(0),
        Pckn::match_all(),
        -36.0,
    ));
    let a = peak(&loud.block(&note(true, 60))[0]);
    let b = peak(&quiet.block(&ev)[0]);
    assert!(b < a * 0.2, "-36 dB vs -12 dB: {b} vs {a}");
}

// AC16
#[test]
fn host_sees_all_params() {
    let mut rig = Rig::new();
    let params = rig.params();
    let handle = rig.plugin.plugin_handle();
    assert_eq!(params.count(&handle) as usize, PARAMS.len());
    for (index, d) in (0..).zip(PARAMS) {
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&handle, index, &mut buffer).unwrap();
        assert_eq!(u32::from(info.id) as usize, d.id);
        let name = String::from_utf8(info.name.to_vec()).unwrap();
        assert_eq!(name, d.name);
        assert!(
            info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE),
            "{name}"
        );
        let stepped = info.flags.contains(ParamInfoFlags::IS_STEPPED);
        assert_eq!(stepped, d.kind.is_stepped(), "{name}");
    }
}

// AC16
#[test]
fn host_shows_and_reads_levels_in_decibels() {
    let mut rig = Rig::new();
    let params = rig.params();
    let handle = rig.plugin.plugin_handle();
    for base in OP_BASE {
        let id = ClapId::new(base as u32 + 2);
        for (value, text) in [(1.0, c"0.0 dB"), (0.0, c"-∞ dB"), (0.1, c"-20.0 dB")] {
            let mut buffer = [0; 32];
            let shown = params.value_to_text(&handle, id, value, &mut buffer);
            assert_eq!(shown.unwrap(), text.to_bytes());
            assert_eq!(params.text_to_value(&handle, id, text), Some(value));
        }
        assert_eq!(params.text_to_value(&handle, id, c"50 %"), Some(0.5));
        assert_eq!(params.text_to_value(&handle, id, c"nan"), None);
    }
}

#[test]
fn a_host_reads_types_and_automates_the_stages_of_the_pitch() {
    let mut rig = Rig::new();
    let params = rig.params();
    let handle = rig.plugin.plugin_handle();
    for (id, value, text) in [
        (PITCH_INITIAL, 96.0, c"+96.0 st"),
        (PITCH_SUSTAIN, 12.0, c"+12.0 st"),
        (PITCH_END, -0.5, c"-0.5 st"),
        (PITCH_DECAY_CURVE, -0.25, c"-25 %"),
        (PITCH_LOOP, 4.0, c"one shot"),
    ] {
        let id = ClapId::new(id as u32);
        let mut buffer = [0; 32];
        let shown = params.value_to_text(&handle, id, value, &mut buffer);
        assert_eq!(shown.unwrap(), text.to_bytes());
        assert_eq!(params.text_to_value(&handle, id, text), Some(value));
    }
    // An octave up while the note sounds, long after its last stage.
    let mut crossings = [0usize; 2];
    rig.block(&note(true, 60));
    for (count, end) in crossings.iter_mut().zip([0.0, 12.0]) {
        rig.set(&[(PITCH_END, end)]);
        for _ in 0..40 {
            rig.block(&EventBuffer::new());
        }
        for _ in 0..40 {
            let [left, _] = rig.block(&EventBuffer::new());
            *count += left
                .windows(2)
                .filter(|w| w[0] <= 0.0 && w[1] > 0.0)
                .count();
        }
    }
    let ratio = crossings[1] as f64 / crossings[0] as f64;
    assert!((ratio - 2.0).abs() < 0.05, "{crossings:?}");
}

#[test]
fn a_host_reads_and_types_the_steps_of_the_lfo_and_the_ratios() {
    let mut rig = Rig::new();
    let params = rig.params();
    let handle = rig.plugin.plugin_handle();
    for (id, value, text) in [
        (LFO_STEPS_ON, 1.0, c"On"),
        (LFO_STEP_COUNT, 5.0, c"5"),
        (LFO_STEP_BASE, 0.69, c"+69 %"),
        (LFO_STEP_BASE + 15, -1.0, c"-100 %"),
        (LFO_TARGET, 20.0, c"A ratio"),
        (LFO_TARGET, 23.0, c"D ratio"),
    ] {
        let id = ClapId::new(id as u32);
        let mut buffer = [0; 32];
        let shown = params.value_to_text(&handle, id, value, &mut buffer);
        assert_eq!(shown.unwrap(), text.to_bytes());
        assert_eq!(params.text_to_value(&handle, id, text), Some(value));
    }
}

#[test]
fn state_round_trips_through_host() {
    let mut a = Rig::new();
    let moves: Vec<_> = PARAMS.iter().map(|d| (d.id, moved(d.id))).collect();
    a.set(&moves);
    let saved = a.values();
    for (value, d) in saved.iter().zip(PARAMS) {
        assert_ne!(*value, d.default as f32 as f64, "{} did not move", d.name);
    }
    let blob = a.save();
    assert_eq!(state_entries(&blob).len(), PARAMS.len());

    let mut b = Rig::new();
    b.load(&blob);
    assert_eq!(b.values(), saved);
}

// AC17 (host part)
#[test]
fn prototype_state_loads_through_host() {
    let mut rig = Rig::new();
    move_new_params(&mut rig);
    rig.load(PROTOTYPE_MOVED);
    let entries = state_entries(PROTOTYPE_MOVED);
    let ids: Vec<_> = entries.iter().map(|&(id, _)| id).collect();
    assert_eq!(ids, (0..16).collect::<Vec<_>>());
    for (id, v) in entries {
        assert_eq!(rig.value(id), v as f64, "{}", param(id).name);
    }
    for d in PARAMS.iter().filter(|d| d.id >= 16) {
        assert_eq!(rig.value(d.id), d.default as f32 as f64, "{}", d.name);
    }
}

// AC18 (host part): loaded into an instance whose new parameters had moved, a prototype
// state renders like the prototype did.
#[test]
fn prototype_state_sounds_like_prototype() {
    let fixtures: [(&str, &[u8]); 3] = [
        (
            "default",
            include_bytes!("fixtures/prototype-default.state"),
        ),
        (
            "B coarse 3, level 0.8",
            include_bytes!("fixtures/prototype-bright.state"),
        ),
        (
            "feedback 0.5",
            include_bytes!("fixtures/prototype-feedback.state"),
        ),
    ];
    let sr = 48_000.0;
    let len = 48_000; // 1 s
    let gate = len * 6 / 10; // release inside the second
    let first_50ms = len / 20;
    let window = len / 10;
    for (name, blob) in fixtures {
        for key in [36u16, 60, 84] {
            let mut rig = Rig::new();
            move_new_params(&mut rig);
            rig.load(blob);
            let ours = rig.play(key, gate, len);
            let reference = prototype::render(&prototype_patch(blob), key as u8, gate, len, sr);
            let case = format!("{name}, key {key}");
            let d = reference[..first_50ms]
                .iter()
                .zip(&ours[..first_50ms])
                .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(d <= 2e-3, "{case}: max difference {d} in the first 50 ms");
            for (w, (r, o)) in reference
                .chunks(window)
                .zip(ours.chunks(window))
                .enumerate()
            {
                if r.iter().all(|&s| s == 0.0) && o.iter().all(|&s| s == 0.0) {
                    continue; // both silent
                }
                let (dr, dor) = (rms_db(r), rms_db(o));
                assert!(
                    (dr - dor).abs() <= 0.1,
                    "{case}: window {w}: {dr:.2} dB vs {dor:.2} dB"
                );
            }
        }
    }
}

fn rms_db(x: &[f32]) -> f64 {
    let ms = x.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / x.len() as f64;
    10.0 * ms.log10()
}

/// Two chords with a parameter moved in between, in blocks of [`FRAMES`]; the left channel and
/// the right.
fn perform(rig: &mut Rig) -> [Vec<f32>; 2] {
    let note = |key: u16| Pckn::new(0u16, 0u16, key, Match::All);
    let mut out = [Vec::new(), Vec::new()];
    for block in 0..8 {
        let mut ev = EventBuffer::new();
        match block {
            0 => {
                ev.push(&NoteOnEvent::new(0, note(36), 0.9));
                ev.push(&NoteOnEvent::new(100, note(60), 0.7));
            }
            2 => ev.push(&ParamValueEvent::new(
                77,
                ClapId::new(OP_BASE[1] as u32 + 2),
                Pckn::match_all(),
                0.6,
            )),
            3 => ev.push(&NoteOffEvent::new(300, note(60), 0.0)),
            4 => ev.push(&NoteOnEvent::new(33, note(79), 1.0)),
            6 => ev.push(&NoteOffEvent::new(0, note(36), 0.0)),
            _ => {}
        }
        let [left, right] = rig.block(&ev);
        out[0].extend(left);
        out[1].extend(right);
    }
    out
}

/// Projects saved by earlier versions, with what [`perform`] sounded like in asd.4op 43701ca. Those
/// with an LFO are from asd.4op 2eb0afc, when its amount went from 0 to 100 % only, and those with a
/// pitch envelope from asd.4op 95477a0, when it had no stages. "volume-routes" is from asd.4op 0.1.0: the
/// LFO, the velocity and the key move the volume, and the velocity the LFO. Never change them:
/// projects like these are out there. The `.f32` files hold bare little-endian samples.
#[test]
fn saved_projects_render_the_same_samples() {
    // The sine comes from the system, and another version of it may differ in the last bit.
    const ROUNDING: f32 = 1e-5;
    macro_rules! project {
        ($name:literal) => {
            (
                $name,
                &include_bytes!(concat!("fixtures/", $name, ".state"))[..],
                &include_bytes!(concat!("fixtures/", $name, ".f32"))[..],
            )
        };
    }
    for (name, state, sound) in [
        project!("untouched"),
        project!("free-running"),
        project!("stack"),
        project!("prototype-default"),
        project!("prototype-bright"),
        project!("prototype-feedback"),
        project!("prototype-moved"),
        project!("lfo-saw"),
        project!("lfo-sine"),
        project!("volume-routes"),
        project!("pitch-fall"),
        project!("pitch-rise"),
    ] {
        assert_renders(name, state, sound, ROUNDING);
    }
}

/// Loads a project and checks that [`perform`] sounds as it did, within `rounding`.
fn assert_renders(name: &str, state: &[u8], sound: &[u8], rounding: f32) -> Rig {
    let mut rig = Rig::new();
    rig.load(state);
    for (id, value) in state_entries(state) {
        assert_eq!(rig.value(id), f64::from(value), "{name}, id {id}");
    }
    let (expected, _) = sound.as_chunks::<4>();
    // On both sides: these sounds are mono, and each side has those samples now.
    let [actual, right] = perform(&mut rig);
    assert_eq!(right, actual, "{name}");
    assert_eq!(actual.len(), expected.len(), "{name}");
    for (n, (a, b)) in actual.iter().zip(expected).enumerate() {
        let b = f32::from_le_bytes(*b);
        assert!(
            (a - b).abs() <= rounding,
            "{name}, sample {n}: {a}, not {b}"
        );
    }
    rig
}

/// A project with a saw of 20 harmonics on A, a drawn square of 32 odd partials on B, a
/// triangle on C and noise on D, with what [`perform`] sounded like in the asd.4op that brought
/// the waves. Never change them either.
#[test]
fn a_saved_project_with_waves_renders_the_same_samples() {
    let state = include_bytes!("fixtures/waves.state");
    let sound = include_bytes!("fixtures/waves.f32");
    // The tables are made with the system's sine too.
    let mut rig = assert_renders("waves", state, sound, 1e-5);
    // The drawn waves come back with the project, as the part after the values.
    let at = |state: &[u8]| state.windows(4).position(|name| name == b"DRAW").unwrap();
    let drawn = &state[at(state)..];
    let saved = rig.save();
    assert_eq!(saved[at(&saved)..][..drawn.len()], *drawn);
    let peak = sound
        .as_chunks::<4>()
        .0
        .iter()
        .fold(0.0f32, |m, b| m.max(f32::from_le_bytes(*b).abs()));
    assert!(peak > 0.05, "{peak}");
}

fn midi(data: [u8; 3]) -> EventBuffer {
    let mut events = EventBuffer::new();
    events.push(&MidiEvent::new(0, 0, data));
    events
}

/// The way pressure on a key arrives in the CLAP dialect, and from the VST3 plugin's wrapper.
fn pressure(key: Match<u16>, value: f64) -> EventBuffer {
    let mut events = EventBuffer::new();
    let pckn = Pckn::new(0u16, 0u16, key, Match::All);
    let kind = NoteExpressionType::Pressure;
    events.push(&NoteExpressionEvent::new(0, pckn, kind, value));
    events
}

/// An asd.4op in which one source, and nothing else, turns operator A down.
fn turned_down_by(source: MatrixSource, amount: f64) -> Rig {
    let mut rig = Rig::new();
    rig.set(&[
        (matrix_target(source, 0), Target::LevelA.number().into()),
        (matrix_amount(source, 0), amount),
    ]);
    rig
}

/// How loud a sound is once everything has arrived.
fn loudness(rig: &mut Rig) -> f32 {
    rig.block(&EventBuffer::new());
    peak(&rig.block(&EventBuffer::new())[0])
}

#[test]
fn what_is_played_reaches_its_source_and_no_other() {
    use MatrixSource::*;
    const KEY: u8 = 64;
    for (name, events, reached, amount) in [
        ("mod wheel", midi([0xB0, 1, 127]), ModWheel, -1.0),
        (
            "mod wheel on channel 16",
            midi([0xBF, 1, 127]),
            ModWheel,
            -1.0,
        ),
        ("bend up", midi([0xE0, 0x7F, 0x7F]), Bend, -1.0),
        ("bend down", midi([0xE0, 0, 0]), Bend, 1.0),
        ("channel pressure", midi([0xD0, 127, 0]), Aftertouch, -1.0),
        ("key pressure", midi([0xA0, KEY, 127]), Aftertouch, -1.0),
        (
            "CLAP pressure",
            pressure(Match::Specific(KEY.into()), 1.0),
            Aftertouch,
            -1.0,
        ),
        (
            "CLAP pressure on all",
            pressure(Match::All, 1.0),
            Aftertouch,
            -1.0,
        ),
    ] {
        for source in [Aftertouch, Bend, ModWheel] {
            let mut rig = turned_down_by(source, amount);
            rig.block(&midi([0x90, KEY, 127]));
            assert!(loudness(&mut rig) > 0.05, "{name}: silent before");
            rig.block(&events);
            let loudness = loudness(&mut rig);
            let silent = source == reached;
            assert_eq!(loudness == 0.0, silent, "{name} on {source:?}: {loudness}");
        }
    }
}

#[test]
fn velocity_and_key_reach_their_sources() {
    let level = |source, key, velocity| {
        let mut rig = turned_down_by(source, -1.0);
        rig.block(&midi([0x90, key, velocity]));
        loudness(&mut rig)
    };
    assert_eq!(level(MatrixSource::Velocity, 60, 127), 0.0);
    assert!(level(MatrixSource::Velocity, 60, 64) > 0.01);
    assert_eq!(level(MatrixSource::Key, 120, 127), 0.0);
    assert!(level(MatrixSource::Key, 60, 127) > 0.05);
}

#[test]
fn a_bend_wheel_in_the_middle_moves_nothing() {
    let play = |bend: Option<[u8; 3]>| {
        let mut rig = turned_down_by(MatrixSource::Bend, 1.0);
        let mut events = EventBuffer::new();
        if let Some(bend) = bend {
            events.push(&MidiEvent::new(0, 0, bend));
        }
        events.push(&MidiEvent::new(0, 0, [0x90, 60, 100]));
        rig.block(&events)
    };
    assert!(play(Some([0xE0, 0, 0x40])) == play(None));
}

#[test]
fn pressure_on_a_key_moves_only_that_key() {
    let play = |keys: &[u8], pressed: Option<u8>| {
        let mut rig = turned_down_by(MatrixSource::Aftertouch, -1.0);
        let mut events = EventBuffer::new();
        for key in keys {
            events.push(&MidiEvent::new(0, 0, [0x90, *key, 100]));
        }
        rig.block(&events);
        rig.block(&match pressed {
            Some(key) => midi([0xA0, key, 127]),
            None => EventBuffer::new(),
        });
        rig.block(&EventBuffer::new())
    };
    let lower = play(&[48], None);
    assert!(peak(&lower[0]) > 0.05);
    assert!(play(&[48, 67], Some(67)) == lower, "the lower key moved");
    assert!(play(&[48], Some(67)) == lower, "that key is not held");
}

#[test]
fn resetting_all_controllers_puts_them_back() {
    use MatrixSource::*;
    for (source, moved) in [
        (ModWheel, [0xB0, 1, 127]),
        (Bend, [0xE0, 0x7F, 0x7F]),
        (Aftertouch, [0xD0, 127, 0]),
        (Aftertouch, [0xA0, 60, 127]),
    ] {
        let mut rig = turned_down_by(source, -1.0);
        rig.block(&midi([0x90, 60, 127]));
        rig.block(&midi(moved));
        assert_eq!(loudness(&mut rig), 0.0, "{source:?}");
        rig.block(&midi([0xB0, 121, 0]));
        assert!(loudness(&mut rig) > 0.05, "{source:?}");
    }
}

#[test]
fn pan_moves_a_note_to_one_side() {
    for (pan, silent) in [(-1.0, 1), (1.0, 0)] {
        let mut rig = Rig::new();
        let mut ev = EventBuffer::new();
        let id = ClapId::new(PAN as u32);
        ev.push(&ParamValueEvent::new(0, id, Pckn::match_all(), pan));
        ev.push(&NoteOnEvent::new(
            0,
            Pckn::new(0u16, 0u16, 60u16, Match::All),
            1.0,
        ));
        let sides = rig.block(&ev);
        let loud = |side: &[f32]| side.iter().any(|s| *s != 0.0);
        assert!(!loud(&sides[silent]), "{pan}");
        assert!(loud(&sides[1 - silent]), "{pan}");
    }
}

/// A project with a saw on A, Spread, random pan and the filter, with what [`perform`] sounded
/// like in asd.4op f4a0a11, before notes could have more than two voices: the left side, then the
/// right. Never change it either.
#[test]
fn a_saved_project_with_spread_renders_the_same_samples() {
    let state = include_bytes!("fixtures/spread.state");
    let sound = include_bytes!("fixtures/spread.f32");
    let mut rig = Rig::new();
    rig.set(&[(UNISON_VOICES, 7.0)]);
    rig.load(state);
    assert_eq!(rig.value(SPREAD), f64::from(0.7f32));
    assert_eq!(rig.value(UNISON_VOICES), 1.0);
    let [left, right] = perform(&mut rig);
    assert_ne!(left, right);
    let (expected, _) = sound.as_chunks::<4>();
    let actual = [left, right].concat();
    assert_eq!(actual.len(), expected.len());
    for (n, (a, b)) in actual.iter().zip(expected).enumerate() {
        let b = f32::from_le_bytes(*b);
        assert!((a - b).abs() <= 1e-5, "sample {n}: {a}, not {b}");
    }
}

#[test]
fn a_host_reads_types_and_automates_unison() {
    let mut rig = Rig::new();
    let params = rig.params();
    let handle = rig.plugin.plugin_handle();
    for (id, value, text) in [
        (UNISON_VOICES, 7.0, c"7"),
        (UNISON_DETUNE, 35.0, c"35.0 ct"),
        (UNISON_WIDTH, 0.5, c"50 %"),
    ] {
        let id = ClapId::new(id as u32);
        let mut buffer = [0; 32];
        let shown = params.value_to_text(&handle, id, value, &mut buffer);
        assert_eq!(shown.unwrap(), text.to_bytes());
        assert_eq!(params.text_to_value(&handle, id, text), Some(value));
    }
    rig.set(&[(UNISON_VOICES, 4.0), (UNISON_WIDTH, 0.0)]);
    let [left, right] = rig.block(&note(true, 60));
    assert!(peak(&left) > 0.05);
    assert_eq!(left, right);
    // While the note sounds.
    rig.set(&[(UNISON_WIDTH, 1.0)]);
    let [left, right] = rig.block(&EventBuffer::new());
    assert!(left.iter().zip(&right).any(|(l, r)| (l - r).abs() > 0.05));
}
