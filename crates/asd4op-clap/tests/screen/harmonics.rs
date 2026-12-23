//! The bars of a drawn wave on the live screen: each bar's height on the screen is the level its
//! partial sounds at, measured, at every size of the window; drawing while a note sounds does
//! not click; and a drawing comes back with the project.

use crate::rig::*;
use asd4op_clap::params::{OP_WAVE_BASE, Params};
use asd4op_clap::settings::SettingsFile;
use asd4op_engine::env::EnvParams;
use asd4op_engine::wave::{DRAWN_COUNTS, MAX_PARTIALS};
use asd4op_engine::{DRAWN_FADE_S, Engine, Levels, NUM_OPS, OP_A, Patch, Series, Tap};
use asd4op_ui::{Accent, Bars, Controls, Input, Point, Selection, bars};
use std::f64::consts::PI;
use std::sync::Arc;

const RATE: f32 = 48_000.0;
/// Samples measured.
const LEN: usize = 8192;
/// Cycles of the first partial in [`LEN`]: every partial falls on a bin of the spectrum, and the
/// tables are read between their samples.
const CYCLES: usize = 17;
/// Samples before a measurement, so that it starts on a steady sound.
const SETTLE: usize = 1024;
const BLOCK: usize = 64;

const WAVE_TAB: Point = Point::new(424.0, 80.0);
const PENCIL: Point = Point::new(900.0, 80.0);
const SCALES: [f64; 3] = [1.0, 1.5, 2.0];

fn hz() -> f64 {
    CYCLES as f64 * f64::from(RATE) / LEN as f64
}

/// A window of the base size at a scale.
fn window(scale: f64) -> (u16, u16) {
    ((960.0 * scale) as u16, (560.0 * scale) as u16)
}

/// Opens a screen on operator A's drawn wave, whose count of partials and series the host sets.
fn drawn_wave(params: &Arc<Params>, scale: f64, partials: u16, series: Series) -> TestScreen {
    let mut screen = TestScreen::new(params, SettingsFile::none(), window(scale));
    screen.click(WAVE_TAB);
    screen.click(PENCIL);
    let count = DRAWN_COUNTS.iter().position(|count| *count == partials);
    params.set(OP_WAVE_BASE[OP_A] + 2, count.unwrap() as f64);
    params.set(OP_WAVE_BASE[OP_A] + 3, f64::from(series as u8));
    screen
}

/// Where the bars of operator A are, in the screen's own units.
fn bars_of(params: &Params) -> Bars {
    let mut controls = Controls::new(Accent::default());
    controls.select(Selection {
        operator: OP_A,
        page: None,
        wave: true,
    });
    bars(&controls.view(&|id| params.get(id))).expect("the bars are shown")
}

/// The pointer, at a pixel of the window.
fn press_at(screen: &mut TestScreen, (x, y): (f64, f64)) {
    let at = screen.live.place(x, y);
    screen.press(at);
}

fn move_to(screen: &mut TestScreen, (x, y): (f64, f64)) {
    let at = screen.live.place(x, y);
    screen.move_to(at);
}

/// The pixel of the window at the middle of a bar, at the height of a level, as a pointer
/// gives it: in whole pixels.
fn pixel(bars: &Bars, scale: f64, place: usize, level: f64) -> (f64, f64) {
    let x = bars.bar(place).center().x * scale;
    let y = bars.top(level) * scale;
    (x.round(), y.round())
}

/// A level for each bar that differs from its neighbours', between 5 and 95 %.
fn wanted(place: usize) -> f64 {
    0.05 + 0.9 * ((place * 29) % 64) as f64 / 63.0
}

/// Draws across the bars in one drag, in steps over three bars at a time so that the bars
/// between are filled in, then clicks one bar to exactly 37 %. Returns that bar.
fn draw_across(screen: &mut TestScreen, bars: &Bars, scale: f64, series: Series) -> usize {
    let played: Vec<usize> = (0..bars.count)
        .filter(|place| series.contains(place + 1))
        .collect();
    press_at(screen, pixel(bars, scale, played[0], wanted(played[0])));
    for place in played.iter().skip(1).step_by(3).chain(played.last()) {
        move_to(screen, pixel(bars, scale, *place, wanted(*place)));
    }
    screen.release();
    let clicked = played[1];
    let x = bars.bar(clicked).center().x * scale;
    // Exactly at the height of 37 %, which need not be a whole pixel.
    press_at(screen, (x, bars.top(0.37) * scale));
    screen.release();
    clicked
}

/// Whether a pixel belongs to a bar: of the accent's hue, which no grey of the panel or of the
/// wave's line has, or darker than the panel, as the line is where it crosses a bar.
fn on_a_bar(pixel: u32) -> bool {
    let [_, r, g, b] = pixel.to_be_bytes();
    let hue = g.saturating_sub(b).max(r.saturating_sub(b));
    hue > 24 || r.max(g).max(b) < 0x24
}

