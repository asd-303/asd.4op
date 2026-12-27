//! Drawing again only what was asked for gives the same picture as drawing everything.

use crate::filter;
use crate::user::*;
use crate::wave::WAVE_TAB;
use asd4op_engine::Target;
use asd4op_ui::{Input, Key, Knob, Part, Point, Redraw, Response, Screen, Vec2};

/// Keeps a picture up to date the way a window does.
struct Window {
    user: User,
    screen: Screen,
}

impl Window {
    fn new() -> Self {
        let user = User::new();
        let mut screen = Screen::new(1.0);
        screen.draw(&user.view());
        Self { user, screen }
    }

    fn draw(&mut self, redraw: &Redraw) {
        let view = self.user.view();
        match redraw {
            Redraw::All => self.screen.draw(&view),
            Redraw::Parts(parts) => {
                for part in parts {
                    let drawn = self.screen.draw_part(&view, *part);
                    assert!(drawn.is_some(), "{part:?} is not shown");
                }
            }
        }
        let mut whole = Screen::new(1.0);
        whole.draw(&view);
        let pairs = self.screen.pixels().iter().zip(whole.pixels());
        // Rounding may differ by one step, see `drawing_parts.rs`.
        let wrong = pairs.filter(|(a, b)| a.abs_diff(**b) > 1).count();
        assert_eq!(wrong, 0, "bytes differ after {redraw:?}");
    }

    fn after(&mut self, act: impl FnOnce(&mut User) -> Response) -> Redraw {
        let redraw = act(&mut self.user).redraw;
        self.draw(&redraw);
        redraw
    }

    fn click(&mut self, at: Point) -> Redraw {
        self.user.wait(5000);
        let redraw = self.after(|user| user.press(at));
        self.after(User::release);
        redraw
    }

    fn drag(&mut self, from: Point) -> Redraw {
        self.user.wait(5000);
        self.after(|user| user.press(from));
        self.after(|user| user.move_to(from + Vec2::new(4.0, -4.0)));
        let redraw = self.after(|user| user.move_to(from + Vec2::new(40.0, -40.0)));
        self.after(User::release);
        redraw
    }
}

fn parts(parts: &[Part]) -> Redraw {
    Redraw::Parts(parts.to_vec())
}

#[test]
fn drags_redraw_only_what_they_change() {
    let mut window = Window::new();
    window.click(OPERATORS[1]);
    let level = parts(&[Part::Graph, Part::Display, Part::Knob(Knob::Level)]);
    assert_eq!(window.drag(OPERATORS[1]), level);
    assert_eq!(window.drag(window.user.dial(Knob::Level)), level);
    for (knob, expected) in [
        (Knob::Attack, vec![Part::Display, Part::Knob(Knob::Attack)]),
        (Knob::Decay, vec![Part::Display, Part::Knob(Knob::Decay)]),
        (
            Knob::Sustain,
            vec![Part::Display, Part::Knob(Knob::Sustain)],
        ),
        (
            Knob::Release,
            vec![Part::Display, Part::Knob(Knob::Release)],
        ),
        (Knob::Coarse, vec![Part::Graph, Part::Knob(Knob::Coarse)]),
        (
            Knob::Fine,
            vec![Part::Graph, Part::Knob(Knob::Fine), Part::Ratio],
        ),
        (Knob::Feedback, vec![Part::Knob(Knob::Feedback)]),
    ] {
        assert_eq!(window.drag(window.user.dial(knob)), Redraw::Parts(expected));
    }
    // The wave is drawn from its phase on.
    window.click(WAVE_TAB);
    let phase = window.drag(window.user.dial(Knob::Phase));
    assert_eq!(phase, parts(&[Part::Display, Part::Knob(Knob::Phase)]));
    window.click(MAIN);
    let volume = window.drag(window.user.dial(Knob::VOLUME));
    assert_eq!(volume, parts(&[Part::Knob(Knob::VOLUME)]));
    window.click(PITCH);
    for (knob, expected) in [
        (
            Knob::PITCH_AMOUNT,
            vec![Part::Display, Part::Knob(Knob::PITCH_AMOUNT)],
        ),
        (
            Knob::PITCH_ATTACK,
            vec![Part::Display, Part::Knob(Knob::PITCH_ATTACK)],
        ),
        (
            Knob::PITCH_DECAY,
            vec![Part::Display, Part::Knob(Knob::PITCH_DECAY)],
        ),
        (
            Knob::PITCH_SUSTAIN,
            vec![Part::Display, Part::Knob(Knob::PITCH_SUSTAIN)],
        ),
        (Knob::PITCH_BY_KEY, vec![Part::Knob(Knob::PITCH_BY_KEY)]),
        (Knob::PITCH_TARGET, vec![Part::Knob(Knob::PITCH_TARGET)]),
    ] {
        assert_eq!(window.drag(window.user.dial(knob)), Redraw::Parts(expected));
    }
    // The knobs turn grey with the envelope.
    let all = [
        Part::Display,
        Part::Knob(Knob::PITCH_ATTACK),
        Part::Knob(Knob::PITCH_DECAY),
        Part::Knob(Knob::PITCH_SUSTAIN),
        Part::Knob(Knob::PITCH_RELEASE),
        Part::Knob(Knob::PITCH_BY_VELOCITY),
        Part::Knob(Knob::PITCH_BY_KEY),
        Part::Knob(Knob::PITCH_INITIAL),
        Part::Knob(Knob::PITCH_AMOUNT),
        Part::Knob(Knob::PITCH_END),
        Part::Knob(Knob::PITCH_TARGET),
    ];
    assert_eq!(window.click(PAGE_ON), parts(&all));
    window.click(FILTER);
    for knob in [
        Knob::FILTER_FREQUENCY,
        Knob::FILTER_RESONANCE,
        Knob::FILTER_ENVELOPE,
    ] {
        let expected = parts(&[Part::Display, Part::Knob(knob)]);
        assert_eq!(window.drag(window.user.dial(knob)), expected);
    }
    for knob in [
        Knob::FILTER_DRIVE,
        Knob::FILTER_ATTACK,
        Knob::FILTER_DECAY,
        Knob::FILTER_SUSTAIN,
        Knob::FILTER_RELEASE,
    ] {
        let expected = parts(&[Part::Knob(knob)]);
        assert_eq!(window.drag(window.user.dial(knob)), expected);
    }
    // The low type last, because a new asd.4op has it already.
    let [low, high, band, notch] = filter::SWITCHES;
    for switch in [high, band, notch, low, filter::SLOPES[1], filter::LADDER] {
        assert_eq!(window.click(switch), parts(&[Part::Display]));
    }
}

