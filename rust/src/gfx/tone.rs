//! Changing the colors of images: `ToneBlit`, `BlendBlit` and `HueChangeBlit` of
//! `src/bitmap.cpp`.

use super::area::Area;
use super::bitmap::Bitmap;
use super::blend::{self, ALPHA, BLOCK, BYTES, from_bytes, to_bytes};
use super::color::{Color, Tone};
use super::matrix::to_int;
use super::opacity::{ImageOpacity, Opacity};
use super::rect::Rect;

impl Bitmap {
    /// Draws the part `src_rect` of an image at `x`, `y` and tints what is there then, also the
    /// old pixels behind it. The opacity counts only for a neutral tint.
    ///
    /// Nothing happens when `x`, `y` is outside of this image.
    pub fn tone_blit(
        &mut self,
        x: i32,
        y: i32,
        src: &Bitmap,
        src_rect: &Rect,
        tone: Tone,
        opacity: Opacity,
    ) {
        if opacity.is_transparent() || src.image_opacity() == ImageOpacity::Transparent {
            return;
        }
        if tone == Tone::NEUTRAL {
            return self.blit(x, y, src, src_rect, opacity);
        }
        if !(0..self.width()).contains(&x) || !(0..self.height()).contains(&y) {
            return;
        }
        self.blit(x, y, src, src_rect, Opacity::OPAQUE);
        self.tone_area(x, y, src_rect, tone, src.image_opacity());
    }

    /// Tints the whole image (`ToneBlit` with itself as the source).
    pub fn tone(&mut self, tone: Tone) {
        let is_empty = self.rect().is_empty() || self.image_opacity() == ImageOpacity::Transparent;
        if tone != Tone::NEUTRAL && !is_empty {
            self.tone_area(0, 0, &self.rect(), tone, self.image_opacity());
        }
    }

    /// Tints the pixels from `x`, `y` on that have an alpha value above 0. Sic: `opacity` is
    /// that of the image which was drawn there, and what it says is not checked.
    fn tone_area(&mut self, x: i32, y: i32, size: &Rect, tone: Tone, opacity: ImageOpacity) {
        // Sic: only 16 bits of the size count
        let width = (size.width as u16).min(self.width() as u16) as usize;
        let height = (size.height as u16).min(self.height() as u16) as usize;
        let row_width = self.width() as usize;
        let start = y as usize * row_width + x as usize;
        let tinter = Tinter::new(tone, opacity);
        for row in 0..height {
            // Sic: too wide parts go on in the next row
            let start = start + row * row_width;
            let end = (start + width).min(self.pixels().len());
            let Some(pixels) = self.pixels_mut().get_mut(start..end) else {
                break;
            };
            tinter.tint(pixels);
        }
    }

    /// Draws the part `src_rect` of an image at `x`, `y` and a color over it, with the alpha
    /// channel of the image as the mask. The opacity counts only for a color with alpha 0.
    pub fn blend_blit(
        &mut self,
        x: i32,
        y: i32,
        src: &Bitmap,
        src_rect: &Rect,
        color: Color,
        opacity: Opacity,
    ) {
        if opacity.is_transparent() {
            return;
        }
        if color.alpha == 0 {
            return self.blit(x, y, src, src_rect, opacity);
        }
        self.blit(x, y, src, src_rect, Opacity::OPAQUE);

        let pos = (src_rect.x, src_rect.y);
        let Some(mut area) = Area::new(self, &Rect { x, y, ..*src_rect }) else {
            return;
        };
        if !area.fits_pixman(pos.0, pos.1) || !area.fits_pixman(0, 0) || src.is_too_large() {
            return;
        }
        area.cut(pos, (src.width(), src.height()));
        for (to, mask) in area.rows(self, src, pos) {
            if src.is_transparent() {
                blend::over_color_with_alpha(to, color.pixel(), mask);
            } else {
                blend::over_color(to, color.pixel());
            }
        }
    }

