//! Ways to mix the pixels of an image with those below it: `Bitmap::BlendMode` and the
//! operators of pixman behind it.
//!
//! Only pictures of the Maniac patch and saved games choose one. The rounding is that of pixman:
//! 8 bit after every step, except for the operators that divide, which count in `f32`.

use super::blend::{self, ALPHA};

/// How an image is drawn. [`BlendMode::Default`] is `Normal`, or `NormalWithoutAlpha` for an
/// opaque image that is drawn with full opacity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    #[default]
    Default,
    Normal,
    /// Replaces the old pixels.
    NormalWithoutAlpha,
    Xor,
    Additive,
    Multiply,
    Overlay,
    Saturate,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    Difference,
    Exclusion,
    SoftLight,
    HardLight,
    /// Makes everything transparent.
    Clear,
}

/// What an operator knows about both images.
#[derive(Clone, Copy)]
pub struct Channels {
    /// Whether the image below has an alpha channel
    pub has_alpha: bool,
    /// Every pixel of the image is drawn with full opacity and has no alpha channel
    pub is_opaque: bool,
    /// What an opacity of 1 is for the operators that count in `f32`. If the whole image has the
    /// same opacity it comes from a number with 16 bits of which only the upper ones are used.
    pub opacity_unit: f32,
}

impl Channels {
    pub const BYTE: f32 = 1.0 / 255.0;
    pub const UPPER_BYTE: f32 = 256.0 / 65535.0;
}

impl BlendMode {
    /// From the number in the data of a picture
    pub fn from_number(number: i32) -> Self {
        use BlendMode::*;
        const MODES: [BlendMode; 16] = [
            Default,
            Normal,
            NormalWithoutAlpha,
            Xor,
            Additive,
            Multiply,
            Overlay,
            Saturate,
            Darken,
            Lighten,
            ColorDodge,
            ColorBurn,
            Difference,
            Exclusion,
            SoftLight,
            HardLight,
        ];
        let mode = usize::try_from(number).ok().and_then(|i| MODES.get(i));
        mode.copied().unwrap_or(Clear)
    }

    /// Whether [`super::blend`] cannot do it.
    pub fn is_special(self) -> bool {
        !matches!(self, BlendMode::Default | BlendMode::Normal)
    }

