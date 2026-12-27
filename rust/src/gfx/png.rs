//! PNG files: `src/image_png.cpp` and the part of libpng 1.6 behind it, also its checks and
//! its messages for damaged files. [`read_glyph`] is for the pictures in a font, [`write`] for
//! screenshots, [`write_part`] for a command of a patch.
//!
//! Left out are the messages for the log about mistakes that do not matter.

use std::borrow::Cow;
use std::io::{self, Write};

use flate2::{Compression, Crc, write::ZlibEncoder};

use super::bitmap::Bitmap;
use super::blend::ALPHA;
use super::blend_mode::BlendMode;
use super::image::{Image, MAX_PIXELS, array, inflate_all};
use super::inflate::{Inflater, Stop};
use super::opacity::Opacity;
use super::rect::Rect;

type Result<T = ()> = std::result::Result<T, String>;

/// Reads a file. The error is the message of libpng.
pub fn read(bytes: &[u8], transparent: bool) -> Result<Image> {
    let mut reader = Reader::new(bytes)?;
    let (header, length) = reader.read_header()?;
    let size = header.width as u64 * header.height as u64;
    if size > MAX_PIXELS {
        return Err("Out of memory".to_owned());
    }
    let mut lines = match reader.read_good_lines(&header, length) {
        Some(lines) => lines,
        None => reader.read_lines(&header, length, header.height as usize)?,
    };
    reader.read_end()?;

    let mut pixels = Vec::with_capacity(size as usize);
    let mut row = Row::new(&header);
    let mut rest = &mut lines[..];
    let mut previous: &[u8] = &[];
    // The original reads only the first `height` lines, also when the image is interlaced: then
    // these are lines of the first passes.
    for place in header.lines().take(header.height as usize) {
        let line;
        (line, rest) = header.next_line(rest, &place, previous);
        previous = line;
        row.read(line, place.width as usize);
        row.push_pixels(&mut pixels, transparent);
    }
    Ok(Image {
        width: header.width as i32,
        height: header.height as i32,
        bits_per_pixel: header.bits_per_pixel(),
        pixels,
    })
}

/// Width and height of the picture of a glyph, or `None` if FreeType refuses it because of what
/// comes before its pixels (the first half of `Load_SBit_Png`)
pub fn glyph_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let is_whole = has_whole_chunks(bytes, b"IDAT");
    let (header, _) = Reader::new(bytes).ok()?.read_header().ok()?;
    is_whole.then_some((header.width, header.height))
}

/// The pixels of a glyph with B, G, R and A. The colors are multiplied with alpha
/// (`premultiply_data`). Unlike [`read`] this knows interlaced images, and transparent colors of
/// all kinds of images.
pub fn read_glyph(bytes: &[u8]) -> Option<Vec<u8>> {
    if !has_whole_chunks(bytes, b"IEND") {
        return None;
    }
    let mut reader = Reader::new(bytes).ok()?;
    let (header, length) = reader.read_header().ok()?;
    let (width, height) = (header.width as usize, header.height as usize);
    if width as u64 * height as u64 > MAX_PIXELS {
        return None;
    }
    let mut lines = match reader.read_good_lines(&header, length) {
        Some(lines) => lines,
        None => reader.read_lines(&header, length, usize::MAX).ok()?,
    };
    reader.read_end().ok()?;

    let colors = (header.color_type == Header::PALETTE).then(|| header.glyph_colors());
    let mut pixels = vec![0; width * height * 4];
    let mut row = Row::new(&header);
    let mut rest = &mut lines[..];
    let mut previous: &[u8] = &[];
    for place in header.lines() {
        let line;
        (line, rest) = header.next_line(rest, &place, previous);
        previous = line;
        row.read_glyph(line, place.width as usize);
        let line = pixels.chunks_exact_mut(width * 4).nth(place.y as usize)?;
        let line = line.as_chunks_mut::<4>().0.get_mut(place.x as usize..);
        let (line, step) = (line.unwrap_or_default(), place.step as usize);
        if let Some(colors) = &colors {
            let indices = row.bytes.iter();
            put(line, step, indices.map(|&index| colors[usize::from(index)]));
        } else {
            let pixels = row.bytes.as_chunks::<4>().0.iter();
            put(line, step, pixels.map(|&pixel| multiplied(pixel)));
        }
    }
    Some(pixels)
}