    /// Draws a color over the whole image, with its own alpha channel as the mask (`BlendBlit`
    /// with itself as the source).
    pub fn blend(&mut self, color: Color) {
        if color.alpha == 0 || self.is_too_large() {
            return;
        }
        if self.is_transparent() {
            blend::over_color_with_own_alpha(self.pixels_mut(), color.pixel());
        } else {
            blend::over_color(self.pixels_mut(), color.pixel());
        }
    }

    /// Draws the part `src_rect` of an image at `x`, `y` with other colors. `hue` is an angle
    /// from 0 to 360.
    pub fn hue_change_blit(&mut self, x: i32, y: i32, src: &Bitmap, src_rect: &Rect, hue: f64) {
        let mut src_rect = *src_rect;
        let mut dst_rect = Rect::new(x, y, 0, 0);
        if !Rect::adjust_pair(&mut src_rect, &mut dst_rect, &src.rect())
            || !Rect::adjust_pair(&mut dst_rect, &mut src_rect, &self.rect())
        {
            return;
        }
        let Some(mut changed) = Bitmap::from_part(src, &src_rect, true) else {
            return;
        };
        const CIRCLE: i32 = 0x600;
        let hue = match to_int(hue / 60.0 * 256.0) {
            hue @ ..0 => hue.rem_euclid(CIRCLE),
            hue if hue > CIRCLE => hue % CIRCLE,
            hue => hue,
        };
        for pixel in changed.pixels_mut() {
            if *pixel >> 24 != 0 {
                *pixel = change_hue(Color::from_argb(*pixel), hue).to_argb();
            }
        }
        self.blit(
            dst_rect.x,
            dst_rect.y,
            &changed,
            &changed.rect(),
            Opacity::OPAQUE,
        );
    }
}

/// `RGB_adjust_HSL` of `src/bitmap_hslrgb.h`. A sixth of the circle of colors is 256.
fn change_hue(color: Color, change: i32) -> Color {
    let [red, green, blue] = [color.red, color.green, color.blue].map(i32::from);
    let largest = red.max(green).max(blue);
    let smallest = red.min(green).min(blue);
    let difference = largest - smallest;
    let sum = largest + smallest;
    let part = |parts: i32, start: i32| match difference {
        0 => 0,
        _ => 0x100 * parts / difference + start,
    };
    let hue = if red > green && red > blue {
        part(green - blue, if green < blue { 0x600 } else { 0 })
    } else if red > green || (red < blue && green <= blue) {
        part(red - green, 0x400)
    } else {
        part(blue - red, 0x200)
    };
    // Largest difference for a lightness
    let limit = |sum: i32| if sum > 0xff { 0x1ff - sum } else { sum };
    let saturation = match sum {
        0 => 0,
        _ => (0x100 * difference / limit(sum)).min(0xff),
    };

    let hue = (hue + change) % 0x600;
    let sum = sum / 2 * 2;
    let difference = saturation * limit(sum) / 0x100;
    let smallest = (sum - difference) / 2;
    let largest = smallest + difference;
    let rising = smallest + (hue & 0xff) * difference / 0x100;
    let falling = smallest + (0xff - (hue & 0xff)) * difference / 0x100;
    let [red, green, blue] = match hue >> 8 {
        0 => [largest, rising, smallest],
        1 => [falling, largest, smallest],
        2 => [smallest, largest, rising],
        3 => [smallest, falling, largest],
        4 => [rising, smallest, largest],
        _ => [largest, smallest, falling],
    }
    .map(|part| part as u8);
    Color::new(red, green, blue, color.alpha)
}

/// Tints a row of pixels.
struct Tinter {
    /// See [`Tinter::color`], for the bytes of a pixel
    factors: [u8; BYTES],
    inverted: [u8; BYTES],
    /// 1024 leaves the colors as they are
    saturation: Option<i16>,
    has_color: bool,
    /// How the image was that is tinted
    opacity: ImageOpacity,
}