    /// Draws a row of pixels with their opacities over `dst`. Not for the modes that are not
    /// special.
    pub fn draw(self, dst: &mut [u32], src: &[u32], opacities: &[u8], channels: Channels) {
        /// Alpha of an image without alpha channel counts as 255 and is 0 afterwards.
        #[inline(always)]
        fn each(
            dst: &mut [u32],
            src: impl Iterator<Item = u32>,
            has_alpha: bool,
            mix: impl Fn(u32, u32) -> u32,
        ) {
            let (set, keep) = match has_alpha {
                true => (0, u32::MAX),
                false => (ALPHA, !ALPHA),
            };
            dst.iter_mut()
                .zip(src)
                .for_each(|(dst, src)| *dst = mix(*dst | set, src) & keep);
        }
        let has_alpha = channels.has_alpha;
        let scaled = src.iter().zip(opacities);
        let scaled = scaled.map(|(src, opacity)| scale(*src, u32::from(*opacity)));
        match self {
            BlendMode::Default | BlendMode::Normal => {}
            BlendMode::Clear => dst.fill(0),
            // The unused byte takes part in both
            BlendMode::NormalWithoutAlpha => each(dst, scaled, true, |_, src| src),
            BlendMode::Additive => blend::add_with_mask(dst, src, opacities),
            BlendMode::Xor => blend::xor_with_mask(dst, src, opacities, has_alpha),
            BlendMode::Multiply => each(dst, scaled, has_alpha, |dst, src| {
                let rest = add(scale(src, !dst >> 24), scale(dst, !src >> 24));
                add(map(dst, src, |dst, src| div_255(dst * src)), rest)
            }),
            BlendMode::Overlay => each(dst, scaled, has_alpha, |dst, src| {
                separable(dst, src, |d, da, s, sa| match 2 * d < da {
                    true => 2 * s * d,
                    false => sa * da - 2 * (da - d) * (sa - s),
                })
            }),
            BlendMode::HardLight => each(dst, scaled, has_alpha, |dst, src| {
                separable(dst, src, |d, da, s, sa| match 2 * s < sa {
                    true => 2 * s * d,
                    false => sa * da - 2 * (da - d) * (sa - s),
                })
            }),
            BlendMode::Darken => each(dst, scaled, has_alpha, |dst, src| {
                separable(dst, src, |d, da, s, sa| (s * da).min(d * sa))
            }),
            BlendMode::Lighten => each(dst, scaled, has_alpha, |dst, src| {
                separable(dst, src, |d, da, s, sa| (s * da).max(d * sa))
            }),
            BlendMode::Difference => each(dst, scaled, has_alpha, |dst, src| {
                separable(dst, src, |d, da, s, sa| (d * sa - s * da).abs())
            }),
            BlendMode::Exclusion => each(dst, scaled, has_alpha, |dst, src| {
                separable(dst, src, |d, da, s, sa| s * da + d * sa - 2 * d * s)
            }),
            // Nothing can be added to an opaque image, except the color of a pixel without alpha.
            // Only drawing with a color that has more than its alpha allows makes such pixels.
            BlendMode::Saturate if !has_alpha => {
                for ((dst, src), opacity) in dst.iter_mut().zip(src).zip(opacities) {
                    if src >> 24 == 0 {
                        let opacity = f32::from(*opacity) * channels.opacity_unit;
                        *dst = with_floats(*dst, *src, opacity, |[_, d], [_, s]| (s + d).min(1.0));
                    }
                    *dst &= !ALPHA;
                }
            }
            BlendMode::Saturate if channels.is_opaque => each(dst, scaled, true, |dst, src| {
                add(dst, scale(src, !dst >> 24))
            }),
            BlendMode::Saturate => {
                for ((dst, src), opacity) in dst.iter_mut().zip(src).zip(opacities) {
                    let opacity = f32::from(*opacity) * channels.opacity_unit;
                    *dst = with_floats(*dst, *src, opacity, |[da, d], [sa, s]| {
                        let factor = match is_zero(sa) {
                            true => 1.0,
                            false => ((1.0 - da) / sa).clamp(0.0, 1.0),
                        };
                        (s * factor + d).min(1.0)
                    });
                }
            }
            BlendMode::ColorDodge => {
                draw_floats(dst, src, opacities, channels, |[da, d], [sa, s]| {
                    if is_zero(d) {
                        0.0
                    } else if d * sa >= sa * da - s * da || is_zero(sa - s) {
                        sa * da
                    } else {
                        sa * sa * d / (sa - s)
                    }
                });
            }
            BlendMode::ColorBurn => {
                draw_floats(dst, src, opacities, channels, |[da, d], [sa, s]| {
                    if d >= da {
                        sa * da
                    } else if sa * (da - d) >= s * da || is_zero(s) {
                        0.0
                    } else {
                        sa * (da - sa * (da - d) / s)
                    }
                });
            }
            BlendMode::SoftLight => {
                draw_floats(dst, src, opacities, channels, |[da, d], [sa, s]| {
                    if is_zero(da) {
                        d * sa
                    } else if 2.0 * s <= sa {
                        d * sa - d * (da - d) * (sa - 2.0 * s) / da
                    } else if 4.0 * d <= da {
                        d * sa + (2.0 * s - sa) * d * ((16.0 * d / da - 12.0) * d / da + 3.0)
                    } else {
                        d * sa + ((d * da).sqrt() - d) * (2.0 * s - sa)
                    }
                });
            }
        }
    }
}

/// `x / 255`, rounded, for products of two bytes.
#[inline(always)]
fn div_255(x: u32) -> u32 {
    let x = x + 128;
    (x + (x >> 8)) >> 8
}

/// Changes every byte of a pixel together with that of another one. The result has to be a byte.
#[inline(always)]
fn map(a: u32, b: u32, f: impl Fn(u32, u32) -> u32) -> u32 {
    let part = |shift: u32| f(a >> shift & 0xff, b >> shift & 0xff) << shift;
    part(24) | part(16) | part(8) | part(0)
}

#[inline(always)]
fn scale(pixel: u32, factor: u32) -> u32 {
    map(pixel, 0, |part, _| div_255(part * factor))
}

#[inline(always)]
fn add(a: u32, b: u32) -> u32 {
    map(a, b, |a, b| (a + b).min(255))
}

/// `PDF_SEPARABLE_BLEND_MODE`: `mix` gets a color and alpha of both pixels, first those of the
/// one below. The results have 16 bits.
#[inline(always)]
fn separable(dst: u32, src: u32, mix: impl Fn(i32, i32, i32, i32) -> i32) -> u32 {
    let part = |pixel: u32, shift: u32| (pixel >> shift & 0xff) as i32;
    let (da, sa) = (part(dst, 24), part(src, 24));
    let color = |shift| {
        let (d, s) = (part(dst, shift), part(src, shift));
        let value = (255 - sa) * d + (255 - da) * s + mix(d, da, s, sa);
        div_255(value.clamp(0, 255 * 255) as u32) << shift
    };
    let alpha = div_255((da * 255 + sa * 255 - sa * da) as u32);
    alpha << 24 | color(16) | color(8) | color(0)
}

/// `FLOAT_IS_ZERO`
fn is_zero(value: f32) -> bool {
    -f32::MIN_POSITIVE < value && value < f32::MIN_POSITIVE
}