/// The height of each bar in pixels of the window, as it is drawn: from the bottom of the bars
/// to the highest pixel of a bar in its columns.
fn heights_on_screen(screen: &TestScreen, bars: &Bars, scale: f64) -> Vec<f64> {
    let (width, _) = window(scale);
    let width = usize::from(width);
    let top = ((bars.plot.y0 * scale).round() as usize).saturating_sub(2);
    let bottom = (bars.plot.y1 * scale).round() as usize;
    (0..bars.count)
        .map(|place| {
            let bar = bars.bar(place);
            let columns = (bar.x0 * scale).ceil() as usize..(bar.x1 * scale).floor() as usize;
            let highest = columns
                .filter_map(|x| (top..bottom).find(|y| on_a_bar(screen.pixels[y * width + x])))
                .min();
            highest.map_or(0.0, |y| (bottom - y) as f64)
        })
        .collect()
}

/// Operator A alone, at [`hz`], with its envelope open and nothing that moves it.
fn alone(params: &Params) -> Patch {
    let mut patch = params.patch();
    for (x, op) in patch.ops.iter_mut().enumerate() {
        if x != OP_A {
            op.level = 0.0;
        }
    }
    let a = &mut patch.ops[OP_A];
    a.fixed = true;
    a.fixed_hz = hz() as f32;
    a.fixed_multi = 1.0;
    a.feedback = 0.0;
    a.level = 1.0;
    a.env = EnvParams {
        attack_s: 0.0,
        decay_s: 0.1,
        sustain: 1.0,
        release_s: 0.05,
    };
    patch
}

/// Operator A's own sound, playing the levels that the screen has drawn.
fn sound_of(params: &Params, samples: usize) -> Vec<f32> {
    let mut engine = Engine::with_drawn_waves(RATE, Arc::clone(params.drawn_waves()));
    engine.set_patch(&alone(params));
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    let mut sound = vec![0.0; samples];
    engine.render(&mut sound);
    sound
}

/// The amplitude of each of the first 64 partials, each from the bin it falls on.
fn amplitudes(sound: &[f32]) -> Vec<f64> {
    (1..=MAX_PARTIALS)
        .map(|n| {
            let bin = (CYCLES * n) as f64;
            let (mut re, mut im) = (0.0, 0.0);
            for (k, sample) in sound.iter().enumerate() {
                let angle = 2.0 * PI * bin * k as f64 / sound.len() as f64;
                re += f64::from(*sample) * angle.cos();
                im -= f64::from(*sample) * angle.sin();
            }
            2.0 * re.hypot(im) / sound.len() as f64
        })
        .collect()
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-30).log10()
}

#[test]
fn the_height_of_a_bar_is_the_level_its_partial_sounds_at() {
    for scale in SCALES {
        for partials in DRAWN_COUNTS {
            for series in Series::ALL {
                let case = format!("{} % {partials} {series:?}", scale * 100.0);
                let params = Arc::new(Params::default());
                let mut screen = drawn_wave(&params, scale, partials, series);
                let bars = bars_of(&params);
                assert_eq!(bars.count, usize::from(partials));
                let clicked = draw_across(&mut screen, &bars, scale, series);
                let levels = params.drawn_waves().levels(OP_A);
                assert_eq!(levels[clicked], 0.37, "{case}: set by the pointer");

                // What the screen shows, with no bar lit by the pointer.
                screen.live.handle(Input::PointerLeft);
                screen.update();
                let shown = heights_on_screen(&screen, &bars, scale);
                let plot = bars.plot.height() * scale;

                let heard = amplitudes(&sound_of(&params, SETTLE + LEN)[SETTLE..]);
                for place in 0..MAX_PARTIALS {
                    let n = place + 1;
                    let plays = place < bars.count && series.contains(n);
                    let level = f64::from(levels[place]);
                    if place < bars.count {
                        // The bar's height in pixels is its level, to the pixel.
                        let height = if plays { level * plot } else { 0.0 };
                        let off = shown[place] - height;
                        assert!(off.abs() <= 1.0, "{case}: bar {n} off by {off:.2} pixels");
                    }
                    if plays {
                        assert!(level > 0.0, "{case}: bar {n} was drawn");
                        assert_eq!(level, ((level * 1000.0).round() / 1000.0) as f32 as f64);
                        let off = db(heard[place] / level);
                        assert!(off.abs() <= 0.1, "{case}: partial {n} off by {off:.3} dB");
                    } else {
                        let amplitude = heard[place];
                        assert!(amplitude < 1e-4, "{case}: partial {n} at {amplitude}");
                    }
                }
            }
        }
    }
}

/// The largest step from one sample to the next.
fn steepest(sound: &[f32]) -> f32 {
    sound
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}

/// Operator A's steady sound with these levels, from the start of a note.
fn steady(levels: &Levels, params: &Params, samples: usize) -> Vec<f32> {
    let other = Params::default();
    other.drawn_waves().set_levels(OP_A, levels);
    let mut engine = Engine::with_drawn_waves(RATE, Arc::clone(other.drawn_waves()));
    engine.set_patch(&alone(params));
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    let mut sound = vec![0.0; samples];
    engine.render(&mut sound);
    sound
}

