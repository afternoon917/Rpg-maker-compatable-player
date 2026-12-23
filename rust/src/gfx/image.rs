//! Files of images: `src/image_png.cpp`, `src/image_bmp.cpp` and `src/image_xyz.cpp`.
//!
//! So far only the size, and whether the original can read the file. Drawing (M3) adds the
//! pixels.

use std::io::{self, Read};

use flate2::Crc;
use flate2::read::ZlibDecoder;

/// What an image file says about itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub width: i32,
    pub height: i32,
    /// 4 or 8 for images with a palette or in gray, else 24 or 32
    pub bits_per_pixel: i32,
}

impl ImageInfo {
    /// The limit of libpng for both sides. The other formats have none in the original.
    const MAX_SIDE: i64 = 1_000_000;
    /// The same limit as [`Bitmap`](super::bitmap::Bitmap) has
    const MAX_PIXELS: i64 = 1 << 26;

    fn new(width: i64, height: i64, bits_per_pixel: i32) -> Option<Self> {
        let sides = 1..=Self::MAX_SIDE;
        let is_valid = sides.contains(&width) && sides.contains(&height);
        (is_valid && width * height <= Self::MAX_PIXELS).then_some(Self {
            width: width as i32,
            height: height as i32,
            bits_per_pixel,
        })
    }

    /// `None` if the original cannot read the file.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        match bytes {
            [b'X', b'Y', b'Z', b'1', ..] => read_xyz(bytes),
            [b'B', b'M', _, ..] => read_bmp(bytes),
            [_, b'P', b'N', b'G', ..] => read_png(bytes),
            _ => None,
        }
    }
}

fn read_xyz(bytes: &[u8]) -> Option<ImageInfo> {
    let number = |at| Some(i64::from(u16::from_le_bytes(array(bytes, at)?)));
    let info = ImageInfo::new(number(4)?, number(6)?, 8)?;
    // It may be shorter than the palette and the pixels, but not longer
    let max = 768 + i64::from(info.width) * i64::from(info.height);
    let mut data = ZlibDecoder::new(&bytes[8..]).take(max as u64 + 1);
    let length = io::copy(&mut data, &mut io::sink()).ok()?;
    (length <= max as u64).then_some(info)
}

fn read_bmp(bytes: &[u8]) -> Option<ImageInfo> {
    const HEADER: usize = 14;
    if bytes.len() < 64 {
        return None;
    }
    let short = |at| Some(u16::from_le_bytes(array(bytes, HEADER + at)?));
    let long = |at| Some(i32::from_le_bytes(array(bytes, HEADER + at)?));
    let (width, height, planes, depth, compression) = match long(0)? {
        12 => (short(4)?.into(), short(6)?.into(), short(8)?, short(10)?, 0),
        _ => (long(4)?, long(8)?, short(12)?, short(14)?, long(16)?),
    };
    if planes != 1 || !matches!(depth, 4 | 8) || compression != 0 {
        return None;
    }
    // A negative height stands for the other order of the lines. Pixels that are missing at
    // the end of the file are no error, the original reads on there.
    ImageInfo::new(width.into(), i64::from(height).abs(), depth.into())
}

/// The checks of libpng, without the damages that it only warns of.
fn read_png(bytes: &[u8]) -> Option<ImageInfo> {
    let mut chunks = Chunks(bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?);
    let (b"IHDR", header) = chunks.next()? else {
        return None;
    };
    let header = PngHeader::read(header)?;

    let mut has_palette = false;
    let mut data = Vec::new();
    while data.is_empty() {
        match chunks.next()? {
            (b"IDAT", _) if header.color_type == PngHeader::PALETTE && !has_palette => return None,
            (b"IDAT", content) => data.push(content),
            (b"PLTE", content) => {
                let is_valid = (1..=256).contains(&(content.len() / 3)) && content.len() % 3 == 0;
                if has_palette || (header.color_type == PngHeader::PALETTE && !is_valid) {
                    return None;
                }
                has_palette = true;
            }
            (name, _) if name[0].is_ascii_uppercase() => return None,
            _ => {}
        }
    }
    // What comes after the pixels only has to be undamaged
    let mut is_data = true;
    loop {
        match chunks.next()? {
            (b"IDAT", content) if is_data => data.push(content),
            (b"IEND", _) => break,
            (b"IHDR", _) => return None,
            _ => is_data = false,
        }
    }
    let (width, height) = (header.width.into(), header.height.into());
    let info = ImageInfo::new(width, height, header.bits_per_pixel())?;
    header.check_lines(&data.concat())?;
    Some(info)
}