impl Tinter {
    fn new(tone: Tone, opacity: ImageOpacity) -> Self {
        let tone = Tone::new(tone.red, tone.green, tone.blue, tone.gray);
        // Below 128 the color is `color * part / 128`, above the same with the distances to 255.
        // It is counted in 255ths with the double part, so 128 would give 256
        let factor = |part: i32| match part {
            128 => (255, 0),
            ..128 => (2 * part as u8, 0),
            _ => (2 * (255 - part) as u8, 255),
        };
        let parts = [128, tone.red, tone.green, tone.blue].map(factor);
        let bytes = |parts: [u8; 4]| to_bytes(&[u32::from_be_bytes(parts); BLOCK]);
        let saturation = match tone.gray {
            128 => None,
            ..128 => Some(tone.gray * 8),
            _ => Some(1024 + (tone.gray - 128) * 16),
        };
        Self {
            factors: bytes(parts.map(|(factor, _)| factor)),
            inverted: bytes(parts.map(|(_, inverted)| inverted)),
            saturation: saturation.map(|saturation| saturation as i16),
            has_color: (tone.red, tone.green, tone.blue) != (128, 128, 128),
            opacity,
        }
    }

    fn tint(&self, row: &mut [u32]) {
        let with_alpha = self.has_color && self.opacity == ImageOpacity::Alpha8Bit;
        let keep_empty = self.opacity != ImageOpacity::Opaque;
        blend::change_blocks(
            row,
            #[inline(always)]
            |old| {
                if keep_empty && old.iter().fold(0, |all, pixel| all | pixel) & ALPHA == 0 {
                    return *old;
                }
                let mut new = *old;
                if let Some(saturation) = self.saturation {
                    new = saturate(&new, saturation);
                }
                if self.has_color {
                    new = self.color(&new);
                }
                if with_alpha {
                    new = blend::multiply_alpha(&new);
                }
                if keep_empty {
                    for (new, old) in new.iter_mut().zip(old) {
                        *new = if old & ALPHA == 0 { *old } else { *new };
                    }
                }
                new
            },
        );
    }

    /// The color as the lower and the tone as the upper picture of "hard light".
    #[inline(always)]
    fn color(&self, pixels: &[u32; BLOCK]) -> [u32; BLOCK] {
        let mut bytes = to_bytes(pixels);
        for (i, byte) in bytes.iter_mut().enumerate() {
            let inverted = self.inverted[i];
            *byte =
                blend::divide_by_255((*byte ^ inverted) as u16 * self.factors[i] as u16) ^ inverted;
        }
        from_bytes(&bytes)
    }
}

/// Moves the colors away from or towards the gray with the same brightness.
#[inline(always)]
fn saturate(pixels: &[u32; BLOCK], saturation: i16) -> [u32; BLOCK] {
    let part = |shift: u32| pixels.map(|pixel| (pixel >> shift & 0xff) as i16);
    let parts = [part(16), part(8), part(0)];
    let mut brightness = [0; BLOCK];
    for (i, to) in brightness.iter_mut().enumerate() {
        let [red, green, blue] = [parts[0][i], parts[1][i], parts[2][i]].map(i32::from);
        *to = ((19595 * red + 38470 * green + 7471 * blue) >> 16) as i16;
    }
    let mut result = pixels.map(|pixel| pixel & ALPHA);
    for (part, shift) in parts.iter().zip([16, 8, 0]) {
        for i in 0..BLOCK {
            // The product of two numbers of 16 bits without its lower half is one instruction
            let distance = (part[i] - brightness[i]) << 3;
            let moved = ((distance as i32 * (saturation << 3) as i32) >> 16) as i16;
            let color = (brightness[i] + moved).clamp(0, 255);
            result[i] |= (color as u32) << shift;
        }
    }
    result
}
