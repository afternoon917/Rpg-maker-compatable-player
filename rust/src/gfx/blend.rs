//! Blending of single rows. A pixel is a `u32` with the bytes alpha, red, green
//! and blue from the highest to the lowest, with alpha already multiplied into
//! the colors.
//!
//! The original leaves this to pixman. The rounding here is the same: 8 bit
//! after every step.

/// Number of pixels that are handled at once: the compiler turns the loops over
/// a block into vector instructions, for SSE2 as well as for NEON.
pub const BLOCK: usize = 8;
pub const BYTES: usize = 4 * BLOCK;

pub const ALPHA: u32 = 0xff00_0000;

#[inline(always)]
pub fn to_bytes(pixels: &[u32; BLOCK]) -> [u8; BYTES] {
    let mut bytes = [0; BYTES];
    for (bytes, pixel) in bytes.chunks_exact_mut(4).zip(pixels) {
        bytes.copy_from_slice(&pixel.to_ne_bytes());
    }
    bytes
}

#[inline(always)]
pub fn from_bytes(bytes: &[u8; BYTES]) -> [u32; BLOCK] {
    let mut pixels = [0; BLOCK];
    for (pixel, bytes) in pixels.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *pixel = u32::from_ne_bytes(*bytes);
    }
    pixels
}

/// Whether the compiler finds better vector instructions for calculations with whole pixels
/// than for those with bytes. For SSE2 it is the other way round.
const WHOLE_PIXELS: bool = cfg!(any(target_arch = "aarch64", target_arch = "arm"));

/// `src` over `dst`: `src + dst * (255 - alpha of src)`.
#[inline(always)]
fn over_block(dst: &[u32; BLOCK], src: &[u32; BLOCK]) -> [u32; BLOCK] {
    if WHOLE_PIXELS {
        over_pixels(dst, src)
    } else {
        over_bytes(dst, src)
    }
}

/// Multiplies all parts of every pixel with its opacity.
#[inline(always)]
fn scale_block(pixels: &[u32; BLOCK], opacities: &[u8; BLOCK]) -> [u32; BLOCK] {
    if WHOLE_PIXELS {
        scale_pixels(pixels, opacities)
    } else {
        scale_bytes(pixels, opacities)
    }
}

#[inline(always)]
fn over_bytes(dst: &[u32; BLOCK], src: &[u32; BLOCK]) -> [u32; BLOCK] {
    let factors = src.map(|pixel| alpha_in_all_bytes(!pixel));
    let src = to_bytes(src);
    let mut result = mul(&to_bytes(dst), &to_bytes(&factors));
    for i in 0..BYTES {
        result[i] = result[i].saturating_add(src[i]);
    }
    from_bytes(&result)
}

#[inline(always)]
fn scale_bytes(pixels: &[u32; BLOCK], opacities: &[u8; BLOCK]) -> [u32; BLOCK] {
    let mut factors = [0; BYTES];
    for (factors, opacity) in factors.as_chunks_mut().0.iter_mut().zip(opacities) {
        *factors = [*opacity; 4];
    }
    from_bytes(&mul(&to_bytes(pixels), &factors))
}

/// `a * b / 255` for every byte, rounded.
#[inline(always)]
fn mul(a: &[u8; BYTES], b: &[u8; BYTES]) -> [u8; BYTES] {
    let mut result = [0; BYTES];
    for i in 0..BYTES {
        let product = a[i] as u16 * b[i] as u16 + 128;
        result[i] = ((product + (product >> 8)) >> 8) as u8;
    }
    result
}

/// Two of the four parts of a pixel, with 8 empty bits above each
const TWO_PARTS: u32 = 0x00ff_00ff;

#[inline(always)]
fn over_pixels<const N: usize>(dst: &[u32; N], src: &[u32; N]) -> [u32; N] {
    let mut result = [0; N];
    for i in 0..N {
        let factor = !src[i] >> 24;
        let over = |dst: u32, src: u32| {
            let sum = scale_two(dst & TWO_PARTS, factor) + (src & TWO_PARTS);
            // Everything above 255 becomes 255
            let is_above = sum >> 8 & 0x0001_0001;
            (sum | (0x0100_0100 - is_above)) & TWO_PARTS
        };
        result[i] = over(dst[i], src[i]) | over(dst[i] >> 8, src[i] >> 8) << 8;
    }
    result
}

#[inline(always)]
fn scale_pixels<const N: usize>(pixels: &[u32; N], opacities: &[u8; N]) -> [u32; N] {
    let mut result = [0; N];
    for i in 0..N {
        let scale = |parts: u32| scale_two(parts & TWO_PARTS, opacities[i] as u32);
        result[i] = scale(pixels[i]) | scale(pixels[i] >> 8) << 8;
    }
    result
}

