//! Drawing the levels of a drawn wave's partials: dragging, clicking and typing, what the
//! pointer shows, and what reaches the sound.

use crate::user::*;
use crate::wave::{SHAPES, WAVE_TAB};
use asd4op_engine::wave::{DRAWN_COUNTS, MAX_PARTIALS, sine_levels};
use asd4op_engine::{Levels, Series};
use asd4op_ui::{Bars, Display, Input, Key, Part, Point, Redraw, Selection, View, bars};

/// The user on operator C's drawn wave, with the given count of partials and series.
fn drawing(partials: u16, series: Series) -> User {
    let mut user = User::new();
    user.click(OPERATORS[2]);
    user.click(WAVE_TAB);
    user.click(SHAPES[5]);
    let count = DRAWN_COUNTS.iter().position(|count| *count == partials);
    user.automate("C Partials", count.expect("a count of partials") as f64);
    user.automate("C Series", series as u8 as f64);
    user.edits.clear();
    user
}

fn bars_of(view: &View) -> Bars {
    bars(view).expect("the bars are shown")
}

/// The middle of a bar, at the height of a level.
fn at(user: &User, place: usize, level: f64) -> Point {
    let bars = bars_of(&user.view());
    let bar = bars.bar(place);
    Point::new(bar.center().x, bars.top(level))
}

fn levels(user: &User) -> Levels {
    user.view().drawn[2]
}

#[test]
fn the_bars_are_there_only_for_a_drawn_wave_on_its_page() {
    let mut user = drawing(32, Series::All);
    let shown = bars_of(&user.view());
    assert_eq!(shown.count, 32);
    // A level of 1 reaches the top, 0 the bottom.
    assert_eq!(shown.top(1.0), shown.plot.y0);
    assert_eq!(shown.top(0.0), shown.plot.y1);
    for (place, count) in DRAWN_COUNTS.into_iter().enumerate() {
        user.automate("C Partials", place as f64);
        assert_eq!(bars_of(&user.view()).count, usize::from(count));
    }
    user.click(SHAPES[1]);
    assert!(bars(&user.view()).is_none());
    user.click(SHAPES[5]);
    user.click(crate::wave::ENVELOPE_TAB);
    assert!(bars(&user.view()).is_none());
}

#[test]
fn a_click_sets_the_bar_under_the_pointer_to_its_height() {
    let mut user = drawing(64, Series::All);
    let before = levels(&user);
    let response = user.click(at(&user, 10, 0.37));
    let mut expected = before;
    expected[10] = 0.37;
    assert_eq!(levels(&user), expected);
    assert_eq!(response.drawn, Some((2, expected)));
    assert!(user.drawing_done, "one step for the host's undo");
    assert_eq!(user.edits, [], "no parameter changes");
    // Just above the top is 1, just below the bottom 0.
    user.click(at(&user, 3, 1.015));
    user.click(at(&user, 0, -0.015));
    assert_eq!(levels(&user)[3], 1.0);
    assert_eq!(levels(&user)[0], 0.0);
}

#[test]
fn levels_from_the_pointer_are_whole_tenths_of_a_percent() {
    let mut user = drawing(16, Series::All);
    let bars = bars_of(&user.view());
    let x = bars.bar(5).center().x;
    for y in [bars.plot.y0 + 0.3, 150.17, 199.99, bars.plot.y1 - 0.01] {
        user.click(Point::new(x, y));
        let level = levels(&user)[5];
        let thousandths = f64::from(level) * 1000.0;
        assert_eq!(level, (thousandths.round() / 1000.0) as f32, "{y}");
        let exact = (bars.plot.y1 - y) / bars.plot.height();
        assert!((f64::from(level) - exact).abs() <= 0.0005 + 1e-6, "{y}");
    }
}

