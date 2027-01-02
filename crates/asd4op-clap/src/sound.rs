//! Plays the engine with what the host and the screen do.

use crate::params::Params;
use asd4op_engine::{Engine, Transport};
use asd4op_instrument::screen_keyboard::Players;
use plug_clap::{Audio, Event, Next, Setup, Stretch};
use std::sync::Arc;

pub struct SynthAudio {
    engine: Engine,
    players: Players,
    params: Arc<Params>,
}

impl SynthAudio {
    pub(crate) fn new(params: Arc<Params>, setup: &Setup) -> Self {
        let waves = Arc::clone(params.drawn_waves());
        Self {
            players: Players::new(&params.keyboard),
            engine: Engine::with_drawn_waves(setup.sample_rate as f32, waves),
            params,
        }
    }

    /// While all of the sound is being replaced, the old one goes on for another block.
    fn follow_params(&mut self) {
        if let Some(patch) = self.params.whole_patch() {
            self.engine.set_patch(&patch);
        }
    }
}

/// What the host says about the song, in the engine's terms.
fn in_engine(transport: &plug_clap::Transport) -> Transport {
    Transport {
        tempo: transport.tempo,
        tempo_step: transport.tempo_step,
        beats: transport.beats,
    }
}

impl Audio for SynthAudio {
    fn start(&mut self) {
        self.players.begin(&self.params.keyboard);
    }

    fn block(&mut self, transport: &plug_clap::Transport) {
        // Before any note event: a note played right after a state load or a parameter change
        // between blocks starts on the new patch, not the previous one.
        self.follow_params();
        self.engine.set_transport(&in_engine(transport));
        (self.players).play_screen(&self.params.keyboard, &mut self.engine);
    }

    fn event(&mut self, event: &Event) {
        let (engine, players) = (&mut self.engine, &mut self.players);
        let keyboard = &self.params.keyboard;
        match *event {
            Event::NoteOn { key, velocity } => players.press(key, velocity, keyboard, engine),
            Event::NoteOff { key: Some(key) } => players.release(key, keyboard, engine),
            Event::NoteOff { key: None } => players.release_all(keyboard, engine),
            Event::Choke { .. } => players.silence(keyboard, engine),
            Event::Pressure {
                key: Some(key),
                pressure,
            } => engine.key_aftertouch(key, pressure),
            Event::Pressure {
                key: None,
                pressure,
            } => engine.aftertouch(pressure),
            Event::Midi(message) => players.midi(message, keyboard, engine),
            Event::Transport(transport) => engine.set_transport(&in_engine(&transport)),
        }
    }

    fn process(&mut self, stretch: &mut Stretch) {
        self.follow_params();
        match &mut stretch.right {
            Some(right) => self.engine.render_stereo(stretch.left, right),
            // A host that gives one channel gets both sides added up in it.
            None => self.engine.render(stretch.left),
        }
    }

    fn next(&self) -> Next {
        // A key on the screen may be pressed at any time, and has to sound at once.
        let may_play = self.params.keyboard.is_open();
        if may_play || self.engine.active_voices() > 0 {
            Next::Continue
        } else {
            Next::Sleep
        }
    }

    fn stop(&mut self) {
        (self.players).silence(&self.params.keyboard, &mut self.engine);
    }
}