/// Puts pixels into a line, `step` from one to the next. For 1 a simple loop is much faster.
fn put(line: &mut [[u8; 4]], step: usize, pixels: impl Iterator<Item = [u8; 4]>) {
    if step == 1 {
        for (to, pixel) in line.iter_mut().zip(pixels) {
            *to = pixel;
        }
    } else {
        for (to, pixel) in line.iter_mut().step_by(step).zip(pixels) {
            *to = pixel;
        }
    }
}

/// `premultiply_data` of `pngshim.c`: R, G, B and A become B, G, R and A.
fn multiplied([red, green, blue, alpha]: [u8; 4]) -> [u8; 4] {
    // Exactly the result for an alpha of 0 and 255, too
    let multiplied = |color: u8| {
        let product = u16::from(color) * u16::from(alpha) + 0x80;
        ((product + (product >> 8)) >> 8) as u8
    };
    [multiplied(blue), multiplied(green), multiplied(red), alpha]
}

/// The end of the data stops FreeType, which [`Reader`] does not know.
fn has_whole_chunks(bytes: &[u8], last: &[u8; 4]) -> bool {
    let mut rest = bytes.get(8..).unwrap_or_default();
    while let Some((length, content)) = rest.split_first_chunk() {
        let length = u32::from_be_bytes(*length) as usize;
        if last == b"IDAT" && content.starts_with(last) {
            return true;
        }
        let Some(next) = content.get(length.saturating_add(8)..) else {
            return false;
        };
        if content.starts_with(last) {
            return true;
        }
        rest = next;
    }
    false
}

/// A file with a picture that is `scale` times as big. The alpha channel is left out. A picture
/// without pixels is an error: the format has none.
pub fn write(picture: &Bitmap, scale: usize) -> io::Result<Vec<u8>> {
    if picture.rect().is_empty() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut lines = ZlibEncoder::new(Vec::new(), Compression::default());
    let line_length = 3 * picture.width() as usize * scale;
    // A line begins with the number of its filter: 0 is none, with 2 it is the difference to
    // the line above
    let same_line = [&[2][..], &vec![0; line_length]].concat();
    // Whole lines, because every write costs as much as thousands of bytes
    let mut bytes = Vec::with_capacity(1 + line_length);
    for line in picture.pixels().chunks_exact(picture.width() as usize) {
        bytes.clear();
        bytes.push(0);
        for pixel in line {
            let [_, red, green, blue] = pixel.to_be_bytes();
            for _ in 0..scale {
                bytes.extend([red, green, blue]);
            }
        }
        lines.write_all(&bytes)?;
        for _ in 1..scale {
            lines.write_all(&same_line)?;
        }
    }
    let size = |length: i32| length as u32 * scale as u32;
    let size = (size(picture.width()), size(picture.height()));
    Ok(file(size, RGB, lines.finish()?))
}

/// `WritePNG` with a part of a picture. It has an alpha channel if the picture has one, and
/// then the colors stay multiplied with it. Outside of the picture everything is 0. `None` for
/// an empty part.
pub fn write_part(picture: &Bitmap, part: &Rect) -> Option<Vec<u8>> {
    if part.is_empty() {
        return None;
    }
    let mut copy = Bitmap::new(part.width, part.height, true)?;
    let (all, opaque) = (picture.rect(), Opacity::OPAQUE);
    let at = (part.x.checked_neg()?, part.y.checked_neg()?);
    copy.mode_blit(at.0, at.1, picture, &all, opaque, BlendMode::Default);
    let color_type = if picture.is_transparent() { RGBA } else { RGB };
    let mut lines = ZlibEncoder::new(Vec::new(), Compression::default());
    let mut bytes = Vec::new();
    for line in copy.pixels().chunks_exact(part.width as usize) {
        bytes.clear();
        bytes.push(0);
        for pixel in line {
            let [alpha, red, green, blue] = pixel.to_be_bytes();
            let length = if color_type == RGBA { 4 } else { 3 };
            bytes.extend_from_slice(&[red, green, blue, alpha][..length]);
        }
        lines.write_all(&bytes).ok()?;
    }
    let size = (part.width as u32, part.height as u32);
    Some(file(size, color_type, lines.finish().ok()?))
}

/// Color types of the format
const RGB: u8 = 2;
const RGBA: u8 = 6;