#[test]
fn drawing_while_a_note_sounds_is_heard_within_the_fade_and_does_not_click() {
    let params = Arc::new(Params::default());
    let mut screen = drawn_wave(&params, 1.0, 64, Series::All);
    let bars = bars_of(&params);
    let mut engine = Engine::with_drawn_waves(RATE, Arc::clone(params.drawn_waves()));
    engine.set_patch(&alone(&params));
    engine.set_tap(Tap::Op(OP_A));
    engine.note_on(60, 1.0);
    let mut sound = vec![0.0; SETTLE];
    engine.render(&mut sound);
    let block = |engine: &mut Engine, sound: &mut Vec<f32>| {
        let mut next = [0.0; BLOCK];
        engine.render(&mut next);
        sound.extend(next);
    };

    // A drag across the bars, a block between each move, and every set of levels it gave.
    let mut visited = vec![params.drawn_waves().levels(OP_A)];
    press_at(&mut screen, pixel(&bars, 1.0, 0, 0.9));
    for place in 1..bars.count {
        let level = if place % 2 == 0 { 0.8 } else { 0.1 };
        move_to(&mut screen, pixel(&bars, 1.0, place, level));
        visited.push(params.drawn_waves().levels(OP_A));
        block(&mut engine, &mut sound);
    }
    screen.release();
    let fade = (DRAWN_FADE_S * RATE) as usize;
    for _ in 0..2 * fade / BLOCK + 2 {
        block(&mut engine, &mut sound);
    }
    let limit = visited
        .iter()
        .map(|levels| steepest(&steady(levels, &params, 2048)[SETTLE..]))
        .fold(0.0, f32::max);
    let worst = steepest(&sound[SETTLE..]);
    assert!(worst <= 1.05 * limit, "{worst} > {limit}");

    // One click: heard in full once the fade from the levels before is over.
    let clicked_at = sound.len();
    let before = params.drawn_waves().levels(OP_A);
    screen.click(Point::new(bars.bar(5).center().x, bars.top(0.3)));
    let after = params.drawn_waves().levels(OP_A);
    assert_ne!(after, before);
    for _ in 0..(fade + BLOCK) / BLOCK + 32 {
        block(&mut engine, &mut sound);
    }
    let expected = steady(&after, &params, sound.len());
    let heard_from = clicked_at + fade + BLOCK;
    let difference = sound[heard_from..]
        .iter()
        .zip(&expected[heard_from..])
        .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(difference < 1e-5, "{difference}");
    // And not before: the fade is heard.
    let early = sound[clicked_at..clicked_at + BLOCK]
        .iter()
        .zip(&expected[clicked_at..])
        .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
    assert!(early > 1e-3, "{early}");
}

#[test]
fn a_drawing_comes_back_with_the_project() {
    let (mut host, params) = playing();
    let mut screen = drawn_wave(&params, 1.0, 32, Series::Odd);
    let bars = bars_of(&params);
    draw_across(&mut screen, &bars, 1.0, Series::Odd);
    screen.live.handle(Input::PointerLeft);
    screen.update();
    let drawn: [Levels; NUM_OPS] = std::array::from_fn(|x| params.drawn_waves().levels(x));
    let project = host.save();
    drop(screen);

    let (mut host, reopened) = playing();
    host.load(&project);
    let loaded: [Levels; NUM_OPS] = std::array::from_fn(|x| reopened.drawn_waves().levels(x));
    assert_eq!(loaded, drawn);
    let screen = TestScreen::new(&reopened, SettingsFile::none(), window(1.0));
    let expected = {
        let mut screen = TestScreen::new(&params, SettingsFile::none(), window(1.0));
        screen.update();
        screen.pixels
    };
    assert_same_picture(&screen.pixels, &expected);
}

/// Run by hand:
/// `cargo test --release -p asd4op-clap --test screen -- --ignored --nocapture drawing_times`.
/// The target is 8 ms for 99 % of the pictures while drawing at 200 %: each move of the pointer
/// sets levels, makes the wave's tables and draws the display again.
#[test]
#[ignore = "measures, checks nothing"]
fn drawing_times() {
    let scale = 2.0;
    let params = Arc::new(Params::default());
    let mut screen = drawn_wave(&params, scale, 64, Series::All);
    let bars = bars_of(&params);
    press_at(&mut screen, pixel(&bars, scale, 0, 0.5));
    screen.update();
    let mut times: Vec<std::time::Duration> = (0..2000)
        .map(|step| {
            // Back and forth over all the bars, up and down.
            let place = (step % 126).min(125 - step % 126) % 64;
            let level = 0.5 + 0.45 * (step as f64 / 7.0).sin();
            let start = std::time::Instant::now();
            move_to(&mut screen, pixel(&bars, scale, place, level));
            screen.update();
            start.elapsed()
        })
        .collect();
    screen.release();
    times.sort();
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize];
    let ms = |time: std::time::Duration| time.as_secs_f64() * 1000.0;
    println!(
        "drawing at 200 %: median {:.2} ms, 99 % within {:.2} ms, worst {:.2} ms",
        ms(at(0.5)),
        ms(at(0.99)),
        ms(at(1.0))
    );
}
