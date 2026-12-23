//! The sound does not depend on whether someone looks at the screen.

use crate::rig::*;
use asd4op_clap::params::{OP_BASE, Params};
use asd4op_clap::settings::SettingsFile;
use asd4op_ui::Vec2;
use clack_host::events::event_types::NoteOnEvent;
use clack_host::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const FULL: (u16, u16) = (960, 560);
const BLOCKS: usize = 1500;
/// B's level.
const LEVEL: usize = OP_BASE[1] + 2;

/// Plays a chord. `between` runs before each block, with its number.
fn play(host: &mut Host, mut between: impl FnMut(usize)) -> Vec<f32> {
    let mut sound = Vec::new();
    for block in 0..BLOCKS {
        let mut events = EventBuffer::new();
        if block == 0 {
            for key in [60u16, 64, 67] {
                events.push(&NoteOnEvent::new(0, Pckn::new(0u16, 0u16, key, 0u32), 0.8));
            }
        }
        between(block);
        sound.extend(host.block(&events).0);
    }
    assert!(sound.iter().any(|sample| sample.abs() > 0.01), "silence");
    sound
}

/// Uses and draws a screen on a thread of its own, as a window does, until told to stop.
/// Returns how many pictures were drawn.
fn look_around(params: Arc<Params>, stop: &AtomicBool) -> usize {
    let mut drawn = 0;
    while !stop.load(Ordering::Relaxed) {
        // Opened anew each time.
        let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
        for place in [OPERATOR_B, LOGO, AMBER, ALGORITHM_NAME, OPERATOR_A] {
            screen.click(place);
            drawn += usize::from(screen.update());
        }
    }
    drawn
}

#[test]
fn a_busy_screen_leaves_the_sound_as_it_is() {
    let (mut host, _) = playing();
    let expected = play(&mut host, |_| ());

    let (mut host, params) = playing();
    let stop = AtomicBool::new(false);
    let (sound, drawn) = std::thread::scope(|scope| {
        let looking = scope.spawn(|| look_around(params, &stop));
        let sound = play(&mut host, |_| ());
        stop.store(true, Ordering::Relaxed);
        (sound, looking.join().unwrap())
    });
    assert!(drawn > 0);
    assert_eq!(sound, expected);
}

#[test]
fn a_drag_sounds_the_same_as_the_values_it_sets() {
    let (mut host, params) = playing();
    let mut screen = TestScreen::new(&params, SettingsFile::none(), FULL);
    let mut values = Vec::new();
    screen.press(OPERATOR_B);
    let dragged = play(&mut host, |block| {
        let way = (block as f64 / 10.0).sin() * 60.0;
        screen.move_to(OPERATOR_B + Vec2::new(0.0, way));
        if block % 16 == 0 {
            screen.update();
        }
        values.push(params.get(LEVEL));
    });
    assert!(values.iter().any(|value| *value != values[0]));

    // The same values without a screen.
    let (mut host, params) = playing();
    let set = play(&mut host, |block| params.set(LEVEL, values[block]));
    assert_eq!(dragged, set);
}
