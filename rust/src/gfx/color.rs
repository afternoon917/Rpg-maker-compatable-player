//! Colors and tints: `src/color.h`, `src/tone.h`.

/// A color without premultiplied alpha.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl Color {
    pub const fn new(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// The pixel for this color. Sic: the product is divided by 256, so that
    /// opaque white becomes 254 in all colors.
    pub fn pixel(self) -> u32 {
        let multiply = |color: u8| ((color as u32 * self.alpha as u32) >> 8) as u8;
        let [red, green, blue] = [self.red, self.green, self.blue].map(multiply);
        Self::new(red, green, blue, self.alpha).to_argb()
    }

    /// `0xAARRGGBB` with the parts as they are.
    pub const fn to_argb(self) -> u32 {
        u32::from_be_bytes([self.alpha, self.red, self.green, self.blue])
    }

    pub const fn from_argb(pixel: u32) -> Self {
        let [alpha, red, green, blue] = pixel.to_be_bytes();
        Self::new(red, green, blue, alpha)
    }
}

/// A tint. All parts are from 0 to 255, 128 changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tone {
    pub red: i32,
    pub green: i32,
    pub blue: i32,
    /// 0 is without colors
    pub gray: i32,
}

impl Default for Tone {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

impl Tone {
    pub const NEUTRAL: Tone = Tone::new(128, 128, 128, 128);

    /// Cuts the parts to 0 to 255.
    pub const fn new(red: i32, green: i32, blue: i32, gray: i32) -> Self {
        const fn cut(part: i32) -> i32 {
            match part {
                ..0 => 0,
                256.. => 255,
                _ => part,
            }
        }
        Self {
            red: cut(red),
            green: cut(green),
            blue: cut(blue),
            gray: cut(gray),
        }
    }

    /// Both tints one after the other (`Blend`).
    pub const fn blend(self, other: Tone) -> Tone {
        Tone::new(
            self.red * other.red / 128,
            self.green * other.green / 128,
            self.blue * other.blue / 128,
            self.gray * other.gray / 128,
        )
    }
}