/// `parts * factor / 255`, rounded, for two parts of a pixel.
#[inline(always)]
fn scale_two(parts: u32, factor: u32) -> u32 {
    let products = parts * factor + 0x0080_0080;
    ((products + (products >> 8 & TWO_PARTS)) >> 8) & TWO_PARTS
}

#[inline(always)]
fn is_empty(pixels: &[u32; BLOCK]) -> bool {
    pixels.iter().fold(0, |all, pixel| all | pixel) == 0
}

/// Whether all pixels are opaque.
#[inline(always)]
fn is_full(pixels: &[u32; BLOCK]) -> bool {
    pixels.iter().fold(u32::MAX, |all, pixel| all & pixel) >= ALPHA
}

/// Runs `blend` for blocks of both rows and writes the results to `dst`.
/// Blocks for which `blend` returns `None` stay as they are. The end of the row is filled up
/// to a block.
///
/// `blend` needs `#[inline(always)]`: otherwise the compiler makes slow function calls,
/// because it is used twice.
#[inline(always)]
fn blend_blocks(
    dst: &mut [u32],
    src: &[u32],
    blend: impl Fn(&[u32; BLOCK], &[u32; BLOCK]) -> Option<[u32; BLOCK]>,
) {
    let (dst_blocks, dst_rest) = dst.as_chunks_mut();
    let (src_blocks, src_rest) = src.as_chunks();
    for (dst, src) in dst_blocks.iter_mut().zip(src_blocks) {
        if let Some(result) = blend(dst, src) {
            *dst = result;
        }
    }
    if dst_rest.is_empty() || src_rest.is_empty() {
        return;
    }
    if let Some(result) = blend(&to_block(dst_rest), &to_block(src_rest)) {
        dst_rest
            .iter_mut()
            .zip(result)
            .for_each(|(to, from)| *to = from);
    }
}

/// Copies `src` and sets the bits in `set` in every pixel.
pub fn copy(dst: &mut [u32], src: &[u32], set: u32) {
    if set == 0 {
        dst.copy_from_slice(src);
    } else {
        for (dst, src) in dst.iter_mut().zip(src) {
            *dst = src | set;
        }
    }
}

/// Draws `src` over `dst`.
pub fn over(dst: &mut [u32], src: &[u32]) {
    blend_blocks(
        dst,
        src,
        #[inline(always)]
        |dst, src| {
            if is_empty(src) {
                None
            } else if is_full(src) {
                Some(*src)
            } else {
                Some(over_block(dst, src))
            }
        },
    );
}

/// Draws `src` over `dst` with an opacity. `is_opaque` says that the alpha channel of `src`
/// is unused and stands for opaque.
pub fn over_with_opacity(dst: &mut [u32], src: &[u32], is_opaque: bool, opacity: u8) {
    // Two loops, because setting alpha takes as long as a part of the blending
    if is_opaque {
        blend_blocks(
            dst,
            src,
            #[inline(always)]
            |dst, src| Some(mix_block(dst, &src.map(|pixel| pixel | ALPHA), opacity)),
        );
    } else {
        blend_blocks(
            dst,
            src,
            #[inline(always)]
            |dst, src| {
                if is_empty(src) {
                    None
                } else if is_full(src) {
                    Some(mix_block(dst, src, opacity))
                } else {
                    Some(over_block(dst, &scale_block(src, &[opacity; BLOCK])))
                }
            },
        );
    }
}

/// The same as `over_block(dst, &scale_block(src, opacity))` if all pixels of `src` are opaque.
/// Then what is left of `dst` is the same everywhere, and no part of a sum is above 255.
#[inline(always)]
fn mix_block(dst: &[u32; BLOCK], src: &[u32; BLOCK], opacity: u8) -> [u32; BLOCK] {
    let mut result = scale_block(src, &[opacity; BLOCK]);
    let rest = scale_block(dst, &[!opacity; BLOCK]);
    for i in 0..BLOCK {
        result[i] = result[i].wrapping_add(rest[i]);
    }
    result
}

/// Draws one color over `dst`.
pub fn over_color(dst: &mut [u32], color: u32) {
    change_blocks(
        dst,
        #[inline(always)]
        |dst| over_block(dst, &[color; BLOCK]),
    );
}

