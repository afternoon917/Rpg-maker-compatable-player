//! Image files: `src/image_bmp.cpp` and `src/image_xyz.cpp`, and what is common to all kinds.

use flate2::{Decompress, FlushDecompress, Status};

use super::png;

/// A decoded image file.
pub struct Image {
    pub width: i32,
    pub height: i32,
    /// 4 or 8 for images with a palette or in gray, else 24 or 32
    pub bits_per_pixel: i32,
    /// 0xAARRGGBB
    pub pixels: Vec<u32>,
}

impl Image {
    /// With `transparent` the first color of a palette is transparent. The error is the
    /// warning of the original, which uses `name` in it.
    pub fn read(bytes: &[u8], name: &str, transparent: bool) -> Result<Self, String> {
        match bytes {
            [b'X', b'Y', b'Z', b'1', ..] => read_xyz(bytes, transparent),
            [b'B', b'M', _, ..] => read_bmp(bytes, transparent),
            [_, b'P', b'N', b'G', ..] => {
                png::read(bytes, transparent).map_err(|error| format!("libpng: {error}"))
            }
            _ => {
                let magic = [0, 1, 2, 3].map(|i| bytes.get(i).copied().unwrap_or(0));
                let magic = u32::from_le_bytes(magic);
                Err(format!(
                    "Unsupported image file {name} (Magic: {magic:02X})"
                ))
            }
        }
    }
}

/// The limit for the memory of one image, 256 MiB. The original has none.
pub const MAX_PIXELS: u64 = 1 << 26;

/// `None` if a size is negative or there are too many pixels.
pub fn pixel_count(width: i32, height: i32) -> Option<usize> {
    let count = u64::try_from(width).ok()? * u64::try_from(height).ok()?;
    (count <= MAX_PIXELS).then_some(count as usize)
}

/// Makes the pixel for an index of a palette.
fn palette_pixel(index: u8, [red, green, blue]: [u8; 3], transparent: bool) -> u32 {
    let alpha = if transparent && index == 0 { 0 } else { 255 };
    u32::from_be_bytes([alpha, red, green, blue])
}

fn read_xyz(bytes: &[u8], transparent: bool) -> Result<Image, String> {
    const PALETTE: usize = 3 * 256;
    let size = |at| array(bytes, at).map(u16::from_le_bytes);
    let (Some(width), Some(height)) = (size(4), size(6)) else {
        return Err("Not a valid XYZ file.".to_owned());
    };
    let count = pixel_count(width.into(), height.into());
    let count = count.ok_or("Error allocating XYZ pixel buffer.")?;
    // It may be shorter than the palette and the pixels, but not longer
    let data = inflate_all(&bytes[8..], PALETTE + count);
    let mut data = data.ok_or("Error decompressing XYZ file.")?;
    data.resize(PALETTE + count, 0);

    let (palette, indices) = data.split_at(PALETTE);
    let mut colors = [0; 256];
    let palette = (0..=255).zip(palette.as_chunks().0);
    for (to, (index, color)) in colors.iter_mut().zip(palette) {
        *to = palette_pixel(index, *color, transparent);
    }
    Ok(Image {
        width: width.into(),
        height: height.into(),
        bits_per_pixel: 8,
        pixels: indices
            .iter()
            .map(|index| colors[*index as usize])
            .collect(),
    })
}