/// One pixel in `f32`. `mix` gets alpha and a color, or alpha twice, of both pixels, first those
/// of the one below.
#[inline(always)]
fn with_floats(dst: u32, src: u32, opacity: f32, mix: impl Fn([f32; 2], [f32; 2]) -> f32) -> u32 {
    let part = |pixel: u32, shift: u32| (pixel >> shift & 0xff) as f32 * Channels::BYTE;
    let source = |shift| part(src, shift) * opacity;
    let (da, sa) = (part(dst, 24), source(24));
    let result = |shift| {
        let value = mix([da, part(dst, shift)], [sa, source(shift)]);
        let value = (value.clamp(0.0, 1.0) * 256.0) as u32;
        (value - (value >> 8)) << shift
    };
    result(24) | result(16) | result(8) | result(0)
}

/// `MAKE_SEPARABLE_PDF_COMBINERS`
fn draw_floats(
    dst: &mut [u32],
    src: &[u32],
    opacities: &[u8],
    channels: Channels,
    mix: impl Fn([f32; 2], [f32; 2]) -> f32,
) {
    let (set, keep) = match channels.has_alpha {
        true => (0, u32::MAX),
        false => (ALPHA, !ALPHA),
    };
    for ((dst, src), opacity) in dst.iter_mut().zip(src).zip(opacities) {
        let below = *dst | set;
        let opacity = f32::from(*opacity) * channels.opacity_unit;
        let colors = with_floats(below, *src, opacity, |[da, d], [sa, s]| {
            (1.0 - sa) * d + (1.0 - da) * s + mix([da, d], [sa, s])
        });
        let alpha = with_floats(below, *src, opacity, |[da, _], [sa, _]| da + sa - da * sa);
        *dst = (colors & !ALPHA | alpha & ALPHA) & keep;
    }
}

#[cfg(test)]
mod tests {
    use super::super::bitmap::Bitmap;
    use super::super::opacity::Opacity;
    use super::*;

    /// The pixel below, the one that is drawn and its opacity
    const PIXELS: [(u32, u32, i32); 3] = [
        (0x9c8f_8d65, 0xdbcd_15d8, 255),
        (0x3c05_3232, 0xa201_6617, 128),
        (0xff79_d22e, 0x0000_0000, 200),
    ];

    /// From the original. `reference/check_ops.py` compares far more.
    #[test]
    fn values_of_the_original() {
        const EXPECTED: [[u32; 3]; 17] = [
            [0xf1e1_29e6, 0x7a04_552e, 0xff79_d22e],
            [0xf1e1_29e6, 0x7a04_552e, 0xff79_d22e],
            [0xdbcd_15d8, 0x5101_330c, 0x0000_0000],
            [0x6b64_1c62, 0x6704_492b, 0xff79_d22e],
            [0xffff_a2ff, 0x8d06_653e, 0xff79_d22e],
            [0xf1d7_28b8, 0x7a04_532d, 0xff79_d22e],
            [0xf1e8_8be7, 0x7a04_5a39, 0xff79_d22e],
            [0xffec_97c7, 0x8d05_653d, 0xff79_d22e],
            [0xf1df_29b9, 0x7a04_552e, 0xff79_d22e],
            [0xf1e1_95e6, 0x7a06_593b, 0xff79_d22e],
            [0xf1ea_a2e9, 0x7a05_5c3d, 0xff79_d22e],
            [0xf1de_1cb8, 0x7a03_572b, 0xff79_d22e],
            [0xf166_8890, 0x7a06_4d38, 0xff79_d22e],
            [0xf176_8b92, 0x7a06_5139, 0xff79_d22e],
            [0xf1e4_8cce, 0x7a03_5939, 0xff79_d22e],
            [0xf1e8_33e7, 0x7a04_5a30, 0xff79_d22e],
            [0; 3],
        ];
        for (number, expected) in (0..).zip(EXPECTED) {
            for ((below, pixel, opacity), expected) in PIXELS.into_iter().zip(expected) {
                let [mut dst, src] = [below, pixel].map(|pixel| {
                    let mut bitmap = Bitmap::new(1, 1, true).unwrap();
                    bitmap.pixels_mut()[0] = pixel;
                    bitmap
                });
                let mode = BlendMode::from_number(number);
                dst.mode_blit(0, 0, &src, &src.rect(), Opacity::new(opacity), mode);
                assert_eq!(dst.pixels()[0], expected, "{mode:?} {pixel:08x}");
            }
        }
    }

    #[test]
    fn other_numbers_clear() {
        assert_eq!(BlendMode::from_number(-1), BlendMode::Clear);
        assert_eq!(BlendMode::from_number(16), BlendMode::Clear);
    }
}
