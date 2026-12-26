//! Once it is made, the engine in the worklet takes and gives back no memory, whatever it hears from the
//! page: that would hold up the sound, and memory that grows makes new views of it necessary.

use asd4op_browser::messages::LENGTH;
use asd4op_browser::page::Page;
use asd4op_browser::player::Player;
use asd4op_instrument::factory_sounds::FACTORY_SOUNDS;
use asd4op_ui::{Button, Modifiers};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: all of it is done by the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, place: *mut u8, layout: Layout) {
        CALLS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.dealloc(place, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The only test here: another one beside it would be counted too.
#[test]
fn the_player_takes_no_memory_after_its_start() {
    let (mut page, mut player) = (Page::new(), Player::new(48_000.0));
    page.resize(960, 640, false, 1.0);
    let mut waves = 0;
    for number in 0..FACTORY_SOUNDS.len() {
        // The arrow to the next preset.
        page.move_pointer(489.0, 31.0, Modifiers::default());
        page.press_button(Button::Left, Modifiers::default(), 1000.0 * number as f64);
        page.release_button(Button::Left);
        let rules = page.collect_values().expect("another sound");
        for key in 40..60 {
            page.press_note(key, 0.8);
        }
        while let Some(operator) = page.collect_tables() {
            let before = CALLS.load(Ordering::Relaxed);
            player.tables.copy_from_slice(&page.tables);
            player.take_tables(operator);
            assert_eq!(CALLS.load(Ordering::Relaxed), before, "tables");
            waves += 1;
        }

        let before = CALLS.load(Ordering::Relaxed);
        player.values.copy_from_slice(&page.values);
        player.take_values(rules);
        for numbers in page.played.numbers().as_chunks::<LENGTH>().0 {
            player.play(*numbers);
        }
        for _ in 0..40 {
            player.render(128);
        }
        assert_eq!(CALLS.load(Ordering::Relaxed), before, "sound {number}");

        page.release_typed();
        page.played.clear();
    }
    assert!(waves > 0, "some of the sounds have drawn waves");
}