/// What is missing in the file is 0. The original reads what comes behind it in the memory.
fn read_bmp(bytes: &[u8], transparent: bool) -> Result<Image, String> {
    const HEADER: usize = 14;
    if bytes.len() < 64 {
        return Err("Not a valid BMP file.".to_owned());
    }
    let short = |at| u16::from_le_bytes(array(bytes, at).unwrap_or_default());
    let long = |at| u32::from_le_bytes(array(bytes, at).unwrap_or_default());
    let header_size = long(HEADER);
    let is_old = header_size == 12;
    let (width, height, planes, depth, compression) = if is_old {
        (short(18).into(), short(20).into(), short(22), short(24), 0)
    } else {
        let (width, height) = (long(18) as i32, long(22) as i32);
        (width, height, short(26), short(28), long(30))
    };
    if planes != 1 {
        return Err("BMP planes is not 1.".to_owned());
    }
    if !matches!(depth, 4 | 8) {
        return Err(format!("BMP image depth unsupported: {depth} bit."));
    }
    if compression != 0 {
        return Err("BMP image is compressed.".to_owned());
    }
    let (is_upwards, height) = (height > 0, height.wrapping_abs());
    let Some(count) = pixel_count(width, height) else {
        return Err("Error allocating BMP pixel buffer.".to_owned());
    };

    let palette = HEADER.saturating_add(header_size as usize);
    let (color_size, color_count) = match (is_old, long(46)) {
        (true, _) => (3, 1 << depth),
        (false, 0) => (4, 1 << depth),
        (false, count) => (4, count.min(256) as usize),
    };
    let color_at = |bytes: &[u8], index: usize| {
        array::<3>(bytes, palette.saturating_add(index * color_size)).unwrap_or_default()
    };
    // Other colors must not look like the transparent one. Sic: this changes the file, so
    // also the pixels when the palette is not where it should be.
    let mut bytes = bytes.to_vec();
    for index in 1..color_count {
        if color_at(&bytes, index) == color_at(&bytes, 0)
            && let Some(blue) = bytes.get_mut(palette.saturating_add(index * color_size))
        {
            *blue ^= 1;
        }
    }
    let colors: Vec<u32> = (0..=255)
        .map(|index| {
            let [blue, green, red] = color_at(&bytes, index as usize);
            palette_pixel(index, [red, green, blue], transparent)
        })
        .collect();

    let (width, height) = (width as usize, height as usize);
    let line_length = (width * depth as usize).div_ceil(8).next_multiple_of(4);
    let start = long(10) as usize;
    let mut pixels = Vec::with_capacity(count);
    for y in 0..height {
        let line = if is_upwards { height - 1 - y } else { y };
        let line = start.saturating_add(line * line_length);
        let line = bytes.get(line..).unwrap_or_default();
        let indices = line.iter().copied().chain(std::iter::repeat(0));
        let end = pixels.len() + width;
        if depth == 8 {
            pixels.extend(indices.take(width).map(|index| colors[index as usize]));
        } else {
            let pairs = indices.take(width.div_ceil(2));
            pixels
                .extend(pairs.flat_map(|pair| [pair >> 4, pair & 15].map(|i| colors[i as usize])));
        }
        pixels.truncate(end);
    }
    Ok(Image {
        width: width as i32,
        height: height as i32,
        bits_per_pixel: depth.into(),
        pixels,
    })
}

/// Decompresses data of zlib and ignores what comes behind it. `None` if it is damaged or longer
/// than `max_size`.
pub fn inflate_all(bytes: &[u8], max_size: usize) -> Option<Vec<u8>> {
    // One more, because it needs space to find the end
    let mut output = vec![0; max_size + 1];
    let mut data = Decompress::new(true);
    let status = data.decompress(bytes, &mut output, FlushDecompress::Finish);
    let size = data.total_out() as usize;
    if !matches!(status, Ok(Status::StreamEnd)) || size > max_size {
        return None;
    }
    output.truncate(size);
    Some(output)
}

/// `N` bytes at a position, `None` if there are less.
pub fn array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..)?.first_chunk().copied()
}

/// Makes image files for tests.
#[cfg(test)]
pub(crate) mod files {
    use std::io::Write;

    use flate2::{Compression, Crc, write::ZlibEncoder};