/// Draws `src` over `dst` with an opacity for every pixel. `is_opaque` as in
/// [`over_with_opacity`].
pub fn over_with_mask(dst: &mut [u32], src: &[u32], is_opaque: bool, mask: &[u8]) {
    let alpha = if is_opaque { ALPHA } else { 0 };
    let (dst, dst_rest) = dst.as_chunks_mut::<BLOCK>();
    let (src, src_rest) = src.as_chunks::<BLOCK>();
    let (mask, mask_rest) = mask.as_chunks::<BLOCK>();
    for ((dst, src), mask) in dst.iter_mut().zip(src).zip(mask) {
        if *mask != [0; BLOCK] {
            let src = src.map(|pixel| pixel | alpha);
            *dst = over_block(dst, &scale_block(&src, mask));
        }
    }
    // The end of the row, which is often a part of a glyph
    let (dst, dst_rest) = dst_rest.as_chunks_mut::<4>();
    let (src, src_rest) = src_rest.as_chunks::<4>();
    let (mask, mask_rest) = mask_rest.as_chunks::<4>();
    for ((dst, src), mask) in dst.iter_mut().zip(src).zip(mask) {
        if *mask != [0; 4] {
            let src = src.map(|pixel| pixel | alpha);
            *dst = over_pixels(dst, &scale_pixels(&src, mask));
        }
    }
    for ((dst, src), mask) in dst_rest.iter_mut().zip(src_rest).zip(mask_rest) {
        if *mask != 0 {
            [*dst] = over_pixels(&[*dst], &scale_pixels(&[src | alpha], &[*mask]));
        }
    }
}

/// Adds `src` with an opacity for every pixel to `dst`.
pub fn add_with_mask(dst: &mut [u32], src: &[u32], mask: &[u8]) {
    mix_blocks(dst, src, mask, add_blocks);
}

/// Draws `src` with an opacity for every pixel where `dst` is transparent, and takes away from
/// `dst` what `src` covers. `has_alpha` says whether the alpha channel of `dst` is used.
pub fn xor_with_mask(dst: &mut [u32], src: &[u32], mask: &[u8], has_alpha: bool) {
    let rest = |pixel: u32| (!pixel >> 24) as u8;
    if has_alpha {
        mix_blocks(
            dst,
            src,
            mask,
            #[inline(always)]
            |dst, src| {
                let src_part = scale_block(src, &dst.map(rest));
                add_blocks(&scale_block(dst, &src.map(rest)), &src_part)
            },
        );
    } else {
        mix_blocks(
            dst,
            src,
            mask,
            #[inline(always)]
            |dst, src| scale_block(dst, &src.map(rest)).map(|pixel| pixel & !ALPHA),
        );
    }
}

/// Runs `mix` for blocks of `dst` and `src`, which already has its opacities then.
#[inline(always)]
fn mix_blocks(
    dst: &mut [u32],
    src: &[u32],
    mask: &[u8],
    mix: impl Fn(&[u32; BLOCK], &[u32; BLOCK]) -> [u32; BLOCK],
) {
    let (dst, dst_rest) = dst.as_chunks_mut();
    let (src, src_rest) = src.as_chunks();
    let (mask, mask_rest) = mask.as_chunks();
    for ((dst, src), mask) in dst.iter_mut().zip(src).zip(mask) {
        *dst = match *mask == [255; BLOCK] {
            true => mix(dst, src),
            false => mix(dst, &scale_block(src, mask)),
        };
    }
    let src = scale_block(&to_block(src_rest), &to_block(mask_rest));
    let result = mix(&to_block(dst_rest), &src);
    dst_rest.copy_from_slice(&result[..dst_rest.len()]);
}

/// The sums of all bytes, 255 if they are above it.
#[inline(always)]
fn add_blocks(a: &[u32; BLOCK], b: &[u32; BLOCK]) -> [u32; BLOCK] {
    let mut result = to_bytes(a);
    for (result, b) in result.iter_mut().zip(to_bytes(b)) {
        *result = result.saturating_add(b);
    }
    from_bytes(&result)
}

/// Fills up the end of a row.
#[inline(always)]
fn to_block<T: Copy + Default>(row: &[T]) -> [T; BLOCK] {
    row.try_into().unwrap_or_else(|_| {
        let mut block = [T::default(); BLOCK];
        block.iter_mut().zip(row).for_each(|(to, from)| *to = *from);
        block
    })
}

/// Draws one color over `dst`, with the alpha values of `mask` as opacity.
pub fn over_color_with_alpha(dst: &mut [u32], color: u32, mask: &[u32]) {
    blend_blocks(
        dst,
        mask,
        #[inline(always)]
        |dst, mask| {
            if is_empty(mask) {
                None
            } else if is_full(mask) {
                Some(over_block(dst, &[color; BLOCK]))
            } else {
                Some(color_over_block(dst, color, mask))
            }
        },
    );
}

