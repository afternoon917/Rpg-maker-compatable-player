//! PNG files: `src/image_png.cpp` and the part of libpng 1.6 behind it, also its checks and
//! its messages for damaged files. [`write`] is for screenshots.
//!
//! Left out are the messages for the log about mistakes that do not matter.

use std::borrow::Cow;
use std::io::{self, Write};

use flate2::{Compression, Crc, write::ZlibEncoder};

use super::bitmap::Bitmap;
use super::blend::ALPHA;
use super::image::{Image, MAX_PIXELS, array, inflate_all};
use super::inflate::{Inflater, Stop};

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
        None => reader.read_lines(&header, length)?,
    };
    reader.read_end()?;

    let mut pixels = Vec::with_capacity(size as usize);
    let mut row = Row::new(&header);
    let mut rest = &mut lines[..];
    let mut previous: &[u8] = &[];
    for (width, line_in_pass) in header.lines().take(header.height as usize) {
        let (line, next) = rest.split_at_mut(1 + header.line_length(width));
        rest = next;
        let (filter, line) = line.split_at_mut(1);
        if line_in_pass == 0 {
            previous = &[];
        }
        unfilter(filter[0], line, previous, header.bytes_per_pixel());
        previous = line;
        row.read(line, width as usize);
        row.push_pixels(&mut pixels, transparent);
    }
    Ok(Image {
        width: header.width as i32,
        height: header.height as i32,
        bits_per_pixel: header.bits_per_pixel(),
        pixels,
    })
}

/// A file with a picture that is `scale` times as big. The alpha channel is left out.
pub fn write(picture: &Bitmap, scale: usize) -> io::Result<Vec<u8>> {
    let mut lines = ZlibEncoder::new(Vec::new(), Compression::default());
    let line_length = 3 * picture.width() as usize * scale;
    // A line begins with the number of its filter: 0 is none, with 2 it is the difference to
    // the line above
    let same_line = [&[2][..], &vec![0; line_length]].concat();
    for line in picture.pixels().chunks_exact(picture.width() as usize) {
        lines.write_all(&[0])?;
        for pixel in line {
            let [_, red, green, blue] = pixel.to_be_bytes();
            for _ in 0..scale {
                lines.write_all(&[red, green, blue])?;
            }
        }
        for _ in 1..scale {
            lines.write_all(&same_line)?;
        }
    }

    let size = |length: i32| (length as u32 * scale as u32).to_be_bytes();
    let (width, height) = (size(picture.width()), size(picture.height()));
    // 8 bits for each of the three colors
    let header = [&width[..], &height, &[8, 2, 0, 0, 0]].concat();
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, content) in [
        (b"IHDR", header),
        (b"IDAT", lines.finish()?),
        (b"IEND", vec![]),
    ] {
        let mut crc = Crc::new();
        crc.update(name);
        crc.update(&content);
        file.extend((content.len() as u32).to_be_bytes());
        file.extend(name);
        file.extend(content);
        file.extend(crc.sum().to_be_bytes());
    }
    Ok(file)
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

    /// Number of bytes of a line without its filter
    fn line_length(&self, width: u32) -> usize {
        (width as usize * self.channels() * self.bit_depth as usize).div_ceil(8)
    }

    /// For the filters
    fn bytes_per_pixel(&self) -> usize {
        (self.channels() * self.bit_depth as usize).div_ceil(8)
    }

    /// Widths of all lines of the file and their numbers in the pass. The original reads only
    /// the first `height` ones, also when the image is interlaced: then these are lines of
    /// the first passes.
    fn lines(&self) -> impl Iterator<Item = (u32, u32)> {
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
        lines.flat_map(|(width, lines)| (0..lines).map(move |line| (width, line)))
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
                (b"tRNS", Some(header))
                    if header.color_type == Header::GRAY && header.transparent_gray.is_none() =>
                {
                    let content = self.take(length as usize);
                    if self.finish_chunk(0)? && length == 2 {
                        header.transparent_gray = array(content, 0).map(u16::from_be_bytes);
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
                .map(|(width, _)| 1 + header.line_length(width))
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

    /// The lines that the original reads, with all checks in the order of libpng.
    fn read_lines(&mut self, header: &Header, length: u32) -> Result<Vec<u8>> {
        let mut data = ImageData {
            reader: self,
            left: length,
            piece: Vec::new(),
            inflater: Inflater::default(),
        };
        for (width, _) in header.lines().take(header.height as usize) {
            let start = data.inflater.output.len();
            let end = start + 1 + header.line_length(width);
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
