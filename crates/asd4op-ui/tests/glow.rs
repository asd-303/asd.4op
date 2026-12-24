//! What sounds has a small glow around it, and nothing else has one.

mod views;

use asd4op_engine::algorithm::algorithm;
use asd4op_engine::{Lfo, NUM_ALGORITHMS, NUM_OPS, OP_B, Target};
use asd4op_ui::{Accent, Display, Page, Screen, View};
use std::ops::Range;

const SCALES: [f64; 3] = [1.0, 1.5, 2.0];
const ACCENT: [u8; 3] = [0xBF, 0xFF, 0x00];
const PANEL: [u8; 3] = [0x2C, 0x2A, 0x27];
const LINE: [u8; 3] = [0x45, 0x42, 0x3D];

/// The design: a blur with a standard deviation of 2 logical pixels, at 45 %.
const SPREAD: f64 = 2.0;
const STRENGTH: f64 = 0.45;
/// How far the glow, which is made of steps one logical pixel wide, may be from the smooth blur,
/// in steps of a channel.
const TOLERANCE: f64 = 12.0;

fn drawn(view: &View, scale: f64) -> Screen {
    let mut screen = Screen::new(scale);
    screen.draw(view);
    screen
}

fn pixel(screen: &Screen, x: usize, y: usize) -> [u8; 3] {
    let at = (y * usize::from(screen.width()) + x) * 4;
    [0, 1, 2].map(|channel| screen.pixels()[at + channel])
}

/// The pixel that a point given in logical pixels lies in.
fn pixel_at(screen: &Screen, scale: f64, (x, y): (f64, f64)) -> [u8; 3] {
    pixel(screen, (x * scale) as usize, (y * scale) as usize)
}

/// How strong the blur of a long line is, `away` whole pixels from its edge.
fn blur_beside_a_line(away: usize, line_width: usize, scale: f64) -> f64 {
    let spread = SPREAD * scale;
    let bell = |distance: usize| (-0.5 * (distance as f64 / spread).powi(2)).exp();
    let all = bell(0) + 2.0 * (1..50).map(bell).sum::<f64>();
    let line: f64 = (away + 1..=away + line_width).map(bell).sum();
    STRENGTH * line / all
}

