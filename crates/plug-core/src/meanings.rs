//! Meanings that are ready for a parameter. All of them understand their own texts in any case, with or
//! without the unit, and with a comma or a true minus sign.
//!
//! Those with a curve keep the place of the knob as the value, 0..=1, and say what it stands for, so the
//! audio thread asks the same one that the texts come from.

use crate::param::Meaning;

/// The number in a text, with or without its unit, which is in small letters.
fn number(text: &str, unit: &str) -> Option<f64> {
    let text = text.trim().to_lowercase();
    let text = text.strip_suffix(unit).unwrap_or(&text).trim();
    // Rust also reads "nan" and "inf" as numbers, and too large ones as infinite.
    let number: f64 = text.replace('−', "-").replace(',', ".").parse().ok()?;
    number.is_finite().then_some(number)
}

/// Rounded to so many decimals. Never "-0".
fn rounded(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| matches!(c, '0' | '.')) => rest.to_string(),
        _ => text,
    }
}

/// 1 is 100 %.
pub struct Percent;

impl Meaning for Percent {
    fn text(&self, value: f64, _: u32) -> String {
        format!("{} %", rounded(value * 100.0, 0))
    }

    fn parse(&self, text: &str, _: u32) -> Option<f64> {
        number(text, "%").map(|percent| percent / 100.0)
    }
}

/// The value is in decibels.
pub struct Decibels;

impl Decibels {
    /// The linear gain.
    pub fn gain(&self, value: f64) -> f64 {
        10f64.powf(value / 20.0)
    }
}

impl Meaning for Decibels {
    fn text(&self, value: f64, _: u32) -> String {
        format!("{} dB", rounded(value, 1))
    }

    fn parse(&self, text: &str, _: u32) -> Option<f64> {
        number(text, "db")
    }
}

/// From the lowest to the highest frequency on a log curve, so every octave gets as much of the knob. Both
/// are in Hz and above 0.
pub struct Frequency {
    pub lowest: f64,
    pub highest: f64,
}

impl Frequency {
    pub fn hz(&self, value: f64) -> f64 {
        self.lowest * (self.highest / self.lowest).powf(value.clamp(0.0, 1.0))
    }

    /// The value for a frequency, the nearest one if it is out of reach.
    pub fn value(&self, hz: f64) -> f64 {
        let octaves = (self.highest / self.lowest).ln();
        ((hz / self.lowest).ln() / octaves).clamp(0.0, 1.0)
    }
}

impl Meaning for Frequency {
    fn text(&self, value: f64, _: u32) -> String {
        match self.hz(value) {
            // What rounds up to 1000 Hz is 1 kHz.
            hz if hz < 999.5 => format!("{} Hz", three_digits(hz)),
            hz => format!("{} kHz", three_digits(hz / 1000.0)),
        }
    }

    fn parse(&self, text: &str, _: u32) -> Option<f64> {
        let text = text.trim().to_lowercase();
        let hz = match text.strip_suffix("khz").or_else(|| text.strip_suffix('k')) {
            Some(khz) => number(khz, "")? * 1000.0,
            None => number(&text, "hz")?,
        };
        (hz > 0.0).then(|| self.value(hz))
    }
}

/// Three significant digits, or fewer below 0.1.
fn three_digits(value: f64) -> String {
    // Just below each decade, so that what rounds up to the next one is written as there.
    let decimals = match value {
        v if v < 0.9995 => 3,
        v if v < 9.995 => 2,
        v if v < 99.95 => 1,
        _ => 0,
    };
    format!("{value:.decimals$}")
}

/// From 0 to the longest time on a curve that gives short times most of the knob.
pub struct Time {
    pub longest_ms: f64,
}

impl Time {
    pub fn ms(&self, value: f64) -> f64 {
        self.longest_ms * value.clamp(0.0, 1.0).powi(4)
    }

    /// The value for a time, the nearest one if it is out of reach.
    pub fn value(&self, ms: f64) -> f64 {
        (ms / self.longest_ms).clamp(0.0, 1.0).powf(0.25)
    }
}

impl Meaning for Time {
    fn text(&self, value: f64, _: u32) -> String {
        match self.ms(value) {
            // What rounds up to 1000 ms is a second.
            ms if ms < 999.95 => format!("{ms:.1} ms"),
            ms => format!("{:.2} s", ms / 1000.0),
        }
    }

    /// A number alone is in milliseconds.
    fn parse(&self, text: &str, _: u32) -> Option<f64> {
        let ms = number(text, "ms").or_else(|| number(text, "s").map(|s| s * 1000.0))?;
        Some(self.value(ms))
    }
}

/// One of a list, from 0 on. The list is only added to, at the end. If the parameter's range has room for
/// more, it need not change for them: a number without a name yet is written as such.
pub struct Choice(pub &'static [&'static str]);

impl Meaning for Choice {
    fn text(&self, value: f64, _: u32) -> String {
        let value = value.round();
        let name = (value >= 0.0).then(|| self.0.get(value as usize)).flatten();
        // In brackets, as a name may be a number too.
        name.map_or_else(
            || format!("({})", rounded(value, 0)),
            |name| name.to_string(),
        )
    }

    fn parse(&self, text: &str, _: u32) -> Option<f64> {
        let text = text.trim();
        if let Some(number) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            return Whole.parse(number, 0);
        }
        let mut names = self.0.iter();
        let place = names.position(|name| name.to_lowercase() == text.to_lowercase())?;
        Some(place as f64)
    }
}

/// Off (0) or on (1).
pub struct Switch;

impl Switch {
    pub fn is_on(&self, value: f64) -> bool {
        value >= 0.5
    }
}

impl Meaning for Switch {
    fn text(&self, value: f64, _: u32) -> String {
        (if self.is_on(value) { "On" } else { "Off" }).to_string()
    }

    fn parse(&self, text: &str, _: u32) -> Option<f64> {
        match text.trim().to_lowercase().as_str() {
            "on" | "1" => Some(1.0),
            "off" | "0" => Some(0.0),
            _ => None,
        }
    }
}

/// A whole number.
pub struct Whole;

impl Meaning for Whole {
    fn text(&self, value: f64, _: u32) -> String {
        rounded(value, 0)
    }

    fn parse(&self, text: &str, _: u32) -> Option<f64> {
        number(text, "").map(f64::round)
    }
}
