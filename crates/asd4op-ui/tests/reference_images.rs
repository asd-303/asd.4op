//! Compares the screen with the pictures in `reference/`.
//!
//! After a wanted change of the look, draw them again, look at them, and commit them:
//!
//! ```sh
//! REFRESH_REFERENCES=1 cargo test -p asd4op-ui --test reference_images
//! ```
//!
//! When a picture differs, the new one is written to cargo's `target/tmp` for a look.

mod views;

use asd4op_ui::{Knob, Screen, Upright, View};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

const SCALES: [u32; 3] = [100, 150, 200];

/// Rounding differs a little between processors, mostly at the edges of shapes. A channel
/// may be off by this much anywhere.
const SMALL_DIFFERENCE: u8 = 8;
/// So many pixels in a million may be off by more than that.
const LARGER_DIFFERENCES_PER_MILLION: usize = 20;

struct Picture {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

fn blank(view: &View, scale: f64) -> Screen {
    match view.keyboard {
        Some(_) => Screen::with_keyboard(scale),
        None => Screen::new(scale),
    }
}

fn picture(screen: &Screen) -> Picture {
    let pixels = screen.pixels().as_chunks::<4>().0;
    assert!(pixels.iter().all(|p| p[3] == 255), "see-through pixels");
    Picture {
        width: screen.width().into(),
        height: screen.height().into(),
        rgb: pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
    }
}

fn draw(view: &View, percent: u32) -> Picture {
    let mut screen = blank(view, f64::from(percent) / 100.0);
    screen.draw(view);
    picture(&screen)
}

fn write(path: &Path, picture: &Picture) {
    let file = BufWriter::new(File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&picture.rgb).unwrap();
}

fn read(path: &Path) -> Picture {
    let file = File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info().unwrap();
    let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut rgb).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    Picture {
        width: info.width,
        height: info.height,
        rgb,
    }
}

fn difference(actual: &Picture, expected: &Picture) -> Result<(), String> {
    let size = |p: &Picture| (p.width, p.height);
    if size(actual) != size(expected) {
        return Err(format!("{:?}, not {:?}", size(actual), size(expected)));
    }
    let pairs = actual.rgb.chunks(3).zip(expected.rgb.chunks(3));
    let larger = pairs
        .filter(|(a, b)| {
            a.iter()
                .zip(*b)
                .any(|(a, b)| a.abs_diff(*b) > SMALL_DIFFERENCE)
        })
        .count();
    let pixels = (actual.width * actual.height) as usize;
    if larger * 1_000_000 > pixels * LARGER_DIFFERENCES_PER_MILLION {
        return Err(format!("{larger} of {pixels} pixels differ"));
    }
    Ok(())
}

/// Compares pictures with their references by the names of their files, or draws those again.
fn compare(pictures: impl Iterator<Item = (String, Picture)>) {
    let references = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference");
    let refresh = std::env::var_os("REFRESH_REFERENCES").is_some();
    if refresh {
        fs::create_dir_all(&references).unwrap();
    }
    let mut problems = Vec::new();
    for (file, actual) in pictures {
        if refresh {
            write(&references.join(&file), &actual);
        } else if let Err(problem) = difference(&actual, &read(&references.join(&file))) {
            let seen = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(&file);
            write(&seen, &actual);
            problems.push(format!("{file}: {problem}, see {}", seen.display()));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn main_states_match_their_reference_images() {
    let states = views::all().into_iter();
    compare(states.flat_map(|(name, view)| {
        SCALES.map(|percent| {
            let actual = draw(&view, percent);
            assert_eq!(actual.width, 960 * percent / 100);
            let height = if view.keyboard.is_some() { 640 } else { 560 };
            assert_eq!(actual.height, height * percent / 100);
            (format!("{name}-{percent}.png"), actual)
        })
    }));
}

/// A phone that is held upright, with two pixels for each of a page.
#[test]
fn the_upright_screen_matches_its_reference_images() {
    let keyboard = views::keyboard().keyboard;
    let states = [
        ("envelope", views::envelope(), false),
        ("graph", views::envelope(), true),
        ("lfo", views::lfo(), false),
        ("lfo-held", views::lfo_held(), false),
        ("filter", views::filter(), false),
        ("saturation", views::saturation(), false),
        ("filter-unknown", views::filter_unknown(), false),
        ("drawn", views::drawn_typed(), false),
        ("matrix", views::matrix(), false),
        ("global", views::fixed_start(), false),
        ("presets", views::presets_kind(), false),
    ];
    compare(states.into_iter().map(|(name, view, shows_graph)| {
        let view = View { keyboard, ..view };
        let mut upright = Upright::default();
        if shows_graph {
            upright.press_operators(&view);
        }
        let mut screen = Screen::upright(2.0);
        screen.draw_upright(&view, upright);
        (format!("upright-{name}-200.png"), picture(&screen))
    }));
}

#[test]
fn the_tolerance_still_notices_a_small_turn_of_one_knob() {
    let before = views::envelope();
    let mut after = before.clone();
    after.readouts[Knob::Level].position += 0.01;
    for percent in SCALES {
        assert!(difference(&draw(&after, percent), &draw(&before, percent)).is_err());
    }
}
