//! The accent colour is for what sounds. What is off is grey in every colour the user can choose; only
//! the marks of what is chosen, such as the square of a switch, keep the accent.

// Only some of them are needed here.
#[allow(dead_code)]
mod views;

use asd4op_engine::{MatrixSource, OP_B, Route, Shape, Target};
use asd4op_ui::{Accent, Screen, View};

/// The corners of a part of the screen, in logical pixels.
type Region = (f64, f64, f64, f64);

/// Under the header of the large panel, down to the lowest line of text there.
const PLOT: Region = (284.0, 97.0, 936.0, 284.0);
/// On the main page, where the panel is higher.
const HIGH_PLOT: Region = (284.0, 97.0, 936.0, 398.0);
const LOOP_LENGTH: Region = (640.0, 284.0, 936.0, 306.0);
const KNOBS: Region = (284.0, 320.0, 936.0, 560.0);
const UPPER_KNOBS: Region = (284.0, 320.0, 936.0, 430.0);
/// The upper row on the wave page without the switch at its right end, and the lower one.
const PHASE_AND_SYNC: Region = (284.0, 320.0, 700.0, 430.0);
const LOWER_KNOBS: Region = (284.0, 440.0, 936.0, 560.0);
/// On the global page. Those beside them are of the unison.
const SHAPER_KNOBS: Region = (284.0, 320.0, 545.0, 430.0);
/// Under the plot of that page, over the knobs of the unison.
const FIXED_START: Region = (545.0, 280.0, 936.0, 306.0);
/// B in the graph of algorithm 3, without the lines under it.
const OPERATOR_B: Region = (80.0, 200.0, 141.0, 262.0);

fn drawn(view: &View, accent: Accent) -> Screen {
    let view = View {
        accent,
        ..view.clone()
    };
    let mut screen = Screen::new(1.0);
    screen.draw(&view);
    screen
}

/// Whether a region looks the same in every accent, so that none of it is in the accent.
fn is_grey(view: &View, (left, top, right, bottom): Region) -> bool {
    let first = drawn(view, Accent::ALL[0]);
    let width = usize::from(first.width());
    Accent::ALL[1..].iter().all(|accent| {
        let other = drawn(view, *accent);
        (top as usize..bottom as usize).all(|y| {
            let row = 4 * (y * width + left as usize)..4 * (y * width + right as usize);
            first.pixels()[row.clone()] == other.pixels()[row]
        })
    })
}

/// These regions have the accent while the part is on, and none of it while it is off.
fn assert_grey_when_off(name: &str, on: &View, turn_off: fn(&mut View), regions: &[Region]) {
    let mut off = on.clone();
    turn_off(&mut off);
    for region in regions {
        assert!(!is_grey(on, *region), "{name}, on: {region:?}");
        assert!(is_grey(&off, *region), "{name}, off: {region:?}");
    }
}

#[test]
fn an_operator_that_is_off_is_grey() {
    let off = |view: &mut View| view.patch.ops[OP_B].on = false;
    let envelope = [PLOT, LOOP_LENGTH, KNOBS, OPERATOR_B];
    assert_grey_when_off("envelope", &views::shaped(), off, &envelope);
    let mut wave = views::wave();
    let regions = [PLOT, PHASE_AND_SYNC, LOWER_KNOBS, OPERATOR_B];
    for shape in Shape::ALL {
        wave.patch.ops[OP_B].wave.shape = shape;
        if shape == Shape::Saw {
            assert_grey_when_off("wave", &wave, off, &regions);
        } else {
            assert_grey_when_off("wave", &wave, off, &[PLOT, LOWER_KNOBS]);
        }
    }
}

#[test]
fn the_filter_is_grey_when_it_is_off() {
    let off = |view: &mut View| view.patch.filter.on = false;
    assert_grey_when_off("filter", &views::filter(), off, &[PLOT, KNOBS]);
    let envelope = [PLOT, LOOP_LENGTH, KNOBS];
    assert_grey_when_off("its envelope", &views::filter_envelope(), off, &envelope);
    // With the pointer on the end of a source's range.
    let pointed = views::range_pointer_on_end();
    assert_grey_when_off("a range", &pointed, off, &[KNOBS]);
}

#[test]
fn the_filters_envelope_is_grey_while_it_moves_nothing() {
    let none = |view: &mut View| view.patch.filter.envelope = 0.0;
    let envelope = [PLOT, LOOP_LENGTH, UPPER_KNOBS];
    assert_grey_when_off("envelope", &views::filter_envelope(), none, &envelope);
    let mut response = views::filter();
    assert!(!is_grey(&response, UPPER_KNOBS));
    none(&mut response);
    assert!(is_grey(&response, UPPER_KNOBS));
    // The filter itself is still heard, and so is turning the amount up.
    assert!(!is_grey(&response, PLOT));
    assert!(!is_grey(&response, LOWER_KNOBS));
}

#[test]
fn the_saturation_sounds_without_the_filter() {
    assert!(!is_grey(&views::saturation(), KNOBS));
}

#[test]
fn the_pitch_envelope_is_grey_when_it_is_off() {
    let off = |view: &mut View| view.patch.pitch_envelope.on = false;
    let regions = [PLOT, LOOP_LENGTH, KNOBS];
    assert_grey_when_off("pitch", &views::pitch_small(), off, &regions);
}

#[test]
fn the_lfo_is_grey_when_it_is_off() {
    let off = |view: &mut View| view.patch.lfo.on = false;
    for view in [views::lfo(), views::lfo_steps(), views::lfo_held()] {
        assert_grey_when_off("lfo", &view, off, &[PLOT, KNOBS]);
    }
}

#[test]
fn the_lfo_is_grey_while_nothing_is_heard_of_it() {
    // The switched off filter is its only target.
    let dead = views::dead_lfo();
    assert!(is_grey(&dead, PLOT));
    assert!(is_grey(&dead, LOWER_KNOBS));
    let mut alive = dead.clone();
    alive.patch.filter.on = true;
    assert!(!is_grey(&alive, LOWER_KNOBS));
    // The first amount is 0, and the second one still counts.
    let mut second = views::lfo_held();
    second.patch.lfo.amount = 0.0;
    assert!(!is_grey(&second, LOWER_KNOBS));
    second.patch.lfo.second.amount = 0.0;
    assert!(is_grey(&second, LOWER_KNOBS));
    // Until a source moves the amounts.
    second.patch.matrix.0[MatrixSource::ModWheel as usize][0] = Route {
        target: Target::LfoAmount,
        amount: 0.5,
    };
    assert!(!is_grey(&second, LOWER_KNOBS));
}

#[test]
fn the_shaper_is_grey_when_it_is_off() {
    let off = |view: &mut View| view.patch.global.shaper.on = false;
    assert_grey_when_off("shaper", &views::global(), off, &[PLOT, SHAPER_KNOBS]);
}

#[test]
fn the_fixed_start_is_grey_without_copies() {
    let alone = |view: &mut View| view.patch.global.unison.voices = 1;
    assert_grey_when_off("fixed start", &views::fixed_start(), alone, &[FIXED_START]);
}

#[test]
fn the_summed_wave_is_grey_when_every_operator_is_off() {
    let off = |view: &mut View| view.patch.ops.iter_mut().for_each(|op| op.on = false);
    assert_grey_when_off("main", &views::main(), off, &[HIGH_PLOT]);
}
