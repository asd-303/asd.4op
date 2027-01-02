//! What the host hears of the edits that the user makes.

use plug_core::meanings::Percent;
use plug_core::{EditEvents, Full, Param, ParamValues, Table};

const fn param(id: u32) -> Param {
    Param {
        id,
        name: "",
        group: "",
        min: 0.0,
        max: 1.0,
        steps: false,
        absent: 0.0,
        new: 0.5,
        meaning: &Percent,
    }
}

static TABLE: Table = Table::new(&[param(8), param(2)]);

/// A list of events with room for so many.
struct Host {
    heard: Vec<String>,
    room: usize,
}

impl Host {
    fn hear(&mut self, event: String) -> Result<(), Full> {
        if self.heard.len() == self.room {
            return Err(Full);
        }
        self.heard.push(event);
        Ok(())
    }
}

impl EditEvents for Host {
    fn begin(&mut self, id: u32) -> Result<(), Full> {
        self.hear(format!("begin {id}"))
    }

    fn value(&mut self, id: u32, value: f64) -> Result<(), Full> {
        self.hear(format!("{id} is {value}"))
    }

    fn end(&mut self, id: u32) -> Result<(), Full> {
        self.hear(format!("end {id}"))
    }
}

fn reported(values: &ParamValues, room: usize) -> Vec<String> {
    let mut host = Host {
        heard: Vec::new(),
        room,
    };
    values.report_edits(&mut host);
    host.heard
}

#[test]
fn a_drag_is_one_gesture_with_the_latest_value() {
    let values = ParamValues::new(TABLE, 0);
    values.begin_edit(2);
    values.edit(2, 0.25);
    values.edit(2, 7.0);
    assert_eq!(values.get(2), Some(1.0));
    assert!(values.has_unreported_edits());
    assert_eq!(reported(&values, 9), ["begin 2", "2 is 1"]);
    // The host sends an older value while the user holds the control.
    values.edit(2, 0.75);
    values.set(2, 0.0);
    values.end_edit(2);
    assert_eq!(reported(&values, 9), ["2 is 0.75", "end 2"]);
    assert!(!values.has_unreported_edits());

    for id in [0, 7, u32::MAX] {
        values.begin_edit(id);
        values.edit(id, 1.0);
        values.set(id, 1.0);
    }
    assert!(!values.has_unreported_edits());
}

#[test]
fn what_a_full_list_has_no_room_for_comes_next_time() {
    let values = ParamValues::new(TABLE, 0);
    values.edit_all(&[0.25, 0.75], 3);
    assert_eq!(values.rules(), 3);
    let heard: Vec<_> = std::iter::from_fn(|| reported(&values, 1).pop()).collect();
    let all = [
        "begin 8",
        "begin 2",
        "8 is 0.25",
        "2 is 0.75",
        "end 8",
        "end 2",
    ];
    assert_eq!(heard, all);
}

#[test]
fn a_loaded_state_replaces_edits_the_host_has_not_heard_of() {
    let values = ParamValues::new(TABLE, 0);
    values.edit_all(&[0.25, 0.75], 1);
    values.load(&[0.0, 1.0], 2);
    assert!(values.all().eq([0.0, 1.0]));
    assert!(
        reported(&values, 9)
            .iter()
            .all(|event| !event.contains("is"))
    );
}

#[test]
fn nothing_whole_is_read_while_edits_are_made_at_once() {
    let values = ParamValues::new(TABLE, 0);
    values.at_once(|| {
        values.edit(8, 0.0);
        assert_eq!(values.whole(|| values.get(8)), None);
    });
    assert_eq!(values.whole(|| values.get(8)), Some(Some(0.0)));
}
