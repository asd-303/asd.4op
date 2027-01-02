//! What a plugin tells its host besides the edits.

use plug_core::Changes;

#[test]
fn each_change_is_taken_once_and_apart_from_the_other() {
    let changes = Changes::default();
    assert!(!changes.are_waiting());
    assert!(!changes.take_data() && !changes.take_texts());

    changes.data_changed();
    changes.data_changed();
    assert!(changes.are_waiting());
    assert!(!changes.take_texts());
    assert!(changes.take_data());
    assert!(!changes.take_data() && !changes.are_waiting());

    changes.texts_changed();
    assert!(changes.are_waiting());
    assert!(!changes.take_data());
    assert!(changes.take_texts());
    assert!(!changes.take_texts() && !changes.are_waiting());
}