/// With 8 bits for each color
fn file((width, height): (u32, u32), color_type: u8, lines: Vec<u8>) -> Vec<u8> {
    let (width, height) = (width.to_be_bytes(), height.to_be_bytes());
    let header = [&width[..], &height, &[8, color_type, 0, 0, 0]].concat();
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, content) in [(b"IHDR", header), (b"IDAT", lines), (b"IEND", vec![])] {
        let mut crc = Crc::new();
        crc.update(name);
        crc.update(&content);
        file.extend((content.len() as u32).to_be_bytes());
        file.extend(name);
        file.extend(content);
        file.extend(crc.sum().to_be_bytes());
    }
    file
}

struct Header {
    width: u32,
    height: u32,
    bit_depth: u8,
    color_type: u8,
    interlaced: bool,
    palette: Option<Vec<[u8; 3]>>,
    /// The transparent color of a gray image
    transparent_gray: Option<u16>,
    /// The same for other images. Only glyphs have it.
    transparent_color: Option<[u16; 3]>,
    /// Alpha for the first colors of the palette, only for glyphs
    palette_alpha: Vec<u8>,
}

/// Where a line of the file is in the image
struct Line {
    /// Number of pixels
    width: u32,
    /// Whether this line begins a pass
    is_first: bool,
    /// Of the first pixel
    x: u32,
    y: u32,
    /// From one pixel to the next
    step: u32,
}

impl Header {
    const GRAY: u8 = 0;
    const PALETTE: u8 = 3;

    fn new(chunk: [u8; 13]) -> Result<Self> {
        let number = |at: usize| u32::from_be_bytes([0, 1, 2, 3].map(|i| chunk[at + i]));
        let [.., bit_depth, color_type, compression, filter, interlace] = chunk;
        let (width, height) = (number(0), number(4));
        if width.max(height) > i32::MAX as u32 {
            return Err(OUT_OF_RANGE.to_owned());
        }
        let is_valid_depth = match color_type {
            Self::GRAY => matches!(bit_depth, 1 | 2 | 4 | 8 | 16),
            Self::PALETTE => matches!(bit_depth, 1 | 2 | 4 | 8),
            2 | 4 | 6 => matches!(bit_depth, 8 | 16),
            _ => false,
        };
        let sides = 1..=1_000_000;
        let is_valid = sides.contains(&width)
            && sides.contains(&height)
            && is_valid_depth
            && (compression, filter) == (0, 0)
            && interlace < 2;
        if !is_valid {
            return Err("Invalid IHDR data".to_owned());
        }
        Ok(Self {
            width,
            height,
            bit_depth,
            color_type,
            interlaced: interlace == 1,
            palette: None,
            transparent_gray: None,
            transparent_color: None,
            palette_alpha: Vec::new(),
        })
    }

    /// As the original counts them, also for gray with 16 bits
    fn bits_per_pixel(&self) -> i32 {
        match self.color_type {
            2 => 24,
            6 => 32,
            _ => 8,
        }
    }

    fn channels(&self) -> usize {
        match self.color_type {
            2 => 3,
            4 => 2,
            6 => 4,
            _ => 1,
        }
    }

    fn is_transparent(&self) -> bool {
        self.transparent_gray.is_some()
            || self.transparent_color.is_some()
            || !self.palette_alpha.is_empty()
    }

    /// The palette for the picture of a glyph: B, G, R and A
    fn glyph_colors(&self) -> [[u8; 4]; 256] {
        let palette = self.palette.as_deref().unwrap_or_default();
        std::array::from_fn(|index| {
            let [red, green, blue] = palette.get(index).copied().unwrap_or_default();
            let alpha = self.palette_alpha.get(index).copied().unwrap_or(255);
            multiplied([red, green, blue, alpha])
        })
    }

    /// The chunk `tRNS`. A wrong length does not matter.
    fn read_transparency(&mut self, content: &[u8], length: usize) {
        let colors = self.palette.as_ref().map_or(0, Vec::len);
        match (self.color_type, length) {
            (Self::GRAY, 2) => {
                self.transparent_gray = array(content, 0).map(u16::from_be_bytes);
            }
            (2, 6) => {
                let color = |at| array(content, at).map(u16::from_be_bytes);
                self.transparent_color = color(0)
                    .zip(color(2))
                    .zip(color(4))
                    .map(|((red, green), blue)| [red, green, blue]);
            }
            (Self::PALETTE, 1..) if length <= colors => self.palette_alpha = content.to_vec(),
            _ => {}
        }
    }

    /// Number of bytes of a line without its filter
    fn line_length(&self, width: u32) -> usize {
        (width as usize * self.channels() * self.bit_depth as usize).div_ceil(8)
    }

    /// For the filters
    fn bytes_per_pixel(&self) -> usize {
        (self.channels() * self.bit_depth as usize).div_ceil(8)
    }

