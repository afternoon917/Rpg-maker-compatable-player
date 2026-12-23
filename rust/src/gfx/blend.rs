//! Blending of single rows. A pixel is a `u32` with the bytes alpha, red, green
//! and blue from the highest to the lowest, with alpha already multiplied into
//! the colors.
//!
//! The original leaves this to pixman. The rounding here is the same: 8 bit
//! after every step.

/// Number of pixels that are handled at once: the compiler turns the loops over
/// a block into vector instructions, for SSE2 as well as for NEON.
const BLOCK: usize = 8;
const BYTES: usize = 4 * BLOCK;

pub const ALPHA: u32 = 0xff00_0000;

#[inline(always)]
fn to_bytes(pixels: &[u32; BLOCK]) -> [u8; BYTES] {
    let mut bytes = [0; BYTES];
    for (bytes, pixel) in bytes.chunks_exact_mut(4).zip(pixels) {
        bytes.copy_from_slice(&pixel.to_ne_bytes());
    }
    bytes
}

#[inline(always)]
fn from_bytes(bytes: &[u8; BYTES]) -> [u32; BLOCK] {
    let mut pixels = [0; BLOCK];
    for (pixel, bytes) in pixels.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *pixel = u32::from_ne_bytes(*bytes);
    }
    pixels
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

/// `src` over `dst`: `src + dst * (255 - alpha of src)`.
#[inline(always)]
fn over_block(dst: &[u32; BLOCK], src: &[u32; BLOCK]) -> [u32; BLOCK] {
    // Not written as `alpha * 0x01010101` or with left shifts, which become a
    // slow multiplication for SSE2
    let factors = src.map(|pixel| {
        let alpha = !pixel & ALPHA;
        let alpha = alpha | alpha >> 8;
        alpha | alpha >> 16
    });
    let src = to_bytes(src);
    let mut result = mul(&to_bytes(dst), &to_bytes(&factors));
    for i in 0..BYTES {
        result[i] = result[i].saturating_add(src[i]);
    }
    from_bytes(&result)
}

/// Runs `blend` for blocks of both rows and writes the results to `dst`.
/// Blocks for which `blend` returns `None` stay as they are.
#[inline(always)]
fn blend_blocks(
    dst: &mut [u32],
    src: &[u32],
    blend: impl Fn(&[u32; BLOCK], &[u32; BLOCK]) -> Option<[u32; BLOCK]>,
) {
    let (dst_blocks, dst_rest) = dst.as_chunks_mut();
    let (src_blocks, src_rest) = src.as_chunks();
    // The rest is filled up to a block. It takes the same loop, because the
    // compiler makes `blend` a slow function call when it is used twice
    let rest = dst_rest.len().min(src_rest.len());
    let (dst_rest, src_rest) = (&mut dst_rest[..rest], &src_rest[..rest]);
    let (mut last_dst, mut last_src) = ([[0; BLOCK]], [[0; BLOCK]]);
    let last = rest.min(1);
    if last > 0 {
        last_dst[0][..rest].copy_from_slice(dst_rest);
        last_src[0][..rest].copy_from_slice(src_rest);
    }
    for (dst, src) in [
        (dst_blocks, src_blocks),
        (&mut last_dst[..last], &last_src[..last]),
    ] {
        for (dst, src) in dst.iter_mut().zip(src) {
            if let Some(result) = blend(dst, src) {
                *dst = result;
            }
        }
    }
    if last > 0 {
        dst_rest.copy_from_slice(&last_dst[0][..rest]);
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
    blend_blocks(dst, src, |dst, src| {
        if src.iter().fold(0, |all, pixel| all | pixel) == 0 {
            None
        } else if src.iter().fold(u32::MAX, |all, pixel| all & pixel) >= ALPHA {
            Some(*src)
        } else {
            Some(over_block(dst, src))
        }
    });
}

/// Draws `src` over `dst` with an opacity. `alpha` is 0, or [`ALPHA`] when the
/// alpha channel of `src` is unused and stands for opaque.
pub fn over_with_opacity(dst: &mut [u32], src: &[u32], alpha: u32, opacity: u8) {
    // Two steps for short parts of the row: the compiler does not find the vector
    // instructions when both are in one loop
    let mut scaled = [0; 64];
    for (dst, src) in dst.chunks_mut(64).zip(src.chunks(64)) {
        let scaled = &mut scaled[..src.len()];
        blend_blocks(scaled, src, |_, src| {
            let src = src.map(|pixel| pixel | alpha);
            Some(from_bytes(&mul(&to_bytes(&src), &[opacity; BYTES])))
        });
        over(dst, scaled);
    }
}

/// Draws one color over `dst`.
pub fn over_color(dst: &mut [u32], color: u32) {
    let (blocks, rest) = dst.as_chunks_mut();
    for block in blocks {
        *block = over_block(block, &[color; BLOCK]);
    }
    for pixel in rest {
        *pixel = over_block(&[*pixel; BLOCK], &[color; BLOCK])[0];
    }
}