fn assert_output_line_glows(name: &str, view: &View) {
    for scale in SCALES {
        let screen = drawn(view, scale);
        let column = (60.0 * scale) as usize;
        let (top, bottom) = ((426.0 * scale) as usize, (430.0 * scale) as usize);
        let line = pixel(&screen, column, top);
        for away in 0..(8.0 * scale) as usize {
            let blur = blur_beside_a_line(away, bottom - top, scale);
            for row in [top - 1 - away, bottom + away] {
                let seen = pixel(&screen, column, row);
                for channel in 0..3 {
                    let panel = f64::from(PANEL[channel]);
                    let expected = panel + (f64::from(line[channel]) - panel) * blur;
                    let off = (f64::from(seen[channel]) - expected).abs();
                    assert!(
                        off <= TOLERANCE,
                        "{name} at {scale}, {away} px away: {seen:?}, not {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_output_line_glows_as_designed_in_every_state_and_accent() {
    for (name, view) in views::all() {
        assert_output_line_glows(name, &view);
    }
    for accent in Accent::ALL {
        let view = View {
            accent,
            ..views::envelope()
        };
        assert_output_line_glows(accent.name(), &view);
    }
}

/// Between the disc of operator B and its ring, and just above the level part of its envelope.
const BESIDE_B: [(f64, f64); 2] = [(111.0, 212.5), (600.0, 215.5)];

#[test]
fn the_selected_operator_and_its_envelope_glow_while_it_is_on() {
    let on = views::envelope();
    let mut off = on.clone();
    off.patch.ops[OP_B].on = false;
    for scale in SCALES {
        for point in BESIDE_B {
            let glow = pixel_at(&drawn(&on, scale), scale, point);
            assert!(glow[1] > PANEL[1] + 12, "{point:?} at {scale}: {glow:?}");
            assert_eq!(pixel_at(&drawn(&off, scale), scale, point), PANEL);
        }
    }
}

#[test]
fn an_operator_that_is_not_selected_does_not_glow() {
    let view = View {
        display: Display::Page(Page::Main),
        ..views::envelope()
    };
    for scale in SCALES {
        assert_eq!(pixel_at(&drawn(&view, scale), scale, BESIDE_B[0]), PANEL);
    }
}

#[test]
fn the_wave_of_the_main_page_glows() {
    // Just above the crest of the first cycle.
    for scale in SCALES {
        let glow = pixel_at(&drawn(&views::main(), scale), scale, (383.5, 122.4));
        assert!(glow[1] > PANEL[1] + 12, "at {scale}: {glow:?}");
    }
}

#[test]
fn the_curve_of_the_pitch_page_glows_while_it_is_on() {
    let on = views::pitch();
    let mut off = on.clone();
    off.patch.pitch_envelope.on = false;
    // Just above the end, where the pitch is back on the note.
    const ABOVE: (f64, f64) = (900.0, 174.5);
    for scale in SCALES {
        let glow = pixel_at(&drawn(&on, scale), scale, ABOVE);
        assert!(glow[1] > PANEL[1] + 12, "at {scale}: {glow:?}");
        assert_eq!(pixel_at(&drawn(&off, scale), scale, ABOVE), PANEL);
    }
}

#[test]
fn the_wave_of_the_lfo_glows_while_it_moves_something() {
    let moving = views::lfo();
    let with = |change: fn(&mut Lfo)| {
        let mut view = moving.clone();
        change(&mut view.patch.lfo);
        view
    };
    let upside_down = with(|lfo| lfo.amount = -lfo.amount);
    // Just above the first crest, where the line is 4 px wide. Upside down it is where the first
    // trough was.
    let above = |cycles: f64| (308.0 + 604.0 / 3.0 * cycles, 234.0 - 0.6 * 106.2 - 3.5);
    for (view, crest, trough) in [(&moving, 0.25, 0.75), (&upside_down, 0.75, 0.25)] {
        for scale in SCALES {
            let screen = drawn(view, scale);
            let glow = pixel_at(&screen, scale, above(crest));
            assert!(glow[1] > PANEL[1] + 12, "at {scale}: {glow:?}");
            assert_eq!(pixel_at(&screen, scale, above(trough)), PANEL);
            for still in [
                with(|lfo| lfo.on = false),
                with(|lfo| lfo.target = Target::None),
                with(|lfo| lfo.amount = 0.0),
            ] {
                let still = drawn(&still, scale);
                assert_eq!(pixel_at(&still, scale, above(crest)), PANEL);
            }
        }
    }
}

/// The columns of the lines from operators down to the output, in a row of the graph that
/// nothing else crosses.
fn output_lines(screen: &Screen, y: usize) -> Vec<Range<usize>> {
    let mut lines: Vec<Range<usize>> = Vec::new();
    for x in 0..usize::from(screen.width()) * 268 / 960 {
        if pixel(screen, x, y) != ACCENT {
            continue;
        }
        match lines.last_mut() {
            Some(line) if line.end == x => line.end += 1,
            _ => lines.push(x..x + 1),
        }
    }
    lines
}

#[test]
fn the_output_line_of_an_operator_that_is_off_is_plain_grey() {
    for scale in SCALES {
        let at = |logical: f64| (logical * scale) as usize;
        for number in 1..=NUM_ALGORITHMS as u8 {
            let carriers: Vec<usize> = (0..NUM_OPS)
                .filter(|x| algorithm(number).carriers & (1 << x) != 0)
                .collect();
            let mut view = views::main();
            view.patch.algorithm = number;
            // C and D are at level 0 in a new sound, and would be as grey as if they were off.
            view.patch.ops.iter_mut().for_each(|op| op.level = 1.0);
            let all_on = drawn(&view, scale);
            // Between the lowest operator and the glow of the output line.
            let rows = at(401.0)..at(421.0);
            let lines = output_lines(&all_on, rows.start);
            assert_eq!(lines.len(), carriers.len(), "algorithm {number}");

            for on in 0..1 << NUM_OPS {
                for (x, op) in view.patch.ops.iter_mut().enumerate() {
                    op.on = on & (1 << x) != 0;
                }
                let screen = drawn(&view, scale);
                let state = format!("algorithm {number} at {scale}, on: {on:04b}");
                for y in rows.clone() {
                    for (line, carrier) in lines.iter().zip(&carriers) {
                        for x in line.start - at(8.0)..line.end + at(8.0) {
                            let expected = if view.patch.ops[*carrier].on {
                                pixel(&all_on, x, y)
                            } else if line.contains(&x) {
                                LINE
                            } else {
                                PANEL
                            };
                            assert_eq!(pixel(&screen, x, y), expected, "{state}, ({x}, {y})");
                        }
                    }
                }
                // Across the line that they all run into, left of the first operator.
                let sounds = carriers.iter().any(|x| view.patch.ops[*x].on);
                for y in at(420.0)..at(436.0) {
                    let expected = if sounds {
                        pixel(&all_on, at(45.0), y)
                    } else if (at(426.0)..at(430.0)).contains(&y) {
                        LINE
                    } else {
                        PANEL
                    };
                    assert_eq!(pixel(&screen, at(45.0), y), expected, "{state}, row {y}");
                }
            }
        }
    }
}

#[test]
fn the_curve_of_the_filter_page_glows_while_the_filter_is_on() {
    let on = views::filter();
    let mut off = on.clone();
    off.patch.filter.on = false;
    // Just above the level part, far below the filter's frequency.
    const ABOVE: (f64, f64) = (330.0, 169.5);
    for scale in SCALES {
        let glow = pixel_at(&drawn(&on, scale), scale, ABOVE);
        assert!(glow[1] > PANEL[1] + 12, "at {scale}: {glow:?}");
        assert_eq!(pixel_at(&drawn(&off, scale), scale, ABOVE), PANEL);
    }
}
