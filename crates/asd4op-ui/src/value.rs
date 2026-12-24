//! The texts of values on the screen.

use asd4op_engine::Rules;
use asd4op_engine::params::Kind;

/// [`shown_by`] for what means the same by all rules, or in a new sound.
pub(crate) fn shown(kind: Kind, value: f64) -> String {
    shown_by(Rules::NEWEST, kind, value)
}

/// The text hosts are given for a value of a sound with these rules, as the screen writes it: whole
/// ratios without a sign in front, and true minus and multiplication signs. `Rules::parse_value`
/// understands both.
pub(crate) fn shown_by(rules: Rules, kind: Kind, value: f64) -> String {
    let text = rules.format_value(kind, value);
    match kind {
        Kind::Coarse => text.replace('x', ""),
        Kind::Fine => text.replace('+', ""),
        Kind::Multiplier => text.replace('x', "× "),
        // A volume just below 0 dB is rounded to it, but keeps its sign.
        Kind::Db if text == "-0.0 dB" => "0.0 dB".to_string(),
        _ => text.replace('-', "−"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use asd4op_engine::params::{PARAMS, parse_value};

    #[test]
    fn values_are_written_the_screens_way() {
        for (kind, value, text) in [
            (Kind::Db, -7.2, "−7.2 dB"),
            (Kind::Db, -0.04, "0.0 dB"),
            (Kind::Coarse, 2.0, "2"),
            (Kind::Coarse, 0.0, "0.5"),
            (Kind::Fine, 250.0, "250"),
            (Kind::Multiplier, 0.0, "× 0.1"),
            (Kind::Percent, 0.3, "30 %"),
            (Kind::Level, 0.5, "−6.0 dB"),
            (Kind::Level, 0.0, "−∞ dB"),
            (Kind::Degrees, 90.0, "90°"),
        ] {
            assert_eq!(shown(kind, value), text);
        }
    }

    #[test]
    fn every_text_on_the_screen_can_be_typed_back() {
        for def in PARAMS {
            for step in 0..=100 {
                let value = def.min + (def.max - def.min) * f64::from(step) / 100.0;
                let text = shown(def.shown_as, value);
                let back = parse_value(def.shown_as, &text)
                    .unwrap_or_else(|| panic!("{}: cannot read {text:?}", def.name));
                assert_eq!(shown(def.shown_as, back), text, "{} at {value}", def.name);
            }
        }
    }
}