struct PngHeader {
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    interlaced: bool,
}

impl PngHeader {
    const PALETTE: u8 = 3;

    fn read(chunk: &[u8]) -> Option<Self> {
        let chunk: &[u8; 13] = chunk.try_into().ok()?;
        let [.., bit_depth, color_type, compression, filter, interlace] = *chunk;
        let header = Self {
            width: u32::from_be_bytes(array(chunk, 0)?),
            height: u32::from_be_bytes(array(chunk, 4)?),
            bit_depth,
            color_type,
            interlaced: interlace == 1,
        };
        let is_valid_depth = match color_type {
            0 => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
            Self::PALETTE => matches!(bit_depth, 1 | 2 | 4 | 8),
            2 | 4 | 6 => matches!(bit_depth, 8 | 16),
            _ => false,
        };
        let is_valid = is_valid_depth && (compression, filter) == (0, 0) && interlace < 2;
        is_valid.then_some(header)
    }

    /// As the reader of the original counts them, also for gray with 16 bits
    fn bits_per_pixel(&self) -> i32 {
        match self.color_type {
            2 => 24,
            6 => 32,
            _ => 8,
        }
    }

    /// Width of the first `height` lines of the file. The original reads no more, also when
    /// the image is interlaced: then these are lines of the first passes.
    fn line_widths(&self) -> impl Iterator<Item = u32> {
        // Start and distance of the columns and lines
        const PASSES: [[u32; 4]; 7] = [
            [0, 8, 0, 8],
            [4, 8, 0, 8],
            [0, 4, 4, 8],
            [2, 4, 0, 4],
            [0, 2, 2, 4],
            [1, 2, 0, 2],
            [0, 1, 1, 2],
        ];
        let passes = if self.interlaced {
            &PASSES[..]
        } else {
            &[[0, 1, 0, 1]]
        };
        let count = |size: u32, start: u32, step: u32| size.saturating_sub(start).div_ceil(step);
        let lines = passes.iter().map(move |[x, step_x, y, step_y]| {
            let width = count(self.width, *x, *step_x);
            let lines = count(self.height, *y, *step_y);
            (width, if width == 0 { 0 } else { lines })
        });
        lines
            .flat_map(|(width, lines)| std::iter::repeat_n(width, lines as usize))
            .take(self.height as usize)
    }

    fn check_lines(&self, data: &[u8]) -> Option<()> {
        let channels = match self.color_type {
            2 => 3,
            4 => 2,
            6 => 4,
            _ => 1,
        };
        let bits = u64::from(self.bit_depth) * channels;
        let mut data = ZlibDecoder::new(data);
        for width in self.line_widths() {
            let mut filter = [0];
            data.read_exact(&mut filter).ok()?;
            let length = (u64::from(width) * bits).div_ceil(8);
            let line = io::copy(&mut data.by_ref().take(length), &mut io::sink()).ok()?;
            if filter[0] > 4 || line < length {
                return None;
            }
        }
        // The sum at the end is checked together with the last line
        data.read(&mut [0]).ok().map(|_| ())
    }
}

/// The chunks of a PNG file. Ends before one that libpng refuses.
struct Chunks<'a>(&'a [u8]);

impl<'a> Iterator for Chunks<'a> {
    type Item = (&'a [u8; 4], &'a [u8]);

    fn next(&mut self) -> Option<Self::Item> {
        let length = u32::from_be_bytes(array(self.0, 0)?) as usize;
        let checked = self.0.get(4..length.checked_add(8)?)?;
        let sum = u32::from_be_bytes(array(self.0, length + 8)?);
        self.0 = &self.0[length + 12..];

        let (name, content) = checked.split_first_chunk::<4>()?;
        if !name.iter().all(u8::is_ascii_alphabetic) {
            return None;
        }
        let mut crc = Crc::new();
        crc.update(checked);
        // Damaged chunks that are not necessary are left out
        (crc.sum() == sum || name[0].is_ascii_lowercase()).then_some((name, content))
    }
}

/// `N` bytes at a position, `None` if there are less.
fn array<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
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
        let read = |bytes: &[u8]| ImageInfo::read(bytes);
        let info = |width, height, bits_per_pixel| {
            Some(ImageInfo {
                width,
                height,
                bits_per_pixel,
            })
        };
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
}
