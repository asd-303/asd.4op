//! Two renders of the same sound compare as the same; of different sounds, as different.

mod support;

use asd4op_lab::analysis::analyse;
use asd4op_lab::compare::compare;
use support::{A1, G1, RATE, kick, track};

#[test]
fn the_same_sound_compares_as_the_same() {
    let first = analyse(&track(145.0, RATE, 12, &kick(36.0, 100.0), Some(A1)), None).unwrap();
    let second = analyse(&track(145.0, RATE, 12, &kick(36.0, 100.0), Some(A1)), None).unwrap();
    let comparison = compare(&first, &second);
    assert!(comparison.same(), "{}", comparison.text(true));
    assert_eq!(comparison.text(false).lines().last(), Some("same"));
}

#[test]
fn the_same_sound_at_another_sample_rate_compares_as_the_same() {
    let first = analyse(&track(145.0, RATE, 12, &kick(36.0, 100.0), Some(A1)), None).unwrap();
    let second = analyse(
        &track(145.0, 44_100, 12, &kick(36.0, 100.0), Some(A1)),
        None,
    )
    .unwrap();
    let comparison = compare(&first, &second);
    assert!(comparison.same(), "{}", comparison.text(true));
}

#[test]
fn different_sounds_compare_as_different() {
    let reference = analyse(&track(145.0, RATE, 12, &kick(36.0, 100.0), Some(A1)), None).unwrap();
    let others = [
        (
            "a smaller drop",
            track(145.0, RATE, 12, &kick(24.0, 100.0), Some(A1)),
        ),
        (
            "a slower drop",
            track(145.0, RATE, 12, &kick(36.0, 250.0), Some(A1)),
        ),
        (
            "another bass note",
            track(145.0, RATE, 12, &kick(36.0, 100.0), Some(G1)),
        ),
        ("no bass", track(145.0, RATE, 12, &kick(36.0, 100.0), None)),
        (
            "another tempo",
            track(138.0, RATE, 12, &kick(36.0, 100.0), Some(A1)),
        ),
    ];
    for (what, audio) in others {
        let other = analyse(&audio, None).unwrap();
        let comparison = compare(&reference, &other);
        assert!(!comparison.same(), "{what}: {}", comparison.text(true));
        let text = comparison.text(false);
        assert!(
            text.lines().last().unwrap().starts_with("different"),
            "{what}: {text}"
        );
    }
}

#[test]
fn a_level_that_one_sound_no_longer_has_counts_only_if_the_other_is_loud() {
    let analysis = analyse(&track(145.0, RATE, 12, &kick(36.0, 100.0), None), None).unwrap();
    let at_200_ms = |level: Option<f64>| {
        let mut changed = analysis.clone();
        if let Some(kick) = changed.kick.as_mut() {
            kick.levels_db[4] = level;
        }
        changed
    };
    let ended = at_200_ms(None);
    assert!(compare(&ended, &at_200_ms(Some(-45.0))).same());
    assert!(!compare(&ended, &at_200_ms(Some(-10.0))).same());
}
