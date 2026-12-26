//! Every parameter of the plugin can be changed from the screen.

use crate::envelope::{FILTER_ENVELOPE, LOOPS};
use crate::lfo::{STEPS, SYNC, TARGET, TARGET_2};
use crate::matrix::target_name;
use crate::user::{FILTER, FIXED, GLOBAL, LFO, MAIN, MATRIX, OPERATORS, PITCH, User, changed, id};
use crate::wave::{SHAPES, WAVE_TAB};
use asd4op_engine::params::{OP_FM, PARAMS, SOFT_TOP, choices, param};
use asd4op_ui::{Edit, HEIGHT, Point, Vec2, WIDTH};
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Those whose control is still to come. Until then only hosts can change them.
const WITHOUT_A_CONTROL: [usize; 1] = [SOFT_TOP];

/// Clicks that lead a new asd.4op to one arrangement of the screen.
type Clicks = Vec<Point>;

/// A new asd.4op in one arrangement of the screen.
fn arranged(clicks: &Clicks) -> User {
    let mut user = User::new();
    // Without an attack the first points of the pitch envelope lie on each other.
    user.automate("Pitch Attack", 0.15);
    for place in clicks {
        user.click(*place);
    }
    user.edits.clear();
    user
}

/// Which parameters a drag from a point changes, right after some clicks.
fn changed_at(clicks: &Clicks, at: Point) -> BTreeSet<usize> {
    let mut user = arranged(clicks);
    user.press(at);
    for by in [(6.0, -6.0), (60.0, -60.0), (-60.0, 60.0)] {
        user.move_to(Point::new(at.x + by.0, at.y + by.1));
    }
    user.release();
    assert!(user.all_ended(), "{at:?}");
    let begun = user.edits.iter().filter_map(|edit| match edit {
        Edit::Begin(id) => Some(*id),
        _ => None,
    });
    begun.collect()
}

/// The arrangements that a user can get to with a few clicks, each with the distance between the
/// places to try there.
fn arrangements() -> Vec<(Clicks, usize)> {
    let mut arrangements = vec![
        (vec![FILTER], 12),
        (vec![FILTER, FILTER_ENVELOPE], 12),
        (vec![FILTER, FILTER_ENVELOPE, LOOPS[2]], 12),
        (vec![FILTER, FILTER_ENVELOPE, LOOPS[3]], 12),
        (vec![LFO], 12),
        (vec![LFO, SYNC], 12),
        (vec![LFO, STEPS], 12),
        (vec![LFO, TARGET], 60),
        (vec![LFO, TARGET_2], 60),
        (vec![PITCH], 12),
        (vec![PITCH, LOOPS[2]], 12),
        (vec![PITCH, LOOPS[3]], 12),
        (vec![MATRIX], 12),
        (vec![MAIN], 12),
        (vec![GLOBAL], 12),
    ];
    for operator in OPERATORS {
        arrangements.push((vec![operator], 12));
        arrangements.push((vec![operator, FIXED], 12));
        // The lengths of loops that follow the song.
        arrangements.push((vec![operator, LOOPS[2]], 12));
        arrangements.push((vec![operator, LOOPS[3]], 12));
        // The wave, with the settings of a saw and of a drawn wave.
        arrangements.push((vec![operator, WAVE_TAB], 12));
        arrangements.push((vec![operator, WAVE_TAB, SHAPES[1]], 12));
        arrangements.push((vec![operator, WAVE_TAB, SHAPES[5]], 12));
    }
    // The sheets of targets, whose tiles are large.
    for slot in 0..10 {
        arrangements.push((vec![MATRIX, target_name(slot / 2, slot % 2)], 60));
    }
    arrangements
}

/// Places all over the screen, `step` apart.
fn places(step: usize) -> impl Iterator<Item = Point> {
    (0..HEIGHT as usize).step_by(step).flat_map(move |y| {
        let row = (0..WIDTH as usize).step_by(step);
        row.map(move |x| Point::new(x as f64, y as f64))
    })
}

fn names(ids: impl Iterator<Item = usize>) -> Vec<&'static str> {
    ids.map(|id| param(id).name).collect()
}

/// A place where a drag changes something.
struct Control {
    clicks: Clicks,
    at: Point,
    changes: BTreeSet<usize>,
}

/// Every place of the screen in every arrangement, tried without knowing where the controls are.
static CONTROLS: LazyLock<Vec<Control>> = LazyLock::new(|| {
    let mut controls = Vec::new();
    for (clicks, step) in arrangements() {
        controls.extend(places(step).filter_map(|at| {
            let (clicks, changes) = (clicks.clone(), changed_at(&clicks, at));
            (!changes.is_empty()).then_some(Control {
                clicks,
                at,
                changes,
            })
        }));
    }
    controls
});

#[test]
fn every_parameter_in_the_table_can_be_changed() {
    let reached: BTreeSet<usize> = CONTROLS.iter().flat_map(|c| c.changes.clone()).collect();
    // No operator comes after D that could restart it, so there is nothing to set.
    let ids = PARAMS.iter().map(|def| def.id);
    let ids = ids.filter(|id| choices(*id).is_none_or(|choices| choices.len() > 1));
    // Until the screen has them, hosts can set the kinds of FM.
    let ids = ids.filter(|id| !OP_FM.contains(id));
    let missing = names(ids.filter(|id| !reached.contains(id)));
    assert_eq!(missing, names(WITHOUT_A_CONTROL.into_iter()));
}

/// Turns whatever can be turned, on every page, and double-clicks it: where it was grabbed, as for
/// a knob, and where it was let go, as for a point of an envelope. Some points follow the pointer
/// only sideways or only up and down, and the one that bends a short attack moves twice as far.
#[test]
fn a_double_click_puts_all_that_can_be_turned_back_to_its_default() {
    let is_default = |user: &User, id: usize| {
        let def = param(id);
        user.value(def.name) == f64::from(def.in_new_sound() as f32)
    };
    let (mut turned, mut back) = (BTreeSet::new(), BTreeSet::new());
    for Control { clicks, at, .. } in CONTROLS.iter() {
        for way in [Vec2::new(24.0, -24.0), Vec2::new(-24.0, 24.0)] {
            let mut user = arranged(clicks);
            user.press(*at);
            if !user.edits.is_empty() {
                // A switch, which a click changes already.
                break;
            }
            user.move_to(*at + way);
            user.release();
            let mut moved: Vec<usize> = changed(&user.edits).into_iter().map(id).collect();
            moved.retain(|id| !is_default(&user, *id));
            for from_there in [
                Vec2::ZERO,
                way,
                Vec2::new(way.x, 0.0),
                Vec2::new(0.0, way.y),
                Vec2::new(0.0, 2.0 * way.y),
            ] {
                if moved.iter().all(|id| is_default(&user, *id)) {
                    break;
                }
                user.double_click(*at + from_there);
            }
            back.extend(moved.iter().filter(|id| is_default(&user, **id)));
            turned.extend(moved);
        }
    }
    assert!(turned.len() > 100, "only {}", turned.len());
    let missing = names(turned.difference(&back).copied());
    assert!(missing.is_empty(), "{missing:?} stay where they are");
}
