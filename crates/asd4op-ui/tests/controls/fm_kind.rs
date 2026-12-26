//! The switch of a modulator's FM on its wave page: how it acts on the operators it modulates.

use crate::user::*;
use crate::wave::{SHAPES, WAVE_TAB};
use asd4op_engine::{ALGORITHMS, FmKind, NUM_OPS, OP_B, OP_C, OP_D};
use asd4op_ui::{Knob, Part, Point, Redraw, Selection, Vec2, area};

const NAMES: [&str; NUM_OPS] = ["A FM", "B FM", "C FM", "D FM"];

fn on_the_wave_of(operator: usize) -> User {
    let mut user = User::new();
    user.controls.select(Selection {
        operator,
        page: None,
        wave: true,
    });
    user
}

/// The names of the two kinds, on both sides of the middle.
fn switches(user: &User) -> [Point; 2] {
    let middle = user.dial(Knob::Fm);
    [middle - Vec2::new(25.0, 0.0), middle + Vec2::new(35.0, 0.0)]
}

#[test]
fn it_is_there_while_the_operator_modulates_another_one() {
    for (algorithm, routes) in (1..).zip(&ALGORITHMS) {
        for operator in 0..NUM_OPS {
            let mut user = on_the_wave_of(operator);
            user.automate("Algorithm", f64::from(algorithm));
            let modulates = routes.mods.iter().any(|mods| mods & (1 << operator) != 0);
            for shape in SHAPES {
                user.click(shape);
                let shown = area(Part::Knob(Knob::Fm), &user.view()).is_some();
                assert_eq!(shown, modulates, "algorithm {algorithm}, {operator}");
            }
            if modulates {
                let (phase, fm) = (user.dial(Knob::Phase), user.dial(Knob::Fm));
                assert!(phase.x < fm.x && phase.y == fm.y);
            }
        }
    }
}

#[test]
fn a_click_on_a_name_chooses_that_kind() {
    for (operator, name) in NAMES.into_iter().enumerate().skip(OP_B) {
        let mut user = on_the_wave_of(operator);
        for (kind, value) in [(FmKind::Up, 1.0), (FmKind::Phase, 0.0)] {
            let switch = switches(&user)[kind as usize];
            user.edits.clear();
            user.click(switch);
            assert_one_change(&user.edits, name);
            assert_eq!(changed(&user.edits), [name]);
            assert_eq!(user.value(name), value);
            assert_eq!(user.view().patch.ops[operator].fm, kind);
            assert_eq!(user.text(Knob::Fm), kind.name());
            // One of them is always on.
            user.edits.clear();
            user.double_click(switch);
            assert_eq!(user.edits, []);
            assert_eq!(user.typing(), None);
        }
    }
}

#[test]
fn a_press_beside_the_names_or_a_drag_changes_nothing() {
    let mut user = on_the_wave_of(OP_C);
    let middle = user.dial(Knob::Fm);
    for beside in [Vec2::new(0.0, -36.0), Vec2::new(0.0, 40.0)] {
        user.double_click(middle + beside);
        user.drag(middle + beside, (0.0, -90.0));
    }
    assert_eq!(user.edits, []);
    assert_eq!(user.typing(), None);
}

#[test]
fn the_wheel_goes_through_the_kinds() {
    let mut user = on_the_wave_of(OP_D);
    let dial = user.dial(Knob::Fm);
    for (steps, kind) in [(1.0, "up"), (1.0, "up"), (-1.0, "phase"), (-1.0, "phase")] {
        user.scroll(dial, steps);
        assert_eq!(user.text(Knob::Fm), kind);
    }
}

#[test]
fn it_follows_the_host_and_only_the_switch_is_drawn_again() {
    let mut user = on_the_wave_of(OP_B);
    let before = user.view();
    user.automate("B FM", 1.0);
    let after = user.view();
    assert_eq!(after.readouts[Knob::Fm].text, "up");
    let switch = Redraw::Parts(vec![Part::Knob(Knob::Fm)]);
    assert_eq!(Redraw::between(&before, &after), switch);
}

/// A sound of a newer asd.4op may have a kind that is not known here, which plays as phase.
#[test]
fn an_unknown_kind_is_shown_as_such_and_kept_until_another_is_chosen() {
    let unknown = || {
        let mut user = on_the_wave_of(OP_B);
        user.automate("B FM", 3.0);
        user
    };
    let mut user = unknown();
    assert_eq!(user.text(Knob::Fm), "phase (3)");
    user.move_to(user.dial(Knob::Fm));
    user.double_click(user.number(Knob::Fm));
    for place in [OPERATORS[2], OPERATORS[1], WAVE_TAB, SHAPES[1], GLOBAL] {
        user.click(place);
    }
    assert_eq!(user.value("B FM"), 3.0);
    for (kind, value) in [(0, 0.0), (1, 1.0)] {
        let mut user = unknown();
        user.click(switches(&user)[kind]);
        assert_one_change(&user.edits, "B FM");
        assert_eq!(user.value("B FM"), value);
    }
}

#[test]
fn a_copy_takes_the_kind_along_where_it_can_act() {
    for (from, to, kind, expected) in [(1, 2, 1.0, 1.0), (1, 0, 1.0, 0.0)] {
        let mut user = User::new();
        user.automate(NAMES[from], kind);
        user.press_with(OPERATORS[from], ALT);
        user.move_with(OPERATORS[to], ALT);
        user.release();
        assert_eq!(user.value(NAMES[to]), expected, "{from} to {to}");
        assert_eq!(user.value(NAMES[from]), kind);
    }
}
