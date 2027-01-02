//! When something happened. In a browser the standard library has no clock, so there the page says how
//! late it is.

#[cfg(not(target_family = "wasm"))]
pub use std::time::Instant;

#[cfg(target_family = "wasm")]
pub use page_clock::Instant;

#[cfg(target_family = "wasm")]
mod page_clock {
    use std::time::Duration;

    /// A time on the clock of the page.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub struct Instant(Duration);

    impl Instant {
        /// The time so many milliseconds after the page was opened, as browsers count it.
        pub fn at(ms: f64) -> Self {
            Self(Duration::try_from_secs_f64(ms / 1000.0).unwrap_or_default())
        }

        pub fn saturating_duration_since(&self, earlier: Self) -> Duration {
            self.0.saturating_sub(earlier.0)
        }
    }
}
