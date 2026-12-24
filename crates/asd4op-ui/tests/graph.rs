//! The wires of the graph say what passes: wide with the modulator's level, dark where nothing is
//! heard, and lime only where a heard operator reaches the output.

mod views;

use asd4op_engine::heard::Heard;
use asd4op_engine::{MatrixSource, NUM_OPS, OP_A, OP_B, OP_C, OP_D, Route, Shape, Target};
use asd4op_ui::{Screen, View};

const PANEL: [u8; 3] = [0x2C, 0x2A, 0x27];
const LINE: [u8; 3] = [0x45, 0x42, 0x3D];
const LABEL: [u8; 3] = [0xA8, 0xA4, 0x9B];
const ACCENT: [u8; 3] = [0xBF, 0xFF, 0x00];

const SCALE: usize = 4;

/// The pixels from left to right at a height of the graph, both ends in logical pixels.
fn row(view: &View, y: f64, from: usize, to: usize) -> Vec<[u8; 3]> {
    let mut screen = Screen::new(SCALE as f64);
    screen.draw(view);
    let first = (y * SCALE as f64) as usize * usize::from(screen.width());
    let pixels = screen.pixels().as_chunks::<4>().0;
    let row = &pixels[first + from * SCALE..first + to * SCALE];
    row.iter().map(|p| [p[0], p[1], p[2]]).collect()
}

/// The colour and the width, in logical pixels, of the wire from C straight down to A.
fn wire(view: &View) -> ([u8; 3], f64) {
    let row = row(view, 230.0, 135, 157);
    let colour = row[11 * SCALE];
    let width = row.iter().filter(|pixel| **pixel == colour).count();
    assert!(row[0] == PANEL && row[row.len() - 1] == PANEL);
    (colour, width as f64 / SCALE as f64)
}

fn with_c_at(level: f32) -> View {
    let mut view = views::new_sound();
    view.patch.ops[OP_C].level = level;
    view
}

#[test]
fn a_wire_is_as_wide_as_its_modulator_is_strong() {
    for (level, expected) in [(0.02, 1.6), (0.5, 3.75), (1.0, 6.0)] {
        let (colour, width) = wire(&with_c_at(level));
        assert_eq!(colour, LABEL);
        // Its edges may cut a pixel on both sides.
        let cut = 2.0 / SCALE as f64;
        assert!((width - expected).abs() <= cut, "{level}: {width}");
    }
}

type Change = fn(&mut View);

#[test]
fn a_wire_that_carries_nothing_is_dark_and_thin() {
    let changes: [(&str, Change); 5] = [
        ("C at 0", |view| view.patch.ops[OP_C].level = 0.0),
        ("C off", |view| view.patch.ops[OP_C].on = false),
        ("A at 0", |view| view.patch.ops[OP_A].level = 0.0),
        ("A off", |view| view.patch.ops[OP_A].on = false),
        ("A noise", |view| {
            view.patch.ops[OP_A].wave.shape = Shape::Noise;
        }),
    ];
    for (name, change) in changes {
        let mut view = with_c_at(1.0);
        change(&mut view);
        let (colour, width) = wire(&view);
        assert_eq!(colour, LINE, "{name}");
        assert!(width <= 1.5, "{name}: {width}");
    }
}

#[test]
fn a_wire_that_a_source_opens_is_light() {
    let mut view = with_c_at(0.0);
    view.patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::LevelC,
        amount: 0.5,
    };
    assert_eq!(wire(&view).0, LABEL);
}

/// Below A, and across the output line beside it.
fn output(view: &View) -> [[u8; 3]; 2] {
    let line = row(view, 390.0, 140, 152)[6 * SCALE];
    [line, row(view, 428.0, 60, 62)[SCALE]]
}

#[test]
fn the_output_is_lime_only_while_something_reaches_it() {
    assert_eq!(output(&views::new_sound()), [ACCENT; 2]);
    let mut silent = views::new_sound();
    silent.patch.ops[OP_A].level = 0.0;
    assert_eq!(output(&silent), [LINE; 2]);
    // B, C and D reach it only through A.
    for x in [OP_B, OP_C, OP_D] {
        silent.patch.ops[x].level = 1.0;
    }
    assert_eq!(output(&silent), [LINE; 2]);
}

/// Across the loop of C, right of its ring.
fn loop_colours(view: &View) -> bool {
    let row = row(view, 168.0, 172, 180);
    if row.contains(&LABEL) {
        return true;
    }
    assert!(row.contains(&LINE), "no loop");
    false
}

#[test]
fn feedback_has_a_loop_that_is_dark_while_it_is_not_heard() {
    let without = row(&with_c_at(1.0), 168.0, 172, 180);
    assert!(without.iter().all(|pixel| *pixel == PANEL));
    let mut view = with_c_at(1.0);
    view.patch.ops[OP_C].feedback = 0.1;
    assert!(loop_colours(&view));
    view.patch.ops[OP_C].on = false;
    assert!(!loop_colours(&view));
}

#[test]
fn in_every_state_the_output_line_says_whether_anything_is_heard() {
    for (name, view) in views::all() {
        let heard = Heard::of(&view.patch);
        let sounds = (0..NUM_OPS).any(|x| heard.carrier(x));
        let [_, output] = output(&view);
        assert_eq!(output != LINE, sounds, "{name}");
    }
}
