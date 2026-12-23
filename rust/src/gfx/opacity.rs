//! How transparent something is drawn: `src/opacity.h`.

/// Opacity of a drawing operation from 0 (nothing is drawn) to 255.
///
/// The lowest `split` rows of the source can have an opacity of their own,
/// for characters that stand in high grass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opacity {
    pub top: i32,
    pub bottom: i32,
    pub split: i32,
}

impl Opacity {
    pub const OPAQUE: Opacity = Opacity::new(255);

    pub const fn new(value: i32) -> Self {
        Self::split(value, value, 0)
    }

    pub const fn split(top: i32, bottom: i32, split: i32) -> Self {
        Self { top, bottom, split }
    }

    pub fn is_split(&self) -> bool {
        self.split > 0 && self.top != self.bottom
    }

    pub fn is_transparent(&self) -> bool {
        self.top <= 0 && (!self.is_split() || self.bottom <= 0)
    }

    pub fn is_opaque(&self) -> bool {
        self.top >= 255 && (!self.is_split() || self.bottom >= 255)
    }
}

/// What is known about the alpha channel of a whole image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageOpacity {
    /// Any alpha value can occur
    Alpha8Bit,
    /// Every pixel is either opaque or transparent
    Alpha1Bit,
    /// Every pixel is opaque
    Opaque,
    /// Every pixel is transparent
    Transparent,
}