#[test]
fn a_drag_draws_one_level_for_each_bar_it_crosses() {
    let mut user = drawing(64, Series::All);
    user.controls.show_drawn([[0.0; MAX_PARTIALS]; 4]);
    // From bar 4 low to bar 40 high in one move: the bars between follow the straight line.
    user.press(at(&user, 4, 0.1));
    let bars = bars_of(&user.view());
    let (from, to) = (at(&user, 4, 0.1), at(&user, 40, 0.9));
    let response = user.move_to(to);
    assert!(!user.drawing_done, "not before the release");
    let drawn = levels(&user);
    assert_eq!(response.drawn, Some((2, drawn)));
    for (place, level) in drawn.iter().enumerate().take(41).skip(4) {
        let x = bars.bar(place).center().x;
        let y = from.y + (to.y - from.y) * (x - from.x) / (to.x - from.x);
        assert_eq!(*level, bars.level_at(y), "bar {place}");
    }
    assert!(drawn[..4].iter().chain(&drawn[41..]).all(|l| *l == 0.0));
    // Back over them to the left, lower: from bar 39 down to bar 30 they follow the new line.
    let back = at(&user, 30, 0.2);
    user.move_to(back);
    let redrawn = levels(&user);
    for (place, level) in redrawn.iter().enumerate().take(40).skip(30) {
        let x = bars.bar(place).center().x;
        let y = to.y + (back.y - to.y) * (x - to.x) / (back.x - to.x);
        assert_eq!(*level, bars.level_at(y), "bar {place}");
    }
    assert_eq!(redrawn[30], 0.2);
    assert_eq!(redrawn[40], 0.9, "where the pointer was before");
    let response = user.release();
    assert!(user.drawing_done);
    assert_eq!(response.drawn, None, "letting go changes nothing");
}

#[test]
fn bars_outside_the_series_are_left_as_they_are() {
    for series in [Series::Odd, Series::Even] {
        let mut user = drawing(32, series);
        user.controls.show_drawn([[0.25; MAX_PARTIALS]; 4]);
        user.press(at(&user, 0, 0.5));
        user.move_to(at(&user, 20, 0.5));
        user.release();
        let drawn = levels(&user);
        for (place, level) in drawn.iter().enumerate().take(21) {
            let in_series = series.contains(place + 1);
            let expected = if in_series { 0.5 } else { 0.25 };
            assert_eq!(*level, expected, "{series:?} bar {place}");
        }
        // A click on a bar that does not play changes nothing.
        let silent = if series == Series::Odd { 1 } else { 0 };
        let response = user.click(at(&user, silent, 0.9));
        assert_eq!(response.drawn, None);
        assert!(!user.drawing_done);
    }
}

#[test]
fn the_pointer_shows_the_bar_it_is_on_and_its_exact_level() {
    let mut user = drawing(64, Series::All);
    assert_eq!(user.view().bar, None);
    user.click(at(&user, 10, 0.624));
    let response = user.move_to(at(&user, 11, 0.9));
    assert_eq!(user.view().bar.map(|bar| bar.place), Some(11));
    assert_eq!(response.redraw, Redraw::Parts(vec![Part::Display]));
    let response = user.move_to(at(&user, 10, 0.9));
    let bar = user.view().bar.expect("the bar under the pointer");
    assert_eq!(bar.place, 10);
    assert_eq!(bar.value, "62.4 %");
    assert_eq!(response.redraw, Redraw::Parts(vec![Part::Display]));
    assert_eq!(
        levels(&user)[10],
        0.624,
        "moving without a button only shows"
    );
    user.give(Input::PointerLeft);
    assert_eq!(user.view().bar, None);
    // Off the bars there is none either.
    user.move_to(EMPTY);
    assert_eq!(user.view().bar, None);
}

#[test]
fn a_bar_that_does_not_play_shows_no_level() {
    let mut user = drawing(64, Series::Odd);
    user.move_to(at(&user, 1, 0.5));
    assert_eq!(user.view().bar, None);
    user.move_to(at(&user, 2, 0.5));
    assert_eq!(user.view().bar.map(|bar| bar.place), Some(2));
}

/// Double-clicks a bar and writes a level, without pressing Enter.
fn type_into(user: &mut User, place: usize, text: &str) {
    user.double_click(at(user, place, 0.5));
    user.write(text);
}

