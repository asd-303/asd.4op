//! Values, their texts, and the way back from these.

use plug_core::meanings::{Choice, Decibels, Frequency, Percent, Switch, Time, Whole};
use plug_core::{Meaning, Param, Table};

const CUTOFF: Frequency = Frequency {
    lowest: 20.0,
    highest: 20_000.0,
};
const ATTACK: Time = Time {
    longest_ms: 20_000.0,
};
/// The range of its parameter has room for two more.
const CURVES: Choice = Choice(&["Soft", "Hard", "2"]);

/// A meaning that a plugin brings itself: a note, and another name for the same one by newer rules.
struct Note;

impl Meaning for Note {
    fn text(&self, value: f64, rules: u32) -> String {
        let names = [["C", "D flat", "D"], ["C", "C sharp", "D"]];
        names[rules.min(1) as usize][value.round() as usize].to_string()
    }

    fn parse(&self, text: &str, rules: u32) -> Option<f64> {
        (0..3)
            .map(f64::from)
            .find(|value| self.text(*value, rules) == text)
    }
}

const fn param(
    id: u32,
    (min, max): (f64, f64),
    steps: bool,
    meaning: &'static dyn Meaning,
) -> Param {
    Param {
        id,
        name: "",
        group: "",
        min,
        max,
        steps,
        absent: min,
        new: max,
        meaning,
    }
}

static TABLE: Table = Table::new(&[
    param(0, (-1.0, 2.0), false, &Percent),
    param(1, (-48.0, 6.0), false, &Decibels),
    param(2, (0.0, 1.0), false, &CUTOFF),
    param(3, (0.0, 1.0), false, &ATTACK),
    param(4, (0.0, 4.0), true, &CURVES),
    param(5, (0.0, 1.0), true, &Switch),
    param(6, (-24.0, 24.0), true, &Whole),
    param(7, (0.0, 2.0), true, &Note),
]);

#[test]
fn every_text_leads_back_to_its_value() {
    for param in TABLE.params() {
        for rules in [0, 1] {
            let steps = if param.steps {
                param.max - param.min
            } else {
                1000.0
            };
            for step in 0..=steps as u32 {
                let value = param.min + (param.max - param.min) * f64::from(step) / steps;
                let text = param.meaning.text(value, rules);
                let back = param.meaning.parse(&text, rules);
                let back = back.unwrap_or_else(|| panic!("{} cannot read {text:?}", param.id));
                assert_eq!(param.meaning.text(back, rules), text, "{}", param.id);
                let range = param.min - 1e-9..=param.max + 1e-9;
                assert!(range.contains(&back), "{text:?} is {back}");
                if param.steps {
                    assert_eq!(back, value, "{text:?}");
                }
            }
        }
    }
}

#[test]
fn texts_are_written_as_users_know_them() {
    let texts: [(&dyn Meaning, f64, &str); 18] = [
        (&Percent, 0.5, "50 %"),
        (&Percent, -0.001, "0 %"),
        (&Decibels, -12.0, "-12.0 dB"),
        (&Decibels, -0.04, "0.0 dB"),
        (&CUTOFF, 0.0, "20.0 Hz"),
        (&CUTOFF, 1.0 / 3.0, "200 Hz"),
        (&CUTOFF, CUTOFF.value(999.6), "1.00 kHz"),
        (&CUTOFF, 1.0, "20.0 kHz"),
        (&ATTACK, 0.0, "0.0 ms"),
        (&ATTACK, 0.1, "2.0 ms"),
        (&ATTACK, ATTACK.value(999.96), "1.00 s"),
        (&ATTACK, 1.0, "20.00 s"),
        (&CURVES, 1.2, "Hard"),
        (&CURVES, 2.0, "2"),
        (&CURVES, 4.0, "(4)"),
        (&Switch, 0.5, "On"),
        (&Whole, -0.4, "0"),
        (&Whole, 7.0, "7"),
    ];
    for (meaning, value, text) in texts {
        assert_eq!(meaning.text(value, 0), text);
    }
}

#[test]
fn texts_that_users_type_are_understood() {
    let texts: [(&dyn Meaning, &str, Option<f64>); 20] = [
        (&Percent, " 50", Some(0.5)),
        (&Percent, "12,5%", Some(0.125)),
        (&Percent, "nan", None),
        (&Percent, "1e999", None),
        (&Decibels, "−6 DB", Some(-6.0)),
        (&Decibels, "6 Hz", None),
        (&CUTOFF, "20 KHZ", Some(1.0)),
        (&CUTOFF, "20k", Some(1.0)),
        (&CUTOFF, "20", Some(0.0)),
        (&CUTOFF, "-5 Hz", None),
        (&CUTOFF, "90 kHz", Some(1.0)),
        (&ATTACK, "20 s", Some(1.0)),
        (&ATTACK, "2", Some(ATTACK.value(2.0))),
        (&ATTACK, "", None),
        (&CURVES, "hard ", Some(1.0)),
        (&CURVES, "4", None),
        (&Switch, "OFF", Some(0.0)),
        (&Switch, "maybe", None),
        (&Whole, "6.6", Some(7.0)),
        (&Whole, "six", None),
    ];
    for (meaning, text, value) in texts {
        assert_eq!(meaning.parse(text, 0), value, "{text:?}");
    }
}

/// What the audio thread goes by.
#[test]
fn a_curve_gives_what_its_texts_say() {
    assert!((CUTOFF.hz(0.5) - 400_000f64.sqrt()).abs() < 1e-9);
    assert!((CUTOFF.value(CUTOFF.hz(0.3)) - 0.3).abs() < 1e-12);
    assert_eq!(ATTACK.ms(0.5), 1250.0);
    assert!((ATTACK.value(ATTACK.ms(0.3)) - 0.3).abs() < 1e-12);
    assert!((Decibels.gain(-20.0) - 0.1).abs() < 1e-12);
    // A host may send anything.
    assert_eq!((CUTOFF.hz(7.0), ATTACK.ms(-1.0)), (20_000.0, 0.0));
}