    /// All lines of the file
    fn lines(&self) -> impl Iterator<Item = Line> {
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
        passes.iter().flat_map(move |&[x, step_x, y, step_y]| {
            let width = count(self.width, x, step_x);
            let lines = count(self.height, y, step_y);
            let lines = if width == 0 { 0 } else { lines };
            (0..lines).map(move |line| Line {
                width,
                is_first: line == 0,
                x,
                y: y + line * step_y,
                step: step_x,
            })
        })
    }

    /// Takes a line from the unpacked data and removes its filter.
    fn next_line<'a>(
        &self,
        data: &'a mut [u8],
        place: &Line,
        previous: &[u8],
    ) -> (&'a [u8], &'a mut [u8]) {
        let (line, rest) = data.split_at_mut(1 + self.line_length(place.width));
        let (filter, line) = line.split_at_mut(1);
        let previous = if place.is_first { &[] } else { previous };
        unfilter(filter[0], line, previous, self.bytes_per_pixel());
        (line, rest)
    }
}

const OUT_OF_RANGE: &str = "PNG unsigned integer out of range";
const NOT_ENOUGH_DATA: &str = "Not enough image data";

/// Reads the chunks of a file.
#[derive(Clone, Copy)]
struct Reader<'a> {
    file: &'a [u8],
    /// The same from the name of the current chunk on
    chunk: &'a [u8],
    name: [u8; 4],
}

impl<'a> Reader<'a> {
    fn new(file: &'a [u8]) -> Result<Self> {
        const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
        let mut reader = Self {
            file,
            chunk: &[],
            name: [0; 4],
        };
        let signature = reader.take(8);
        if !signature.starts_with(&SIGNATURE[..4]) {
            return Err("Not a PNG file".to_owned());
        }
        if signature != SIGNATURE {
            return Err("PNG file corrupted by ASCII conversion".to_owned());
        }
        Ok(reader)
    }

