//! A plugin that notes down what it is called for. While a note is held, every sample is its level, and
//! on the right the same below zero. It has a word of its own, which is no parameter.

use clack_plugin::plugin::PluginShared;
use clack_plugin::plugin::features::INSTRUMENT;
use plug_clap::{Audio, Event, Info, Next, Plugin, Setup, Stretch, Transport};
use plug_core::meanings::Percent;
use plug_core::{Changes, Letters, Param, ParamValues, Table, parts};
use std::cell::RefCell;
use std::sync::{Arc, Mutex};

pub const LEVEL: u32 = 7;
pub const OTHER: u32 = 2;
const LETTERS: Letters = *b"PROB";

const fn percent(id: u32, name: &'static str) -> Param {
    Param {
        id,
        name,
        group: "",
        min: 0.0,
        max: 1.0,
        steps: false,
        absent: 0.0,
        new: 1.0,
        meaning: &Percent,
    }
}

static TABLE: Table = Table::new(&[percent(LEVEL, "Level"), percent(OTHER, "Other")]);

/// With it the probe takes the number that follows as its word, while it plays.
pub const NEW_WORD: [u8; 2] = [0xB0, 20];

#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    Start,
    Block(Transport),
    Event(Event),
    Process(usize),
    Stop,
}

/// Where it panics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moment {
    Audio,
    Start,
    Block,
    Event,
    Process,
    Next,
    Stop,
    Save,
    Load,
}

pub struct Inside {
    pub values: ParamValues,
    pub word: Mutex<Vec<u8>>,
    pub changes: Changes,
    pub panics: Mutex<Option<Moment>>,
    calls: Mutex<Vec<Call>>,
}

impl Inside {
    /// The calls since the last time.
    pub fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }

    fn note(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }

    fn reach(&self, moment: Moment) {
        let panics = *self.panics.lock().unwrap();
        assert!(panics != Some(moment), "a fault of the author");
    }
}

thread_local! {
    static LAST_MADE: RefCell<Option<Arc<Inside>>> = const { RefCell::new(None) };
}

/// The inside of the probe that this thread has made last.
pub fn last_made() -> Arc<Inside> {
    LAST_MADE.take().unwrap()
}

pub struct Probe(Arc<Inside>);

impl PluginShared<'_> for Probe {}

impl Plugin for Probe {
    const INFO: Info = Info {
        id: "test.probe",
        name: "Probe",
        vendor: "Nobody",
        version: "1.2.3",
        description: "Notes down what it is called for",
        features: &[INSTRUMENT],
    };
    type Audio = ProbeAudio;

    fn new() -> Self {
        let inside = Arc::new(Inside {
            values: ParamValues::new(TABLE, 0),
            word: Mutex::default(),
            changes: Changes::default(),
            panics: Mutex::default(),
            calls: Mutex::default(),
        });
        LAST_MADE.set(Some(Arc::clone(&inside)));
        Self(inside)
    }

    fn values(&self) -> &ParamValues {
        &self.0.values
    }

    fn changes(&self) -> &Changes {
        &self.0.changes
    }

    fn save(&self) -> Vec<u8> {
        self.0.reach(Moment::Save);
        let word = parts::part(b"WORD", &self.0.word.lock().unwrap());
        self.0.values.save(LETTERS, &word)
    }

    fn load(&self, state: &[u8]) -> Result<(), &'static str> {
        self.0.reach(Moment::Load);
        let (saved, rest) = self.0.values.read(LETTERS, state)?;
        self.0.values.load(&saved.values, saved.rules);
        *self.0.word.lock().unwrap() = parts::find(b"WORD", rest).unwrap_or_default().to_vec();
        Ok(())
    }

    fn audio(&self, setup: &Setup) -> ProbeAudio {
        self.0.reach(Moment::Audio);
        assert_eq!(setup.sample_rate, 48_000.0);
        ProbeAudio {
            inside: Arc::clone(&self.0),
            most_frames: setup.max_frames,
            held: false,
        }
    }
}

pub struct ProbeAudio {
    inside: Arc<Inside>,
    most_frames: usize,
    held: bool,
}

impl Audio for ProbeAudio {
    fn start(&mut self) {
        self.inside.note(Call::Start);
        self.inside.reach(Moment::Start);
    }

    fn block(&mut self, transport: &Transport) {
        self.inside.note(Call::Block(*transport));
        self.inside.reach(Moment::Block);
    }

    fn event(&mut self, event: &Event) {
        self.inside.note(Call::Event(*event));
        self.inside.reach(Moment::Event);
        match event {
            Event::NoteOn { .. } => self.held = true,
            Event::NoteOff { .. } => self.held = false,
            Event::Midi([status, number, word]) if [*status, *number] == NEW_WORD => {
                *self.inside.word.lock().unwrap() = vec![*word];
                self.inside.changes.data_changed();
            }
            _ => {}
        }
    }

    fn process(&mut self, stretch: &mut Stretch) {
        let frames = stretch.left.len();
        assert!((1..=self.most_frames).contains(&frames), "{frames}");
        self.inside.note(Call::Process(frames));
        if self.held {
            let level = self.inside.values.get(LEVEL).unwrap() as f32;
            stretch.left.fill(level);
            if let Some(right) = &mut stretch.right {
                assert_eq!(right.len(), frames);
                right.fill(-level);
            }
        }
        self.inside.reach(Moment::Process);
    }

    fn next(&self) -> Next {
        self.inside.reach(Moment::Next);
        if self.held {
            Next::Continue
        } else {
            Next::Sleep
        }
    }

    fn stop(&mut self) {
        self.inside.note(Call::Stop);
        self.held = false;
        self.inside.reach(Moment::Stop);
    }
}