/// Draws one color over `dst`, with the alpha values that are there as opacity.
pub fn over_color_with_own_alpha(dst: &mut [u32], color: u32) {
    change_blocks(
        dst,
        #[inline(always)]
        |dst| color_over_block(dst, color, dst),
    );
}

#[inline(always)]
fn color_over_block(dst: &[u32; BLOCK], color: u32, mask: &[u32; BLOCK]) -> [u32; BLOCK] {
    let opacities = mask.map(|pixel| (pixel >> 24) as u8);
    over_block(dst, &scale_block(&[color; BLOCK], &opacities))
}

/// Not written as `alpha * 0x01010101` or with left shifts, which become a slow multiplication
/// for SSE2.
#[inline(always)]
fn alpha_in_all_bytes(pixel: u32) -> u32 {
    let alpha = pixel & ALPHA;
    let alpha = alpha | alpha >> 8;
    alpha | alpha >> 16
}

/// Replaces all blocks of a row. The end of the row is filled up to a block.
#[inline(always)]
pub fn change_blocks(row: &mut [u32], change: impl Fn(&[u32; BLOCK]) -> [u32; BLOCK]) {
    let (blocks, rest) = row.as_chunks_mut();
    for block in blocks {
        *block = change(block);
    }
    if !rest.is_empty() {
        let result = change(&to_block(rest));
        rest.iter_mut()
            .zip(result)
            .for_each(|(to, from)| *to = from);
    }
}

/// `product / 255`, rounded down, for products of two bytes.
#[inline(always)]
pub fn divide_by_255(product: u16) -> u8 {
    ((product + 1 + (product >> 8)) >> 8) as u8
}

/// Multiplies the colors with alpha and rounds down.
#[inline(always)]
pub fn multiply_alpha(pixels: &[u32; BLOCK]) -> [u32; BLOCK] {
    // Alpha itself is multiplied with 255
    let factors = to_bytes(&pixels.map(|pixel| alpha_in_all_bytes(pixel) | ALPHA));
    let mut bytes = to_bytes(pixels);
    for (byte, factor) in bytes.iter_mut().zip(factors) {
        *byte = divide_by_255(*byte as u16 * factor as u16);
    }
    from_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::rand::Rand;

    /// The programs that are compared with the original only have one of the two ways.
    #[test]
    fn pixels_and_bytes_are_the_same() {
        let mut rand = Rand::default();
        for _ in 0..50_000 {
            let mut block = || std::array::from_fn(|_| rand.next_u32());
            let (a, b): ([u32; BLOCK], [u32; BLOCK]) = (block(), block());
            assert_eq!(over_pixels(&a, &b), over_bytes(&a, &b));
            let opacities = b.map(|pixel| pixel as u8);
            assert_eq!(scale_pixels(&a, &opacities), scale_bytes(&a, &opacities));
        }
    }

    /// Rows of every length, with masks that are often empty or full
    #[test]
    fn rows_with_a_mask() {
        let mut rand = Rand::default();
        for turn in 0..3000 {
            let is_opaque = turn % 2 == 0;
            let mut row = || -> Vec<u32> { (0..turn % 23).map(|_| rand.next_u32()).collect() };
            let (mut dst, src, mask) = (row(), row(), row());
            let mask = mask.iter().map(|value| match value >> 30 {
                0 => 0,
                1 => 255,
                _ => *value as u8,
            });
            let mask: Vec<u8> = mask.collect();
            let expected = dst.iter().zip(&src).zip(&mask).map(|((dst, src), mask)| {
                let src = if is_opaque { src | ALPHA } else { *src };
                let src = scale_bytes(&[src; BLOCK], &[*mask; BLOCK]);
                over_bytes(&[*dst; BLOCK], &src)[0]
            });
            let expected: Vec<u32> = expected.collect();
            over_with_mask(&mut dst, &src, is_opaque, &mask);
            assert_eq!(dst, expected);
        }
    }

    /// All opacities with all values of a part of both pixels
    #[test]
    fn mixing_opaque_pixels() {
        for values in 0..=u16::MAX {
            let [src, opacity] = values.to_ne_bytes();
            let src = [ALPHA | (u32::from(src) * 0x0001_0101); BLOCK];
            for first in (0..=255_u8).step_by(BYTES) {
                let dst = from_bytes(&std::array::from_fn(|i| first + i as u8));
                let expected = over_block(&dst, &scale_block(&src, &[opacity; BLOCK]));
                assert_eq!(mix_block(&dst, &src, opacity), expected);
            }
        }
    }
}
