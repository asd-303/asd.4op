//! What the host says while it plays.

use clack_plugin::events::event_types::{NoteExpressionType, TransportEvent, TransportFlags};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::events::{Match, UnknownEvent};

/// Something that happens at a sample. Without a key it is for all of them.
///
/// Hosts send notes in either form, as notes or as MIDI, and a plugin has to understand both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    NoteOn {
        key: u8,
        /// 0..=1.
        velocity: f32,
    },
    NoteOff {
        key: Option<u8>,
    },
    /// Silence at once, without a release.
    Choke {
        key: Option<u8>,
    },
    /// Aftertouch, 0..=1.
    Pressure {
        key: Option<u8>,
        pressure: f32,
    },
    Midi([u8; 3]),
    /// The song goes on in another way from here.
    Transport(Transport),
}

/// A key, or all. `None` for a number that no key has.
fn key(key: Match<u16>) -> Option<Option<u8>> {
    match key {
        Match::All => Some(None),
        Match::Specific(key) => u8::try_from(key).ok().map(Some),
    }
}

impl Event {
    /// `None` for what plugins do not hear of here. Values of parameters are among that.
    pub(crate) fn of(event: &UnknownEvent) -> Option<Self> {
        Some(match event.as_core_event()? {
            CoreEventSpace::NoteOn(e) => Self::NoteOn {
                key: key(e.key())??,
                velocity: e.velocity() as f32,
            },
            CoreEventSpace::NoteOff(e) => Self::NoteOff { key: key(e.key())? },
            CoreEventSpace::NoteChoke(e) => Self::Choke { key: key(e.key())? },
            // Hosts send aftertouch in this form if they prefer it to MIDI. So does the wrapper for VST3.
            CoreEventSpace::NoteExpression(e)
                if e.expression_type() == Some(NoteExpressionType::Pressure) =>
            {
                Self::Pressure {
                    key: key(e.key())?,
                    pressure: e.value() as f32,
                }
            }
            CoreEventSpace::Midi(e) => Self::Midi(e.data()),
            CoreEventSpace::Transport(e) => Self::Transport(Transport::of(Some(e))),
            _ => return None,
        })
    }
}

/// Where the song is, at the next sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transport {
    /// In beats a minute, if the host has one.
    pub tempo: Option<f64>,
    /// How much the tempo grows with each sample.
    pub tempo_step: f64,
    /// The place in the song while it plays, in beats.
    pub beats: Option<f64>,
}

impl Transport {
    /// `event` is `None` for a host that has no song.
    pub(crate) fn of(event: Option<&TransportEvent>) -> Self {
        let Some(event) = event else {
            return Self::default();
        };
        let has = |flags| event.flags.contains(flags);
        let has_tempo = has(TransportFlags::HAS_TEMPO);
        let is_somewhere = has(TransportFlags::IS_PLAYING | TransportFlags::HAS_BEATS_TIMELINE);
        Self {
            tempo: has_tempo.then_some(event.tempo),
            tempo_step: if has_tempo { event.tempo_inc } else { 0.0 },
            beats: is_somewhere.then(|| event.song_pos_beats.to_float()),
        }
    }
}