#[test]
fn a_typed_level_sounds_as_the_same_level_drawn_or_clicked() {
    let typed = {
        let mut user = drawing(64, Series::All);
        type_into(&mut user, 7, "37");
        let response = user.key(Key::Enter);
        assert!(response.used);
        assert_eq!(response.drawn.map(|(_, levels)| levels[7]), Some(0.37));
        assert!(user.drawing_done);
        assert_eq!(user.typing_bar(), None);
        levels(&user)
    };
    let clicked = {
        let mut user = drawing(64, Series::All);
        user.click(at(&user, 7, 0.37));
        levels(&user)
    };
    let dragged = {
        let mut user = drawing(64, Series::All);
        user.press(at(&user, 7, 0.2));
        user.move_to(at(&user, 7, 0.37));
        user.release();
        levels(&user)
    };
    assert_eq!(typed[7], 0.37);
    assert_eq!(typed, clicked);
    assert_eq!(typed, dragged);
}

#[test]
fn typing_takes_a_percentage_and_tab_goes_on_to_the_next_bar_that_plays() {
    let mut user = drawing(16, Series::Odd);
    // The field starts with the level from before the double-click, all of it selected.
    let before = levels(&user);
    user.double_click(at(&user, 2, 0.8));
    assert_eq!(
        levels(&user),
        before,
        "the double-click itself sets nothing"
    );
    let bar = user.view().bar.unwrap();
    assert_eq!(bar.place, 2);
    assert_eq!(user.typing_bar(), Some(("0.0 %".to_string(), true)));

    user.write("12.5 %");
    user.key(Key::Tab);
    assert_eq!(levels(&user)[2], 0.125);
    assert_eq!(user.view().bar.unwrap().place, 4, "partial 4 does not play");
    user.write("150");
    user.key(Key::Tab);
    assert_eq!(levels(&user)[4], 1.0, "at most 100 %");
    user.write("0.04");
    user.key(Key::Enter);
    assert_eq!(levels(&user)[6], 0.0, "whole tenths of a percent");
    assert!(!user.is_typing());

    // Text that is no number changes nothing.
    type_into(&mut user, 8, "loud");
    let response = user.key(Key::Enter);
    assert_eq!(response.drawn, None);
    assert_eq!(levels(&user)[8], before[8]);
    // Tab after the last bar that plays ends typing.
    type_into(&mut user, 14, "50");
    user.key(Key::Tab);
    assert_eq!(levels(&user)[14], 0.5);
    assert_eq!(user.typing_bar(), None);
}

#[test]
fn escape_puts_back_the_level_from_before_the_double_click() {
    let mut user = drawing(64, Series::All);
    user.click(at(&user, 5, 0.3));
    user.wait(5000);
    user.double_click(at(&user, 5, 0.9));
    user.write("80");
    assert!(user.is_typing());
    let response = user.key(Key::Escape);
    assert!(response.used);
    assert_eq!(levels(&user)[5], 0.3);
    assert_eq!(user.typing_bar(), None);
}

#[test]
fn a_drawn_level_is_part_of_what_the_preset_mark_compares() {
    let mut user = drawing(64, Series::All);
    let saved = asd4op_ui::SavedSound::Values {
        values: asd4op_engine::params::PARAMS
            .iter()
            .map(|d| (d.id, user.value(d.name)))
            .collect(),
        drawn: Box::new([sine_levels(); 4]),
        phases: Box::new([[0.0; 64]; 4]),
    };
    user.controls.set_preset(Some("organ".into()), saved);
    assert!(!user.view().presets.changed);
    user.click(at(&user, 3, 0.5));
    assert!(user.view().presets.changed);
    user.controls.show_drawn([sine_levels(); 4]);
    assert!(!user.view().presets.changed);
}

#[test]
fn the_wave_tab_is_part_of_the_selection() {
    let user = drawing(64, Series::All);
    let selection = user.controls.selection();
    assert_eq!(
        selection,
        Selection {
            operator: 2,
            page: None,
            wave: true
        }
    );
    let mut other = User::new();
    other.controls.select(selection);
    assert_eq!(other.view().display, Display::Wave);
    assert_eq!(other.view().selected, 2);
}

#[test]
fn a_shape_to_start_from_is_one_change_unless_the_levels_are_its_already() {
    let mut user = drawing(64, Series::All);
    let saw = Point::new(434.0, 294.0);
    assert!(user.click(saw).drawing_done);
    let again = user.click(saw);
    assert!(!again.drawing_done, "the same levels again");
    assert_eq!(again.drawn, None);
}