    /// The next bytes, less at the end of the file.
    fn take(&mut self, length: usize) -> &'a [u8] {
        let (bytes, rest) = self.file.split_at(length.min(self.file.len()));
        self.file = rest;
        bytes
    }

    fn is_critical(&self) -> bool {
        self.name[0].is_ascii_uppercase()
    }

    /// An error in the current chunk
    fn error<T>(&self, message: &str) -> Result<T> {
        let name = self.name.iter().map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' => (*byte as char).to_string(),
            _ => format!("[{byte:02X}]"),
        });
        Err(format!("{}: {message}", name.collect::<String>()))
    }

    /// Begins the next chunk and returns its length.
    fn next_chunk(&mut self) -> Result<u32> {
        self.chunk = self.file.get(4..).unwrap_or_default();
        // The end of the file does not stop the original. It has undefined numbers then,
        // which are almost always 0.
        let mut header = [0; 8];
        let bytes = self.take(8);
        header[..bytes.len()].copy_from_slice(bytes);
        let [a, b, c, d, name @ ..] = header;
        self.name = name;
        let length = u32::from_be_bytes([a, b, c, d]);
        if length > i32::MAX as u32 {
            return Err(OUT_OF_RANGE.to_owned());
        }
        if !self.name.iter().all(u8::is_ascii_alphabetic) {
            return self.error("invalid chunk type");
        }
        Ok(length)
    }

    /// Checks the sum at the end of a chunk after skipping what was not read of it. Returns
    /// whether it is right; for important chunks a wrong one is an error.
    fn finish_chunk(&mut self, skip: u32) -> Result<bool> {
        self.take(skip as usize);
        let mut crc = Crc::new();
        crc.update(&self.chunk[..self.chunk.len() - self.file.len()]);
        let is_right = array(self.take(4), 0).map(u32::from_be_bytes) == Some(crc.sum());
        if !is_right && self.is_critical() {
            return self.error("CRC error");
        }
        Ok(is_right)
    }

    /// Reads until the image data begins. Also returns the length of its first chunk.
    fn read_header(&mut self) -> Result<(Header, u32)> {
        let mut header = None;
        loop {
            let length = self.next_chunk()?;
            match (&self.name, &mut header) {
                (b"IDAT", None) => return self.error("Missing IHDR before IDAT"),
                (
                    b"IDAT",
                    Some(Header {
                        color_type: Header::PALETTE,
                        palette: None,
                        ..
                    }),
                ) => {
                    return self.error("Missing PLTE before IDAT");
                }
                (b"IDAT", Some(_)) => break Ok((header.unwrap(), length)),
                (b"IHDR", Some(_)) | (b"IEND", _) => return self.error("out of place"),
                (b"IHDR", None) => {
                    if length != 13 {
                        return self.error("invalid");
                    }
                    let content = array(self.take(13), 0);
                    self.finish_chunk(0)?;
                    header = Some(Header::new(content.unwrap_or_default())?);
                }
                (b"PLTE", Some(header)) => self.read_palette(header, length)?,
                (b"tRNS", Some(header)) if !header.is_transparent() => {
                    let content = self.take(length as usize);
                    if self.finish_chunk(0)? {
                        header.read_transparency(content, length as usize);
                    }
                }
                (_, header) => self.skip_chunk(length, header.is_some())?,
            }
        }
    }

    fn read_palette(&mut self, header: &mut Header, length: u32) -> Result {
        if header.palette.is_some() {
            return self.error("duplicate");
        }
        // Remembered also for images that do not use it
        header.palette = Some(Vec::new());
        let content = self.take(length as usize);
        self.finish_chunk(0)?;
        if matches!(header.color_type, Header::GRAY | 4) {
            return Ok(());
        }
        if length > 3 * 256 || !length.is_multiple_of(3) {
            return match header.color_type {
                Header::PALETTE => self.error("invalid"),
                _ => Ok(()),
            };
        }
        if length == 0 {
            return Err("Invalid palette".to_owned());
        }
        let count = 1 << header.bit_depth.min(8);
        let colors = content.as_chunks::<3>().0;
        header.palette = Some(colors.iter().take(count).copied().collect());
        Ok(())
    }

    /// A chunk that is not used.
    fn skip_chunk(&mut self, length: u32, has_header: bool) -> Result {
        const KNOWN: [&[u8; 4]; 18] = [
            b"PLTE", b"bKGD", b"cHRM", b"eXIf", b"gAMA", b"hIST", b"oFFs", b"pCAL", b"sCAL",
            b"pHYs", b"sBIT", b"sRGB", b"iCCP", b"sPLT", b"tEXt", b"tIME", b"tRNS", b"zTXt",
        ];
        let is_known = KNOWN.iter().any(|name| **name == self.name) || self.name == *b"iTXt";
        if is_known && !has_header {
            return self.error("missing IHDR");
        }
        self.finish_chunk(length)?;
        if !is_known && self.is_critical() {
            return self.error("unhandled critical chunk");
        }
        Ok(())
    }

    /// The lines of all passes, when nothing at all is wrong with them. `length` is that of
    /// the first chunk. Else this does nothing.
    fn read_good_lines(&mut self, header: &Header, mut length: u32) -> Option<Vec<u8>> {
        let mut reader = *self;
        let mut data = Cow::Borrowed(&[][..]);
        let last = loop {
            let content = reader.take(length as usize);
            if data.is_empty() {
                data = Cow::Borrowed(content);
            } else {
                data.to_mut().extend(content);
            }
            let chunk = reader;
            if !reader.finish_chunk(0).ok()? {
                return None;
            }
            length = reader.next_chunk().ok()?;
            if reader.name != *b"IDAT" {
                break chunk;
            }
        };
        let lengths = || {
            header
                .lines()
                .map(|line| 1 + header.line_length(line.width))
        };
        let size = lengths().sum();
        // libpng finds out when lines need more than the window
        let window_size = data.first()? >> 4;
        if window_size > 7 || (window_size < 7 && size > 256 << window_size) {
            return None;
        }
        let lines = inflate_all(&data, size)?;
        let mut start = 0;
        let has_filters = lengths().all(|length| {
            let filter = lines.get(start);
            start += length;
            filter.is_some_and(|filter| *filter <= 4)
        });
        if lines.len() != size || !has_filters {
            return None;
        }
        *self = last;
        self.finish_chunk(0).ok()?;
        Some(lines)
    }

    /// The first lines, with all checks in the order of libpng.
    fn read_lines(&mut self, header: &Header, length: u32, count: usize) -> Result<Vec<u8>> {
        let mut data = ImageData {
            reader: self,
            left: length,
            piece: Vec::new(),
            inflater: Inflater::default(),
        };
        for line in header.lines().take(count) {
            let start = data.inflater.output.len();
            let end = start + 1 + header.line_length(line.width);
            while data.inflater.output.len() < end {
                if data.inflater.is_empty() {
                    data.read_piece()?;
                }
                match data.inflater.run(end) {
                    Stop::Damaged(message) => return data.reader.error(message),
                    Stop::End if data.inflater.output.len() < end => {
                        return Err(NOT_ENOUGH_DATA.to_owned());
                    }
                    _ => {}
                }
            }
            if data.inflater.output[start] > 4 {
                return Err("bad adaptive filter value".to_owned());
            }
        }
        data.finish()
    }

    /// Goes to the end of the file. The original only wants the chunks to be undamaged.
    fn read_end(&mut self) -> Result {
        loop {
            let length = self.next_chunk()?;
            if self.name == *b"IHDR" {
                return self.error("out of place");
            }
            self.finish_chunk(length)?;
            if self.name == *b"IEND" {
                return Ok(());
            }
        }
    }
}

