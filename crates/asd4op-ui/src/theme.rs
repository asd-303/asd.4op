//! asd.4op's colours: the fixed greys and the accent the user picks.

use vello_cpu::color::{AlphaColor, Srgb};

pub(crate) type Colour = AlphaColor<Srgb>;

pub(crate) const BACKGROUND: Colour = Colour::from_rgb8(0x19, 0x18, 0x16);
pub(crate) const PANEL: Colour = Colour::from_rgb8(0x2C, 0x2A, 0x27);
pub(crate) const KNOB: Colour = Colour::from_rgb8(0x57, 0x53, 0x4C);
pub(crate) const LINE: Colour = Colour::from_rgb8(0x45, 0x42, 0x3D);
pub(crate) const LABEL: Colour = Colour::from_rgb8(0xA8, 0xA4, 0x9B);
pub(crate) const TEXT: Colour = Colour::from_rgb8(0xF2, 0xEF, 0xE8);

/// Text and drawings on top of the accent colour.
pub(crate) const ON_ACCENT: Colour = BACKGROUND;

/// Width of a line in the accent colour, in logical pixels. Thinner ones look like another
/// colour on some displays.
pub(crate) const ACCENT_LINE: f64 = 4.0;

/// The colours the user can choose from, in the order they are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    Acid,
    Amber,
    Coral,
    Red,
    Pink,
    Violet,
    Blue,
    Ice,
    Mint,
    Bone,
}

impl Accent {
    pub const ALL: [Accent; 10] = [
        Accent::Acid,
        Accent::Amber,
        Accent::Coral,
        Accent::Red,
        Accent::Pink,
        Accent::Violet,
        Accent::Blue,
        Accent::Ice,
        Accent::Mint,
        Accent::Bone,
    ];

    /// What the colour is called, for settings.
    pub const fn name(self) -> &'static str {
        match self {
            Accent::Acid => "acid",
            Accent::Amber => "amber",
            Accent::Coral => "coral",
            Accent::Red => "red",
            Accent::Pink => "pink",
            Accent::Violet => "violet",
            Accent::Blue => "blue",
            Accent::Ice => "ice",
            Accent::Mint => "mint",
            Accent::Bone => "bone",
        }
    }

    pub(crate) const fn colour(self) -> Colour {
        match self {
            Accent::Acid => Colour::from_rgb8(0xBF, 0xFF, 0x00),
            Accent::Amber => Colour::from_rgb8(0xFF, 0xB2, 0x1A),
            Accent::Coral => Colour::from_rgb8(0xFF, 0x81, 0x52),
            Accent::Red => Colour::from_rgb8(0xFF, 0x5C, 0x4D),
            Accent::Pink => Colour::from_rgb8(0xFF, 0x7A, 0xC8),
            Accent::Violet => Colour::from_rgb8(0xAE, 0x8B, 0xFF),
            Accent::Blue => Colour::from_rgb8(0x5C, 0xB0, 0xFF),
            Accent::Ice => Colour::from_rgb8(0x4D, 0xEE, 0xFF),
            Accent::Mint => Colour::from_rgb8(0x33, 0xFF, 0xA0),
            Accent::Bone => Colour::from_rgb8(0xE9, 0xE2, 0xD0),
        }
    }
}
