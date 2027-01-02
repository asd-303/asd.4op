//! Blocks of any length, and ports of any width.

mod support;

use clack_host::prelude::*;
use support::probe::Call;
use support::{LEFT_OVER, Rig, events, note_off, note_on};

const MOST: usize = 64;

fn stretches(rig: &Rig) -> Vec<usize> {
    let calls = rig.inside.calls().into_iter();
    let lengths = calls.filter_map(|call| match call {
        Call::Process(frames) => Some(frames),
        _ => None,
    });
    lengths.collect()
}

/// The probe itself also panics at a stretch that is empty or too long.
#[test]
fn a_stretch_is_never_empty_or_longer_than_was_said() {
    let mut rig = Rig::playing(MOST as u32);
    rig.block(1, &events([note_on(0)]));
    rig.inside.calls();
    for (frames, expected) in [
        (0, vec![]),
        (1, vec![1]),
        (37, vec![37]),
        (64, vec![64]),
        (65, vec![64, 1]),
        (203, vec![64, 64, 64, 11]),
    ] {
        let [left, right] = rig.block(frames, &EventBuffer::new());
        assert_eq!(left, vec![1.0; frames]);
        assert_eq!(right, vec![-1.0; frames]);
        assert_eq!(stretches(&rig), expected);
    }
    let [left, _] = rig.block(200, &events([note_off(70)]));
    assert!(left[..70].iter().all(|sample| *sample == 1.0));
    assert!(left[70..].iter().all(|sample| *sample == 0.0));
    assert_eq!(stretches(&rig), [64, 6, 64, 64, 2]);
}

#[test]
fn events_of_a_block_without_samples_are_heard() {
    let mut rig = Rig::playing(MOST as u32);
    rig.block(0, &events([note_on(0)]));
    let [left, _] = rig.block(3, &EventBuffer::new());
    assert_eq!(left, [1.0; 3]);
}

#[test]
fn a_host_may_give_one_channel_or_more_than_two() {
    let mut rig = Rig::playing(MOST as u32);
    for channels in [1, 2, 4] {
        let mut out = vec![vec![LEFT_OVER; 5]; channels];
        rig.process(
            &mut out,
            &events([note_on(0)]),
            &mut OutputEvents::void(),
            None,
        );
        for (channel, samples) in out.iter().enumerate() {
            let expected = [1.0, -1.0, 0.0, 0.0][channel];
            assert_eq!(*samples, [expected; 5], "{channel} of {channels}");
        }
    }
}

#[test]
fn what_a_plugin_leaves_out_is_silent_and_the_host_may_rest() {
    let mut rig = Rig::playing(MOST as u32);
    let mut play = |list: &EventBuffer| {
        let mut out = [vec![LEFT_OVER; 5], vec![LEFT_OVER; 5]];
        let status = rig.process(&mut out, list, &mut OutputEvents::void(), None);
        (out, status)
    };
    let (out, status) = play(&EventBuffer::new());
    assert_eq!(out, [[0.0; 5], [0.0; 5]]);
    assert_eq!(status, ProcessStatus::Sleep);
    let (_, status) = play(&events([note_on(2)]));
    assert_eq!(status, ProcessStatus::Continue);
}

#[test]
fn it_hears_when_the_host_begins_and_ends_to_play() {
    let mut rig = Rig::idle();
    rig.play(MOST as u32);
    assert_eq!(rig.inside.calls(), [Call::Start]);
    rig.stop();
    assert_eq!(rig.inside.calls(), [Call::Stop]);
}