    pub fn deflate(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    pub fn chunk(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let checked = [&name[..], content].concat();
        let mut crc = Crc::new();
        crc.update(&checked);
        let length = content.len() as u32;
        [
            &length.to_be_bytes()[..],
            &checked,
            &crc.sum().to_be_bytes(),
        ]
        .concat()
    }

    pub fn png_header(width: u32, height: u32, bit_depth: u8, color_type: u8) -> Vec<u8> {
        let sizes = [width.to_be_bytes(), height.to_be_bytes()].concat();
        [&sizes[..], &[bit_depth, color_type, 0, 0, 0]].concat()
    }

    pub fn png_of(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        for (name, content) in chunks {
            file.extend(chunk(name, content));
        }
        file
    }

    /// The lines of an empty image without interlacing
    pub fn png_lines(width: u32, height: u32, bits_per_pixel: u32) -> Vec<u8> {
        vec![0; (1 + (width * bits_per_pixel).div_ceil(8)) as usize * height as usize]
    }

    /// With a palette of four colors
    pub fn png(width: u32, height: u32) -> Vec<u8> {
        png_of(&[
            (b"IHDR", &png_header(width, height, 8, 3)),
            (b"PLTE", &[0; 12]),
            (b"IDAT", &deflate(&png_lines(width, height, 8))),
            (b"IEND", &[]),
        ])
    }

    pub fn bmp(width: i32, height: i32, depth: u16) -> Vec<u8> {
        let line = (width as usize * depth as usize).div_ceil(32) * 4;
        let offset = 54 + 4 * 256;
        let mut file = vec![0; offset + line * height.unsigned_abs() as usize];
        file[..2].copy_from_slice(b"BM");
        file[10..14].copy_from_slice(&(offset as u32).to_le_bytes());
        file[14..18].copy_from_slice(&40u32.to_le_bytes());
        file[18..22].copy_from_slice(&width.to_le_bytes());
        file[22..26].copy_from_slice(&height.to_le_bytes());
        file[26..28].copy_from_slice(&1u16.to_le_bytes());
        file[28..30].copy_from_slice(&depth.to_le_bytes());
        file
    }

    /// `length` of the content is 768 + `width` * `height` in good files.
    pub fn xyz(width: u16, height: u16, length: usize) -> Vec<u8> {
        let (width, height) = (width.to_le_bytes(), height.to_le_bytes());
        [b"XYZ1", &width[..], &height, &deflate(&vec![0; length])].concat()
    }
}

/// `engine/tests/map_screen.rs` compares many more files, also damaged ones, with the original.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        let read = |bytes: &[u8]| {
            let image = Image::read(bytes, "", true).ok()?;
            assert_eq!(image.pixels.len(), (image.width * image.height) as usize);
            Some((image.width, image.height, image.bits_per_pixel))
        };
        let info = |width, height, bits_per_pixel| Some((width, height, bits_per_pixel));
        assert_eq!(read(&files::png(37, 5)), info(37, 5, 8));
        assert_eq!(read(&files::bmp(37, -5, 4)), info(37, 5, 4));
        assert_eq!(read(&files::xyz(37, 5, 768 + 37 * 5)), info(37, 5, 8));
        assert_eq!(read(&files::bmp(37, 5, 24)), None);
        assert_eq!(read(&files::xyz(37, 5, 768 + 37 * 5 + 1)), None);
        let colors = files::png_of(&[
            (b"IHDR", &files::png_header(3, 3, 8, 2)),
            (b"IDAT", &files::deflate(&files::png_lines(3, 3, 24))),
            (b"IEND", &[]),
        ]);
        assert_eq!(read(&colors), info(3, 3, 24));
        assert_eq!(read(&colors[..colors.len() - 1]), None);
        assert_eq!(read(b""), None);
    }

    /// The place of the pixels has 32 bits, and with that of the line it can be more.
    #[test]
    fn pixels_behind_the_end_are_missing() {
        let mut file = files::bmp(2, 4, 8);
        for (color, bytes) in (0..=255).zip(file[54..].chunks_exact_mut(4)) {
            bytes[0] = color;
        }
        file[10..14].copy_from_slice(&0xFFFF_FFF8_u32.to_le_bytes());
        let image = Image::read(&file, "", false).unwrap();
        assert_eq!(image.pixels, [0xFF00_0000; 8]);
    }

    /// The data of a tiny image that would go on for hours: a chunk that says it has 2 GB, and
    /// the end of the file is read again and again.
    #[test]
    fn endless_data() {
        // The codes for zeros, then two bits for each 258 of them
        let codes = b"\x78\xDA\xEC\xC1\x01\x01\0\0\0\x80\x90\xFE\xAF\xEE\x08\x0A";
        let mut file = files::png_of(&[
            (b"IHDR", &files::png_header(16, 16, 8, 3)),
            (b"PLTE", &[0; 12]),
        ]);
        file.extend(0x7FFF_FFF0u32.to_be_bytes());
        file.extend(b"IDAT");
        file.extend(codes);
        file.resize(file.len() + 20_000, 0);
        assert!(Image::read(&file, "", true).is_err());
    }
}
