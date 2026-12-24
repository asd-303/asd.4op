use crate::user::*;
use crate::wave::{ENVELOPE_TAB, WAVE_TAB};
use asd4op_engine::params::fixed_hz;
use asd4op_ui::{Input, Key, Knob, Vec2};

fn letter(text: &str) -> Key {
    Key::Text(text.to_string())
}

#[test]
fn a_double_click_on_a_number_types_over_it() {
    let mut user = User::new();
    user.double_click(user.number(Knob::Sustain));
    assert_eq!(user.typing().as_deref(), Some("60 %"));
    user.write("45");
    assert_eq!(user.typing().as_deref(), Some("45"));
    assert_eq!(user.edits, [], "nothing changes before Enter");
    assert!(user.key(Key::Enter).used);
    assert_eq!(user.typing(), None);
    assert_one_change(&user.edits, "A Sustain");
    assert_eq!(user.text(Knob::Sustain), "45 %");
}

#[test]
fn only_two_quick_clicks_on_the_same_number_are_a_double_click() {
    let mut user = User::new();
    let (number, dial) = (user.number(Knob::Sustain), user.dial(Knob::Sustain));
    user.click(number);
    user.click(number);
    assert_eq!(user.typing(), None, "too slow");
    user.double_click(dial);
    assert_eq!(user.typing(), None, "not on the number");
    user.click(number);
    user.press(user.number(Knob::Decay));
    user.release();
    assert_eq!(user.typing(), None, "two different numbers");
    // Two quick drags that start on the number.
    for _ in 0..2 {
        user.wait(100);
        user.press(number);
        user.move_to(number - Vec2::new(0.0, 20.0));
        user.move_to(number);
        user.release();
    }
    assert_eq!(user.typing(), None, "drags");
}

#[test]
fn typed_values_understand_units() {
    let mut user = User::new();
    user.enter(Knob::Attack, "1.2 s");
    let attack = user.value("A Attack");
    assert!((user.milliseconds("A Attack") - 1200.0).abs() < 0.01);
    user.enter(Knob::Decay, "1200 ms");
    assert_eq!(user.value("A Decay"), attack);
    user.enter(Knob::Release, "1200");
    assert_eq!(user.value("A Release"), attack);

    user.enter(Knob::Coarse, "x3");
    assert_eq!(user.value("A Coarse"), 3.0);
    user.enter(Knob::Coarse, "0.5");
    assert_eq!(user.value("A Coarse"), 0.0);
    user.enter(Knob::Fine, "250");
    assert_eq!(user.value("A Fine"), 250.0);
    user.click(WAVE_TAB);
    user.enter(Knob::Phase, "90°");
    assert_eq!(user.value("A Phase"), 90.0);
    user.click(ENVELOPE_TAB);
    user.click(FIXED);
    user.enter(Knob::Frequency, "0.44 kHz");
    assert!((fixed_hz(user.value("A Fixed Freq")) - 440.0).abs() < 0.01);
    user.enter(Knob::Multiplier, "× 100");
    assert_eq!(user.value("A Fixed Multi"), 3.0);
    user.click(MAIN);
    for text in ["−7.2 dB", "-7.2 dB", "-7.2"] {
        user.automate("Gain", 0.0);
        user.enter(Knob::VOLUME, text);
        assert_eq!(user.text(Knob::VOLUME), "−7.2 dB", "{text}");
    }
}

#[test]
fn a_level_is_shown_and_typed_in_decibels() {
    let mut user = User::new();
    assert_eq!(user.text(Knob::Level), "0.0 dB");
    for (typed, value, shown) in [
        ("-20", 0.1, "−20.0 dB"),
        ("50 %", 0.5, "−6.0 dB"),
        ("-inf", 0.0, "−∞ dB"),
        ("+6", 1.0, "0.0 dB"),
        ("−∞", 0.0, "−∞ dB"),
        // Far too loud, on an operator whose level is 0 unless changed.
        ("99999", 1.0, "0.0 dB"),
    ] {
        user.click(OPERATORS[2]);
        user.enter(Knob::Level, typed);
        assert_eq!(user.value("C Level"), f64::from(value as f32), "{typed}");
        assert_eq!(user.text(Knob::Level), shown, "{typed}");
    }
    user.edits.clear();
    user.enter(Knob::Level, "nan");
    assert_eq!(user.edits, []);
}

#[test]
fn values_out_of_range_stop_at_the_ends_and_steps_stay_whole() {
    let mut user = User::new();
    user.enter(Knob::Sustain, "500 %");
    assert_eq!(user.value("A Sustain"), 1.0);
    user.enter(Knob::Sustain, "-3");
    assert_eq!(user.value("A Sustain"), 0.0);
    user.enter(Knob::Coarse, "3.4");
    assert_eq!(user.value("A Coarse"), 3.0);
}

