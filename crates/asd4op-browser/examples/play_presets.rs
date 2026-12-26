//! What the page does, without a browser: goes through the factory presets with the arrow on the screen,
//! plays a chord on each, and writes the samples of both sides and the picture into files. The checks
//! of the page do the same in wasm and compare.
//!
//! `cargo run --release -p asd4op-browser --example play_presets -- FOLDER`

use asd4op_browser::messages::LENGTH;
use asd4op_browser::page::Page;
use asd4op_browser::player::Player;
use asd4op_instrument::factory_sounds::FACTORY_SOUNDS;
use asd4op_ui::{Button, Modifiers};
use std::path::Path;
use std::time::Instant;

/// As in `checks/synth.mjs`.
const SAMPLE_RATE: f32 = 48_000.0;
const FRAMES: usize = 128;
const BLOCKS: usize = 1125;
const RELEASED: usize = 750;
const CHORD: [u8; 3] = [48, 60, 67];
const VELOCITY: f32 = 0.8;
/// The arrow to the next preset, at 100 %.
const NEXT_PRESET: (f64, f64) = (489.0, 31.0);

fn tell(page: &mut Page, player: &mut Player) {
    if let Some(rules) = page.collect_values() {
        player.values.copy_from_slice(&page.values);
        player.take_values(rules);
    }
    while let Some(operator) = page.collect_tables() {
        player.tables.copy_from_slice(&page.tables);
        player.take_tables(operator);
    }
    page.play_screen();
    for numbers in page.played.numbers().as_chunks::<LENGTH>().0 {
        player.play(*numbers);
    }
    page.played.clear();
}

fn main() {
    let folder = std::env::args().nth(1).expect("a folder for the files");
    let folder = Path::new(&folder);
    let mut player = Player::new(SAMPLE_RATE);
    let mut page = Page::new();
    page.resize(960, 640, false, 1.0);
    page.update(0.0);
    let write = |name: String, numbers: Vec<[u8; 4]>| {
        std::fs::write(folder.join(name), numbers.as_flattened()).expect("a file");
    };
    let picture = |page: &Page| {
        page.pixels
            .iter()
            .map(|pixel| pixel.to_le_bytes())
            .collect()
    };
    write("new.rgba".into(), picture(&page));
    for number in 0..FACTORY_SOUNDS.len() {
        let now = 1000.0 * (number + 1) as f64;
        let (x, y) = NEXT_PRESET;
        page.move_pointer(x, y, Modifiers::default());
        page.press_button(Button::Left, Modifiers::default(), now);
        page.release_button(Button::Left);
        page.leave();
        page.update(now);
        write(format!("{number}.rgba"), picture(&page));

        for key in CHORD {
            page.press_note(key, VELOCITY);
        }
        tell(&mut page, &mut player);
        let mut samples = Vec::with_capacity(BLOCKS * FRAMES * 2);
        let start = Instant::now();
        for block in 0..BLOCKS {
            if block == RELEASED {
                page.release_typed();
                tell(&mut page, &mut player);
            }
            player.render(FRAMES);
            let both = player.left[..FRAMES].iter().zip(&player.right[..FRAMES]);
            samples
                .extend(both.flat_map(|(left, right)| [left.to_le_bytes(), right.to_le_bytes()]));
        }
        let share = start.elapsed().as_secs_f64() / (samples.len() as f64 / 2.0 / 48_000.0);
        write(format!("{number}.f32"), samples);
        println!("{number} {:.2} %", 100.0 * share);
        // The next one begins in silence, and with the same random numbers.
        page.midi([0xB0, 120, 0]);
        tell(&mut page, &mut player);
    }
}
