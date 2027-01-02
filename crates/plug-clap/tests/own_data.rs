//! What a plugin saves besides its parameters, and that the host hears of changes, without a window.

mod support;

use clack_extensions::gui::PluginGui;
use clack_extensions::params::{ParamRescanFlags, PluginParams};
use clack_extensions::timer::PluginTimer;
use clack_host::events::event_types::MidiEvent;
use clack_host::prelude::*;
use support::probe::{LEVEL, NEW_WORD};
use support::{Rig, events, value};

fn new_word(word: u8) -> MidiEvent {
    MidiEvent::new(0, 0, [NEW_WORD[0], NEW_WORD[1], word])
}

#[test]
fn a_change_while_it_plays_is_told_on_the_main_thread_once() {
    let mut rig = Rig::playing(64);
    rig.block(8, &EventBuffer::new());
    assert_eq!(rig.asked.callbacks(), 0, "nothing has changed");

    for word in [1, 2] {
        rig.block(8, &events([new_word(word)]));
        assert_eq!(rig.asked.callbacks(), 1);
        assert_eq!(rig.asked.dirty(), 0, "not from the audio thread");
        rig.plugin.call_on_main_thread_callback();
        assert_eq!(rig.asked.dirty(), 1);
        rig.block(8, &EventBuffer::new());
        rig.plugin.call_on_main_thread_callback();
        assert_eq!((rig.asked.callbacks(), rig.asked.dirty()), (0, 0));
    }
}

#[test]
fn a_change_from_another_thread_is_told_with_the_next_block_or_flush() {
    let mut rig = Rig::playing(64);
    let change = |rig: &Rig| {
        let inside = rig.inside.clone();
        std::thread::spawn(move || inside.changes.data_changed())
            .join()
            .unwrap();
    };
    change(&rig);
    rig.block(0, &EventBuffer::new());
    assert_eq!(rig.asked.callbacks(), 1);
    rig.plugin.call_on_main_thread_callback();
    assert_eq!(rig.asked.dirty(), 1);

    rig.stop();
    change(&rig);
    let params: PluginParams = rig.plugin.plugin_handle().get_extension().unwrap();
    let mut idle = rig.plugin.inactive_plugin_handle().unwrap();
    params.flush(&mut idle, &InputEvents::empty(), &mut OutputEvents::void());
    assert_eq!(rig.asked.callbacks(), 1);
    rig.plugin.call_on_main_thread_callback();
    assert_eq!(rig.asked.dirty(), 1);
}

#[test]
fn a_host_that_has_changed_texts_to_read_is_told() {
    let mut rig = Rig::playing(64);
    rig.inside.changes.texts_changed();
    rig.block(8, &EventBuffer::new());
    assert_eq!(rig.asked.callbacks(), 1);
    rig.plugin.call_on_main_thread_callback();
    let both = ParamRescanFlags::VALUES | ParamRescanFlags::TEXT;
    assert_eq!(rig.asked.rescans(), [both]);
    assert_eq!(rig.asked.dirty(), 0);
}

#[test]
fn a_song_brings_back_values_and_data() {
    let mut rig = Rig::playing(64);
    rig.block(
        8,
        &events([value(0, LEVEL, 0.25).as_ref(), new_word(5).as_ref()]),
    );
    let state = rig.state();
    let mut song = Vec::new();
    state.save(&rig.plugin.plugin_handle(), &mut song).unwrap();

    let mut other = Rig::idle();
    let state = other.state();
    let mut load = |song: &[u8]| state.load(&other.plugin.plugin_handle(), &mut &song[..]);
    assert!(load(&song[..song.len() - 30]).is_err());
    assert!(load(b"").is_err());
    assert!(other.asked.rescans().is_empty(), "nothing was loaded");
    assert_eq!(other.inside.values.get(LEVEL), Some(1.0));

    load(&song).unwrap();
    assert_eq!(other.asked.rescans(), [ParamRescanFlags::VALUES]);
    assert_eq!(other.inside.values.get(LEVEL), Some(0.25));
    assert_eq!(*other.inside.word.lock().unwrap(), [5]);
}

#[test]
fn a_plugin_without_a_window_says_so() {
    let mut rig = Rig::idle();
    let handle = rig.plugin.plugin_handle();
    assert!(handle.get_extension::<PluginGui>().is_none());
    assert!(handle.get_extension::<PluginTimer>().is_none());
}