#[test]
fn a_text_that_is_no_value_changes_nothing() {
    let long = "1234567890".repeat(1000);
    for text in [
        "loud",
        "",
        "1.2.3",
        "nan",
        "inf",
        "- -",
        "6 bananas",
        "🎹",
        &long,
    ] {
        let mut user = User::new();
        user.enter(Knob::Attack, text);
        if text == long {
            // Cut off, it is still a number, and far too large a one.
            assert_eq!(user.value("A Attack"), 1.0);
        } else if text.is_empty() {
            assert_eq!(user.edits, []);
        } else {
            assert_eq!(user.edits, [], "{text}");
            assert_eq!(user.typing(), None);
        }
    }
    let mut user = User::new();
    user.double_click(user.number(Knob::Attack));
    user.key(Key::Backspace);
    user.key(Key::Enter);
    assert_eq!(user.edits, [], "an empty field");
}

#[test]
fn a_very_long_text_is_cut_off() {
    let mut user = User::new();
    user.double_click(user.number(Knob::Attack));
    // In one piece, as a paste may arrive.
    user.key(letter(&"9".repeat(1_000_000)));
    assert_eq!(user.typing().unwrap().chars().count(), 24);
    user.write("999");
    assert_eq!(user.typing().unwrap().chars().count(), 24);
}

#[test]
fn escape_and_losing_the_focus_leave_the_value() {
    let mut user = User::new();
    let number = user.number(Knob::Attack);
    let escape = Input::Key {
        key: Key::Escape,
        modifiers: NONE,
    };
    for cancel in [escape, Input::FocusLost] {
        user.double_click(number);
        user.write("5 s");
        user.give(cancel);
        assert_eq!(user.typing(), None);
    }
    // So does a press elsewhere, which then does what it always does.
    user.double_click(number);
    user.write("5 s");
    user.click(OPERATORS[1]);
    assert_eq!(user.typing(), None);
    assert_eq!(user.view().selected, 1);
    assert_eq!(user.edits, []);
}

#[test]
fn enter_without_typing_keeps_what_the_number_only_shows_rounded() {
    let mut user = User::new();
    user.automate("A Sustain", 0.4567);
    user.double_click(user.number(Knob::Sustain));
    user.key(Key::Enter);
    assert_eq!(user.edits, []);
}

#[test]
fn enter_without_typing_leaves_a_value_that_moves_by_itself() {
    let mut user = User::new();
    user.double_click(user.number(Knob::Sustain));
    user.automate("A Sustain", 0.3);
    user.key(Key::Enter);
    assert_eq!(user.edits, []);
}

#[test]
fn a_key_that_writes_nothing_keeps_the_selected_text() {
    let mut user = User::new();
    user.double_click(user.number(Knob::Sustain));
    user.key(letter("\u{7f}"));
    assert_eq!(user.typing().as_deref(), Some("60 %"));
    user.key(Key::Delete);
    assert_eq!(user.typing().as_deref(), Some(""));
}

#[test]
fn the_text_can_be_corrected() {
    let mut user = User::new();
    let number = user.number(Knob::Sustain);
    user.double_click(number);
    // An arrow keeps the old text to change it, as does a click into it.
    user.key(Key::Right);
    user.key(Key::Backspace);
    user.key(Key::Backspace);
    user.write("5");
    assert_eq!(user.typing().as_deref(), Some("605"));
    user.key(Key::Backspace);
    user.key(Key::Escape);

    user.double_click(number);
    user.click(number);
    user.key(Key::Backspace);
    assert_eq!(user.typing().as_deref(), Some("60 "));
    // Control turns letters into shortcuts, which are not text.
    user.key_with(letter("a"), CONTROL);
    user.key(letter("\n"));
    assert_eq!(user.typing().as_deref(), Some("60 "));
}

#[test]
fn keys_go_to_the_host_unless_the_screen_uses_them() {
    let all = || {
        [
            letter(" "),
            letter("a"),
            Key::Right,
            Key::Left,
            Key::Backspace,
            Key::Enter,
            Key::Other,
            Key::Escape,
        ]
    };
    let mut user = User::new();
    for key in all() {
        assert!(!user.key(key.clone()).used, "{key:?}");
    }
    user.double_click(user.number(Knob::Attack));
    for key in all().into_iter().filter(|key| *key != Key::Enter) {
        assert!(user.key(key.clone()).used, "{key:?} while typing");
    }
    assert!(!user.key(letter(" ")).used);
    assert!(!user.key(Key::Enter).used);
}

#[test]
fn a_knob_that_disappears_while_typing_takes_the_text_with_it() {
    let mut user = User::new();
    user.double_click(user.number(Knob::Coarse));
    user.write("7");
    user.automate("A Fixed", 1.0);
    assert_eq!(user.view().readouts.typing, None);
    assert!(!user.key(Key::Enter).used);
    assert_eq!(user.edits, []);
    user.automate("A Fixed", 0.0);
    assert_eq!(user.typing(), None);
}

#[test]
fn escape_closes_the_colours() {
    let mut user = User::new();
    user.click(LOGO);
    assert!(user.key(Key::Escape).used);
    assert!(!user.view().colours_open);
}