/// The content of the chunks with the image, for damaged files.
struct ImageData<'r, 'a> {
    reader: &'r mut Reader<'a>,
    /// What was not read of the current chunk
    left: u32,
    piece: Vec<u8>,
    inflater: Inflater,
}

impl ImageData<'_, '_> {
    fn read_piece(&mut self) -> Result {
        while self.left == 0 {
            self.reader.finish_chunk(0)?;
            self.left = self.reader.next_chunk()?;
            if self.reader.name != *b"IDAT" {
                return Err(NOT_ENOUGH_DATA.to_owned());
            }
        }
        let length = self.left.min(8192);
        self.left -= length;
        let content = self.reader.take(length as usize);
        // Sic: at the end of the file the rest of the last piece is used again
        if self.piece.len() < length as usize {
            self.piece = vec![0; length as usize];
        }
        self.piece[..content.len()].copy_from_slice(content);
        self.inflater.add_input(&self.piece[..length as usize]);
        if content.len() < length as usize && self.inflater.input_length() as u64 > MAX_PIXELS {
            return self.reader.error("CRC error");
        }
        Ok(())
    }

    /// Returns the lines and goes on to the end of the last chunk. The original looks for
    /// the end of the compressed data, but ignores mistakes in it.
    fn finish(mut self) -> Result<Vec<u8>> {
        const WINDOW: usize = 1 << 15;
        /// Far more than any image has. The original goes on, which can take hours.
        const MOST: usize = 1 << 28;
        let lines = std::mem::take(&mut self.inflater.output);
        let output = &mut self.inflater.output;
        output.extend(&lines[lines.len().saturating_sub(WINDOW)..]);
        let mut total = 0;
        while !self.inflater.is_done() && total < MOST {
            if self.inflater.is_empty() {
                self.read_piece()?;
            }
            let length = self.inflater.output.len();
            let stop = self.inflater.run(length + 1024);
            let new_length = self.inflater.output.len();
            // Sic: if there is more than the lines, the data needs an end
            total += new_length - length;
            if matches!(stop, Stop::Damaged(_)) || total == 0 {
                break;
            }
            if new_length > 1 << 20 {
                self.inflater.output.drain(..new_length - WINDOW);
            }
        }
        self.reader.finish_chunk(self.left)?;
        Ok(lines)
    }
}

/// Removes the filter of a line. `previous` is empty for the first one.
fn unfilter(filter: u8, line: &mut [u8], previous: &[u8], bytes_per_pixel: usize) {
    let is_first = previous.is_empty();
    match filter {
        1 => {
            for i in bytes_per_pixel..line.len() {
                line[i] = line[i].wrapping_add(line[i - bytes_per_pixel]);
            }
        }
        2 => {
            for (byte, above) in line.iter_mut().zip(previous) {
                *byte = byte.wrapping_add(*above);
            }
        }
        3 => {
            for i in 0..line.len() {
                let above = if is_first { 0 } else { previous[i] };
                let left = if i < bytes_per_pixel {
                    0
                } else {
                    line[i - bytes_per_pixel]
                };
                line[i] = line[i].wrapping_add(((left as u16 + above as u16) / 2) as u8);
            }
        }
        4 => {
            for i in 0..line.len() {
                let above = if is_first { 0 } else { previous[i] };
                let (left, corner) = match i.checked_sub(bytes_per_pixel) {
                    Some(i) => (line[i], if is_first { 0 } else { previous[i] }),
                    None => (0, 0),
                };
                line[i] = line[i].wrapping_add(paeth(left, above, corner));
            }
        }
        _ => {}
    }
}

fn paeth(left: u8, above: u8, corner: u8) -> u8 {
    let [a, b, c] = [left, above, corner].map(i16::from);
    let (to_a, to_b, to_c) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
    if to_a <= to_b && to_a <= to_c {
        left
    } else if to_b <= to_c {
        above
    } else {
        corner
    }
}

