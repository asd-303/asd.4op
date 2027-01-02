//! A panic in the author's code gives silence, and the host goes on.

mod support;

use clack_host::prelude::*;
use support::probe::{LEVEL, Moment};
use support::{LEFT_OVER, Rig, events, note_on, value};

fn panic_at(rig: &Rig, moment: impl Into<Option<Moment>>) {
    *rig.inside.panics.lock().unwrap() = moment.into();
}

/// Plays a block and says whether all of it is silent. `process` has to succeed.
fn is_silent(rig: &mut Rig, list: &EventBuffer) -> bool {
    let mut out = vec![vec![LEFT_OVER; 100]; 3];
    rig.process(&mut out, list, &mut OutputEvents::void(), None);
    out.iter().flatten().all(|sample| *sample == 0.0)
}

#[test]
fn a_panic_while_it_plays_silences_it_until_it_is_activated_again() {
    for moment in [Moment::Block, Moment::Event, Moment::Process, Moment::Next] {
        let mut rig = Rig::playing(64);
        assert!(!is_silent(&mut rig, &events([note_on(0)])));
        panic_at(&rig, moment);
        let list = events([note_on(70).as_ref(), value(80, LEVEL, 0.5).as_ref()]);
        assert!(is_silent(&mut rig, &list), "{moment:?}");
        assert_eq!(rig.inside.values.get(LEVEL), Some(0.5), "songs keep it");

        panic_at(&rig, None);
        rig.inside.calls();
        let list = events([note_on(0).as_ref(), value(0, LEVEL, 0.25).as_ref()]);
        assert!(is_silent(&mut rig, &list), "{moment:?}");
        assert_eq!(rig.inside.calls(), [], "no one knows what state it is in");
        assert_eq!(rig.inside.values.get(LEVEL), Some(0.25));

        rig.stop();
        rig.play(64);
        assert!(!is_silent(&mut rig, &events([note_on(0)])), "{moment:?}");
    }
}

#[test]
fn a_silenced_plugin_still_sends_the_edits_of_its_user() {
    let mut rig = Rig::playing(64);
    panic_at(&rig, Moment::Process);
    rig.inside.values.begin_edit(LEVEL);
    let mut sent = EventBuffer::new();
    let mut out = [vec![0.0; 4], vec![0.0; 4]];
    let nothing = EventBuffer::new();
    rig.process(&mut out, &nothing, &mut sent.as_output(), None);
    assert_eq!(sent.len(), 1);
}

#[test]
fn a_panic_when_the_host_begins_or_ends_to_play_does_no_harm() {
    let mut rig = Rig::idle();
    panic_at(&rig, Moment::Start);
    rig.play(64);
    assert!(is_silent(&mut rig, &events([note_on(0)])));
    panic_at(&rig, Moment::Stop);
    rig.stop();
    panic_at(&rig, None);
    rig.play(64);
    panic_at(&rig, Moment::Stop);
    rig.stop();
    panic_at(&rig, None);
    rig.play(64);
    assert!(!is_silent(&mut rig, &events([note_on(0)])));
}

#[test]
fn a_panic_on_the_main_thread_is_an_error_for_the_host() {
    let mut rig = Rig::idle();
    let state = rig.state();
    let handle = rig.plugin.plugin_handle();
    let mut song = Vec::new();
    state.save(&handle, &mut song).unwrap();
    *rig.inside.panics.lock().unwrap() = Some(Moment::Save);
    assert!(state.save(&handle, &mut Vec::new()).is_err());
    *rig.inside.panics.lock().unwrap() = Some(Moment::Load);
    assert!(state.load(&handle, &mut &song[..]).is_err());
    *rig.inside.panics.lock().unwrap() = Some(Moment::Audio);
    let config = PluginAudioConfiguration {
        sample_rate: 48_000.0,
        min_frames_count: 1,
        max_frames_count: 64,
    };
    assert!(rig.plugin.activate(|_, _| (), config).is_err());
    *rig.inside.panics.lock().unwrap() = None;
    rig.play(64);
    assert!(!is_silent(&mut rig, &events([note_on(0)])));
}