#[test]
fn every_click_leaves_a_true_picture() {
    let mut window = Window::new();
    for place in [
        ON,
        RETRIGGER,
        FIXED,
        NEXT,
        PREVIOUS,
        FIXED,
        LOGO,
        Point::new(82.0, 24.0),
        ALGORITHM_NAME,
        NEXT,
        tile(8),
        PITCH,
        PAGE_ON,
        FILTER,
        MAIN,
        NEXT,
        ALGORITHM_NAME,
        tile(4),
        LFO,
        crate::lfo::SYNC,
        PAGE_ON,
        crate::lfo::TARGET,
        MAIN,
        OPERATORS[2],
        EMPTY,
    ] {
        window.click(place);
    }
    window.after(|user| user.press_with(OPERATORS[0], ALT));
}

#[test]
fn only_new_arrangements_redraw_everything() {
    let mut window = Window::new();
    for place in [
        FIXED,
        OPERATORS[1],
        LOGO,
        Point::new(82.0, 24.0),
        MAIN,
        PITCH,
        FILTER,
    ] {
        assert_eq!(window.click(place), Redraw::All, "{place:?}");
    }
    window.click(OPERATORS[0]);
    window.click(EMPTY);
    assert_eq!(window.click(EMPTY), parts(&[]));
    let on = window.click(ON);
    let Redraw::Parts(on) = on else {
        panic!("{on:?}");
    };
    // With all twelve knobs, which turn grey.
    assert_eq!(on[..2], [Part::Graph, Part::Display]);
    assert_eq!(on.len(), 14, "{on:?}");
    assert_eq!(window.click(RETRIGGER), parts(&[Part::Display]));
}

#[test]
fn typing_redraws_its_knob() {
    let mut window = Window::new();
    let number = window.user.number(Knob::Attack);
    let knob = parts(&[Part::Knob(Knob::Attack)]);
    assert_eq!(window.click(number), parts(&[]), "nothing is typed yet");
    window.user.wait(100);
    assert_eq!(window.after(|user| user.press(number)), knob);
    window.after(User::release);
    for text in ["1", " ", "2", "\u{0}", "wide text that does not fit"] {
        let key = Key::Text(text.to_string());
        window.after(|user| user.key(key));
    }
    assert_eq!(window.after(|user| user.key(Key::Backspace)), knob);
    assert_eq!(window.after(|user| user.key(Key::Escape)), knob);
    assert_eq!(window.after(|user| user.give(Input::FocusLost)), parts(&[]));
}