/// The buffer in which libpng changes a line.
///
/// Sic: always the whole width is taken from it. In a line of an interlaced image that has
/// fewer pixels, something of the lines before follows.
struct Row<'a> {
    header: &'a Header,
    bytes: Vec<u8>,
}

impl<'a> Row<'a> {
    fn new(header: &'a Header) -> Self {
        // Enough for the largest one, with 16 bits
        let bytes = vec![0; header.width as usize * 8];
        Self { header, bytes }
    }

    /// Does what the original asks for: one byte for an index of the palette, or four bytes
    /// for red, green, blue and alpha.
    fn read(&mut self, line: &[u8], width: usize) {
        self.bytes[..line.len()].copy_from_slice(line);
        let Header {
            bit_depth,
            color_type,
            transparent_gray,
            ..
        } = *self.header;
        if bit_depth < 8 {
            // The largest value becomes 255 in gray images
            let factor = match color_type {
                Header::GRAY => 255 / ((1 << bit_depth) - 1),
                _ => 1,
            };
            for x in (0..width).rev() {
                let bit = x * bit_depth as usize;
                let value = self.bytes[bit / 8] << (bit % 8) >> (8 - bit_depth);
                self.bytes[x] = value * factor;
            }
        }
        if color_type == Header::PALETTE {
            return;
        }

        let mut channels = self.header.channels();
        let is_wide = bit_depth == 16;
        if let Some(gray) = transparent_gray {
            let mask = ((1u32 << bit_depth) - 1) as u16;
            let factor = if bit_depth < 8 { 255 / mask } else { 1 };
            let gray = (gray & mask) * factor;
            if is_wide {
                self.expand(width, |[a, b]: [u8; 2]| {
                    let alpha = if [a, b] == gray.to_be_bytes() { 0 } else { 255 };
                    [a, b, alpha, alpha]
                });
            } else {
                self.expand(width, |[value]: [u8; 1]| {
                    [value, if value as u16 == gray { 0 } else { 255 }]
                });
            }
            channels = 2;
        }
        match (channels, is_wide) {
            (1, false) => self.expand(width, |[a]: [u8; 1]| [a, a, a]),
            (1, true) => self.expand(width, |[a, b]: [u8; 2]| [a, b, a, b, a, b]),
            (2, false) => self.expand(width, |[a, alpha]: [u8; 2]| [a, a, a, alpha]),
            (2, true) => self.expand(width, |[a, b, c, d]: [u8; 4]| [a, b, a, b, a, b, c, d]),
            _ => {}
        }
        channels = if channels % 2 == 1 { 3 } else { 4 };
        if is_wide {
            for i in 0..width * channels {
                self.bytes[i] = self.bytes[2 * i];
            }
        }
        if channels == 3 {
            self.expand(width, |[red, green, blue]: [u8; 3]| [red, green, blue, 255]);
        }
    }

    /// The same for all kinds of images
    fn read_glyph(&mut self, line: &[u8], width: usize) {
        let header = self.header;
        self.read(line, width);
        // `read` left out which pixels have the transparent color.
        let Some(color) = header.transparent_color else {
            return;
        };
        let size = header.bytes_per_pixel();
        for (x, pixel) in line.chunks_exact(size).take(width).enumerate() {
            let is_same = if size == 6 {
                pixel == color.map(u16::to_be_bytes).concat()
            } else {
                pixel == color.map(|color| color as u8)
            };
            if is_same {
                self.bytes[x * 4 + 3] = 0;
            }
        }
    }

    /// Makes every pixel larger.
    fn expand<const OLD: usize, const NEW: usize>(
        &mut self,
        width: usize,
        change: impl Fn([u8; OLD]) -> [u8; NEW],
    ) {
        for x in (0..width).rev() {
            let old = array(&self.bytes, x * OLD).unwrap_or([0; OLD]);
            self.bytes[x * NEW..][..NEW].copy_from_slice(&change(old));
        }
    }

