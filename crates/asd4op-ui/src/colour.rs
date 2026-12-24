//! Colours, as the screen mixes them.

/// Red, green, blue and how solid it is, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Colour([f32; 4]);

impl Colour {
    pub(crate) const fn from_rgb8(red: u8, green: u8, blue: u8) -> Self {
        const STEP: f32 = 1.0 / 255.0;
        Self([
            red as f32 * STEP,
            green as f32 * STEP,
            blue as f32 * STEP,
            1.0,
        ])
    }

    /// The same colour, see-through: 0 is not there at all, 1 is solid.
    pub(crate) const fn with_alpha(self, alpha: f32) -> Self {
        let [red, green, blue, _] = self.0;
        Self([red, green, blue, alpha])
    }

    /// Between two solid colours: 0 is this one, 1 the other.
    pub(crate) fn lerp(self, other: Self, share: f32) -> Self {
        let mut mixed = self.0;
        for (own, other) in mixed.iter_mut().zip(other.0) {
            *own += share * (other - *own);
        }
        Self(mixed)
    }

    /// The bytes of a pixel, with red, green and blue already as weak as the colour is
    /// see-through.
    pub(crate) fn pixel(self) -> [u8; 4] {
        let [red, green, blue, alpha] = self.0;
        [red * alpha, green * alpha, blue * alpha, alpha].map(|part| (part * 255.0 + 0.5) as u8)
    }
}
