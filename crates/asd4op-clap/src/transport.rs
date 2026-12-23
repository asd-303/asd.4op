//! What the host says about the song, in the engine's terms.

use asd4op_engine::Transport;
use clack_plugin::events::event_types::{TransportEvent, TransportFlags};

/// `event` is `None` for a host that has no song.
pub(crate) fn transport(event: Option<&TransportEvent>) -> Transport {
    let Some(event) = event else {
        return Transport::default();
    };
    let has = |flags| event.flags.contains(flags);
    let has_tempo = has(TransportFlags::HAS_TEMPO);
    let is_somewhere = has(TransportFlags::IS_PLAYING | TransportFlags::HAS_BEATS_TIMELINE);
    Transport {
        tempo: has_tempo.then_some(event.tempo),
        tempo_step: if has_tempo { event.tempo_inc } else { 0.0 },
        beats: is_somewhere.then(|| event.song_pos_beats.to_float()),
    }
}