    fn push_pixels(&self, pixels: &mut Vec<u32>, transparent: bool) {
        let width = self.header.width as usize;
        let rgb = |[red, green, blue]: [u8; 3]| u32::from_be_bytes([255, red, green, blue]);
        if self.header.color_type == Header::PALETTE {
            let palette = self.header.palette.as_deref().unwrap_or_default();
            // The rest is black
            let mut colors = [ALPHA; 256];
            for (to, color) in colors.iter_mut().zip(palette) {
                *to = rgb(*color);
            }
            if transparent {
                colors[0] &= !ALPHA;
            }
            pixels.extend(
                self.bytes[..width]
                    .iter()
                    .map(|index| colors[*index as usize]),
            );
            return;
        }
        // Black is transparent in gray images without alpha channel
        let key = (transparent && self.header.color_type == Header::GRAY).then_some(ALPHA);
        let colors = self.bytes.as_chunks::<4>().0[..width].iter();
        pixels.extend(colors.map(|[red, green, blue, alpha]| {
            let pixel = u32::from_be_bytes([*alpha, *red, *green, *blue]);
            if Some(pixel) == key { 0 } else { pixel }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::rand::Rand;

    fn picture(width: i32, height: i32, transparent: bool) -> Bitmap {
        let mut picture = Bitmap::new(width, height, transparent).unwrap();
        let mut rand = Rand::default();
        for (number, pixel) in picture.pixels_mut().iter_mut().enumerate() {
            // Also something that can be compressed
            *pixel = match number / 100 % 2 {
                0 => rand.next_u32(),
                _ => 0x8070_6050,
            };
        }
        picture
    }

    /// Lines that are shorter and longer than all buffers on the way
    const SIZES: [(i32, i32); 9] = [
        (1, 1),
        (1, 300),
        (2, 3),
        (85, 2),
        (320, 240),
        (8191, 3),
        (10923, 2),
        (32766, 1),
        (40000, 2),
    ];

    #[test]
    fn screenshots_are_read_again() {
        for (width, height) in SIZES {
            let picture = picture(width, height, false);
            for scale in 1..=3 {
                let file = write(&picture, scale).unwrap();
                let image = read(&file, true).unwrap();
                let size = [image.width, image.height].map(|length| length as usize);
                let [old_width, old_height] = [width, height].map(|length| length as usize);
                assert_eq!(size, [old_width * scale, old_height * scale]);
                assert_eq!(image.bits_per_pixel, 24);
                let mut expected = Vec::new();
                for line in picture.pixels().chunks_exact(old_width) {
                    let line = line.iter().map(|pixel| pixel | ALPHA);
                    let line: Vec<_> = line.flat_map(|pixel| vec![pixel; scale]).collect();
                    (0..scale).for_each(|_| expected.extend(&line));
                }
                assert!(image.pixels == expected, "{width}x{height} times {scale}");
            }
        }
    }

    #[test]
    fn pictures_without_pixels() {
        for (width, height) in [(5, 0), (0, 0), (0, 5)] {
            assert!(write(&picture(width, height, false), 2).is_err());
        }
    }

    /// Parts inside, over all edges and outside of a picture
    #[test]
    fn parts_of_pictures_are_read_again() {
        for transparent in [true, false] {
            for (width, height) in SIZES.into_iter().filter(|size| size.0 < 32767) {
                let picture = picture(width, height, transparent);
                for part in [
                    picture.rect(),
                    Rect::new(-2, -1, width + 5, height + 3),
                    Rect::new(width / 2, height / 2, width, height),
                    Rect::new(width - 1, 0, 1, height),
                    Rect::new(width, height, 3, 2),
                    Rect::new(-9, 0, 9, 1),
                ] {
                    let file = write_part(&picture, &part).unwrap();
                    let image = read(&file, true).unwrap();
                    assert_eq!((image.width, image.height), (part.width, part.height));
                    let places = (part.y..part.bottom())
                        .flat_map(|y| (part.x..part.right()).map(move |x| (x, y)));
                    let expected = places.map(|(x, y)| {
                        let is_inside = (0..width).contains(&x) && (0..height).contains(&y);
                        let pixel = match is_inside {
                            true => picture.pixels()[(y * width + x) as usize],
                            false => 0,
                        };
                        if transparent { pixel } else { pixel | ALPHA }
                    });
                    let bits = if transparent { 32 } else { 24 };
                    assert_eq!(image.bits_per_pixel, bits);
                    assert!(expected.eq(image.pixels), "{width}x{height} {part:?}");
                }
            }
        }
        let picture = picture(3, 3, true);
        for part in [
            (0, 0, 0, 3),
            (0, 0, 3, 0),
            (0, 0, -1, -1),
            (i32::MIN, 0, 1, 1),
        ] {
            let (x, y, width, height) = part;
            assert_eq!(write_part(&picture, &Rect::new(x, y, width, height)), None);
        }
    }
}