#[test]
fn a_change_from_elsewhere_can_be_compared_too() {
    let mut window = Window::new();
    let before = window.user.view();
    window.user.automate("B Level", 0.9);
    window.user.automate("A Feedback", 0.4);
    let redraw = Redraw::between(&before, &window.user.view());
    let expected = [Part::Graph, Part::Display, Part::Knob(Knob::Feedback)];
    assert_eq!(redraw, parts(&expected));
    window.draw(&redraw);
    let view = window.user.view();
    assert_eq!(Redraw::between(&view, &view), parts(&[]), "an idle screen");
}

/// The matrix raises the level of the only operator that is heard, whose own is 0.
#[test]
fn the_summed_wave_turns_grey_with_the_last_operator() {
    let mut window = Window::new();
    window.user.automate("A Level", 0.0);
    window.click(MAIN);
    let target = Target::LevelA.number().into();
    for (name, value) in [("Mod Wheel Target 1", target), ("Mod Wheel Amount 1", 0.5)] {
        window.user.automate(name, value);
    }
    window.screen.draw(&window.user.view());
    for (name, value) in [
        ("Mod Wheel Amount 1", 0.0),
        ("Mod Wheel Amount 1", 0.5),
        ("A On", 0.0),
    ] {
        let before = window.user.view();
        window.user.automate(name, value);
        let redraw = Redraw::between(&before, &window.user.view());
        assert_eq!(redraw, parts(&[Part::Graph, Part::Display]));
        window.draw(&redraw);
    }
}

#[test]
fn spread_turns_grey_while_notes_have_copies() {
    let mut window = Window::new();
    window.user.automate("Spread", 0.6);
    window.click(MAIN);
    for copies in [7.0, 1.0] {
        let before = window.user.view();
        window.user.automate("Unison Voices", copies);
        let redraw = Redraw::between(&before, &window.user.view());
        assert_eq!(redraw, parts(&[Part::Knob(Knob::SPREAD)]));
        window.draw(&redraw);
    }
}

#[test]
fn the_range_of_a_knob_is_drawn_again_with_it() {
    let mut window = Window::new();
    window.click(FILTER);
    for (name, value) in [
        ("Mod Wheel Target 1", Target::FilterFrequency),
        ("Bend Target 1", Target::FilterFrequency),
        ("Velocity Target 1", Target::Resonance),
    ] {
        window.user.automate(name, value.number().into());
    }
    window.draw(&parts(&[]));
    let frequency = parts(&[Part::Knob(Knob::FILTER_FREQUENCY)]);
    for name in ["Mod Wheel Amount 1", "Bend Amount 1"] {
        let before = window.user.view();
        window.user.automate(name, 0.3);
        let redraw = Redraw::between(&before, &window.user.view());
        assert_eq!(redraw, frequency);
        window.draw(&redraw);
    }
    // Over the ends, and with one of them around the dial.
    let dial = window.user.dial(Knob::FILTER_FREQUENCY);
    let around = |step: u32| dial + Vec2::from_angle(0.1 * f64::from(step)) * 29.0;
    for step in 0..63 {
        window.after(|user| user.move_to(around(step)));
    }
    let end = (0..63).map(around).find(|at| {
        window.after(|user| user.move_to(*at));
        window
            .user
            .view()
            .pointed
            .is_some_and(|p| p.mover.is_some())
    });
    window.after(|user| user.press(end.unwrap()));
    for step in 0..63 {
        let redraw = window.after(|user| user.move_to(around(step)));
        assert!(redraw == frequency || redraw == parts(&[]), "{redraw:?}");
    }
    window.after(User::release);
}

#[test]
fn the_ratio_comes_and_goes_with_fine() {
    let mut window = Window::new();
    let between = asd4op_ui::area(Part::Ratio, &window.user.view()).unwrap();
    let marks = |window: &Window| {
        let whole = window.screen.pixels();
        let width = usize::from(window.screen.width());
        let rows = between.y0 as usize..between.y1 as usize;
        let of_row = |y: usize| {
            let from = 4 * (y * width + between.x0 as usize);
            &whole[from..from + 4 * between.width() as usize]
        };
        let pixels = rows.flat_map(|y| of_row(y).as_chunks::<4>().0);
        pixels.filter(|pixel| pixel[0] > 128).count()
    };
    assert_eq!(marks(&window), 0);
    for (name, value, is_shown) in [
        ("A Fine", 498.0, true),
        ("A Coarse", 2.0, true),
        ("A Fine", 0.0, false),
    ] {
        let before = window.user.view();
        window.user.automate(name, value);
        window.draw(&Redraw::between(&before, &window.user.view()));
        assert_eq!(marks(&window) > 0, is_shown, "{name} at {value}");
    }
}
