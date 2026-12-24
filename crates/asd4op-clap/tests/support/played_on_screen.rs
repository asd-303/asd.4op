//! A host that plays an asd.4op while its keyboard and wheels are played on the screen, from another
//! thread, as by a user in front of the window. `audio_watch.c` watches it, which is why it yields
//! before and after each block. With the argument `careless` it takes memory in between itself, to
//! see that this is noticed.

#[path = "mod.rs"]
mod support;

use asd4op_clap::live_screen::LiveScreen;
use asd4op_clap::params::{
    PARAMS, Params, UNISON_VOICES, VOICE_MODE, matrix_amount, matrix_target,
};
use asd4op_clap::preset_folder::PresetFolder;
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::{MatrixSource, Target};
use asd4op_ui::{Button, Input, Modifiers, Point};
use clack_host::events::Match;
use clack_host::events::event_types::{MidiEvent, NoteOffEvent, NoteOnEvent};
use clack_host::prelude::*;
use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FRAMES: usize = 64;
const BLOCKS: usize = 40_000;
const PATIENCE: Duration = Duration::from_secs(60);
/// The small keyboard in the strip.
const SIGN: Point = Point::new(823.0, 30.0);
const BEND: Point = Point::new(38.0, 591.0);
const MOD_WHEEL: Point = Point::new(122.0, 591.0);

struct Handlers;

impl HostHandlers for Handlers {
    type Shared<'a> = ();
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

struct User(LiveScreen);

impl User {
    fn press(&mut self, at: Point) {
        self.do_and_look(Input::Press {
            at,
            button: Button::Left,
            modifiers: Modifiers::default(),
            time: Instant::now(),
        });
    }

    fn move_to(&mut self, at: Point) {
        let modifiers = Modifiers::default();
        self.do_and_look(Input::Move { at, modifiers });
    }

    fn release(&mut self) {
        let button = Button::Left;
        self.do_and_look(Input::Release { button });
    }

    fn do_and_look(&mut self, input: Input) {
        self.0.handle(input);
        self.0.update();
        std::thread::sleep(Duration::from_micros(200));
    }
}

/// Plays on the screen until the program ends.
fn play_on_screen(params: Arc<Params>) {
    let live = LiveScreen::new(params, SettingsFile::none(), PresetFolder::none());
    let mut user = User(live);
    user.press(SIGN);
    user.release();
    // The window gets its new size.
    user.0.resize(240, 160);
    loop {
        user.press(Point::new(300.0, 610.0));
        for x in (320..920).step_by(20) {
            user.move_to(Point::new(x.into(), 610.0));
        }
        user.release();
        for wheel in [BEND, MOD_WHEEL] {
            user.press(wheel);
            for y in [560.0, 620.0, 600.0] {
                user.move_to(Point::new(wheel.x, y));
            }
            user.release();
        }
    }
}

/// What the host plays meanwhile, now and then, on some of the same keys.
fn events_of_host(block: usize) -> EventBuffer {
    let mut events = EventBuffer::new();
    let note = Pckn::new(0u16, 0u16, 60u16, Match::All);
    match block % 400 {
        100 => events.push(&NoteOnEvent::new(3, note, 0.8)),
        200 => events.push(&NoteOffEvent::new(3, note, 0.0)),
        250 => events.push(&MidiEvent::new(3, 0, [0xB0, 1, 90])),
        300 => events.push(&MidiEvent::new(3, 0, [0xE0, 0, 90])),
        399 => events.push(&MidiEvent::new(3, 0, [0xB0, 123, 0])),
        _ => {}
    }
    events
}

fn main() {
    let careless = std::env::args().any(|argument| argument == "careless");
    let (mut plugin, params) = support::load::<Handlers>(PARAMS, |_| (), |_| ());
    for source in [MatrixSource::Bend, MatrixSource::ModWheel] {
        params.set(matrix_target(source, 0), Target::Pitch.number().into());
        params.set(matrix_amount(source, 0), 0.5);
    }
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: FRAMES as u32,
    };
    let stopped = plugin.activate(|_, _| (), config).unwrap();
    let mut processor = stopped.start_processing().unwrap();
    let of_screen = Arc::clone(&params);
    std::thread::spawn(move || play_on_screen(of_screen));

    let begun = Instant::now();
    // The host only plays once the screen was heard alone.
    let (mut block, mut heard) = (0, false);
    while block < BLOCKS {
        // Every way of playing, alone and in unison.
        params.set(VOICE_MODE, (block / 1000 % 3) as f64);
        params.set(UNISON_VOICES, if block / 3000 % 2 == 0 { 1.0 } else { 8.0 });
        let mut out = [[0f32; FRAMES]; 2];
        let mut ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            channels: AudioPortBufferType::f32_output_only(
                out.iter_mut().map(|side| side.as_mut_slice()),
            ),
            latency: 0,
        }]);
        let events = if heard {
            events_of_host(block)
        } else {
            EventBuffer::new()
        };
        let (inputs, input) = (InputAudioBuffers::empty(), events.as_input());

        std::thread::yield_now();
        if careless {
            black_box(Box::new(block));
        }
        let status = processor.process(
            &inputs,
            &mut outputs,
            &input,
            &mut OutputEvents::void(),
            None,
            None,
        );
        std::thread::yield_now();
        status.unwrap();
        if heard {
            block += 1;
        }
        heard |= out[0].iter().any(|sample| *sample != 0.0);
        let waited = begun.elapsed();
        assert!(heard || waited < PATIENCE, "the screen is not heard");
    }
    println!("Played {BLOCKS} blocks with the screen.");
}
