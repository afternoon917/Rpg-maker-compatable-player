//! BDF fonts: the driver `bdf` of FreeType (`src/bdf/bdflib.c`, `bdfdrivr.c`), bugs included.
//! Bytes are read as `unsigned char`, as `char` is on Android's ARM processors.

use std::collections::HashMap;

use super::{Glyph, Pixels, Refused, SizeMetrics, StrikeSize, Strikes};

/// More bytes of pictures than this: refused. A tiny file can ask for 64 KiB for each glyph.
const MAX_BITMAPS: usize = 1 << 26;
/// The largest picture that is made for a glyph without `BITMAP`
const MAX_EMPTY_PICTURE: usize = 1 << 19;

/// `BDF_Face`
#[derive(Debug)]
pub struct Bdf {
    family: String,
    sizes: [StrikeSize; 1],
    ascent: i32,
    descent: i32,
    /// `bbx.width` of the font
    max_width: u16,
    /// The encoded glyphs, sorted by their codes
    glyphs: Vec<BdfGlyph>,
    /// The pictures of the glyphs, one after the other
    pictures: Vec<u8>,
    /// `glyphs_size`: how many glyphs were allocated, the others are empty
    allocated: usize,
    default_glyph: usize,
}

/// `bdf_glyph_t`
#[derive(Debug, Default)]
struct BdfGlyph {
    encoding: u64,
    dwidth: u16,
    width: u16,
    height: u16,
    x_offset: i16,
    ascent: i16,
    /// `bpr`: bytes of a row of the picture
    row_len: u32,
    /// Where the picture starts in the pictures of the font
    start: u32,
    has_bitmap: bool,
}

/// A property of the two kinds with numbers, or a text
#[derive(Debug)]
enum Value {
    Atom(Vec<u8>),
    Integer(i64),
    Cardinal(u64),
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Atom,
    Integer,
    Cardinal,
}

/// `bdf_properties_`: the built-in properties that are numbers. All others are texts.
fn format_of(name: &[u8]) -> Format {
    match name {
        b"DEFAULT_CHAR" | b"DESTINATION" | b"RELATIVE_SETWIDTH" | b"RELATIVE_WEIGHT"
        | b"RESOLUTION_X" | b"RESOLUTION_Y" | b"WEIGHT" => Format::Cardinal,
        b"AVERAGE_WIDTH"
        | b"AVG_CAPITAL_WIDTH"
        | b"AVG_LOWERCASE_WIDTH"
        | b"CAP_HEIGHT"
        | b"END_SPACE"
        | b"FIGURE_WIDTH"
        | b"FONT_ASCENT"
        | b"FONT_DESCENT"
        | b"ITALIC_ANGLE"
        | b"MAX_SPACE"
        | b"MIN_SPACE"
        | b"NORM_SPACE"
        | b"PIXEL_SIZE"
        | b"POINT_SIZE"
        | b"QUAD_WIDTH"
        | b"RAW_ASCENT"
        | b"RAW_AVERAGE_WIDTH"
        | b"RAW_AVG_CAPITAL_WIDTH"
        | b"RAW_AVG_LOWERCASE_WIDTH"
        | b"RAW_CAP_HEIGHT"
        | b"RAW_DESCENT"
        | b"RAW_END_SPACE"
        | b"RAW_FIGURE_WIDTH"
        | b"RAW_MAX_SPACE"
        | b"RAW_MIN_SPACE"
        | b"RAW_NORM_SPACE"
        | b"RAW_PIXEL_SIZE"
        | b"RAW_POINT_SIZE"
        | b"RAW_PIXELSIZE"
        | b"RAW_POINTSIZE"
        | b"RAW_QUAD_WIDTH"
        | b"RAW_SMALL_CAP_SIZE"
        | b"RAW_STRIKEOUT_ASCENT"
        | b"RAW_STRIKEOUT_DESCENT"
        | b"RAW_SUBSCRIPT_SIZE"
        | b"RAW_SUBSCRIPT_X"
        | b"RAW_SUBSCRIPT_Y"
        | b"RAW_SUPERSCRIPT_SIZE"
        | b"RAW_SUPERSCRIPT_X"
        | b"RAW_SUPERSCRIPT_Y"
        | b"RAW_UNDERLINE_POSITION"
        | b"RAW_UNDERLINE_THICKNESS"
        | b"RAW_X_HEIGHT"
        | b"RESOLUTION"
        | b"SMALL_CAP_SIZE"
        | b"STRIKEOUT_ASCENT"
        | b"STRIKEOUT_DESCENT"
        | b"SUBSCRIPT_SIZE"
        | b"SUBSCRIPT_X"
        | b"SUBSCRIPT_Y"
        | b"SUPERSCRIPT_SIZE"
        | b"SUPERSCRIPT_X"
        | b"SUPERSCRIPT_Y"
        | b"UNDERLINE_POSITION"
        | b"UNDERLINE_THICKNESS"
        | b"X_HEIGHT"
        | b"_MULE_BASELINE_OFFSET"
        | b"_MULE_RELATIVE_COMPOSE" => Format::Integer,
        _ => Format::Atom,
    }
}

/// `bdf_strtok_` with a space: what follows the first word
fn next_word(line: &[u8]) -> &[u8] {
    let end = line.iter().position(|&b| b == b' ').unwrap_or(line.len());
    let rest = &line[end..];
    let start = rest.iter().position(|&b| b != b' ').unwrap_or(rest.len());
    &rest[start..]
}

/// The digits at the start of `text`, up to the limit at which they stop counting
fn number(text: &[u8], max: u64) -> u64 {
    let mut value = 0;
    for &b in text.iter().take_while(|b| b.is_ascii_digit()) {
        if value >= (max - 9) / 10 {
            return max;
        }
        value = value * 10 + u64::from(b - b'0');
    }
    value
}

/// `bdf_atol_`, `bdf_atos_`: with a minus sign
fn signed(text: &[u8], max: i64) -> i64 {
    match text.strip_prefix(b"-") {
        Some(rest) => -(number(rest, max as u64) as i64),
        None => number(text, max as u64) as i64,
    }
}

fn atoul(text: &[u8]) -> u64 {
    number(text, u64::MAX)
}

fn atol(text: &[u8]) -> i64 {
    signed(text, i64::MAX)
}

fn atous(text: &[u8]) -> u16 {
    number(text, u64::from(u16::MAX)) as u16
}

fn atos(text: &[u8]) -> i16 {
    signed(text, i64::from(i16::MAX)) as i16
}

/// `bdf_is_atom_`: name and value of a line of the properties that is a text
fn split_atom(line: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut s = line.to_vec();
    s.push(0);
    let mut end = line.len();
    let name_end = s.iter().position(|&b| b == b' ' || b == 0).unwrap_or(end);
    s[name_end] = 0;

    // Spaces around the value and one pair of quotes are dropped
    let mut start = name_end;
    if start < end {
        start += 1;
        while s[start] == b' ' {
            start += 1;
        }
    }
    if s[start] == b'"' {
        start += 1;
    }
    if start < end {
        loop {
            s[end] = 0;
            end -= 1;
            if s[end] != b' ' {
                break;
            }
        }
    }
    if s[end] == b'"' {
        s[end] = 0;
    }
    let value = s.get(start..).unwrap_or(&[]);
    let value = value.split(|&b| b == 0).next().unwrap_or(&[]);
    (line[..name_end].to_vec(), value.to_vec())
}

/// The bits of `bdf_parse_t_::flags`
const START: u32 = 1;
const FONT_NAME: u32 = 2;
const SIZE: u32 = 4;
const FONT_BBX: u32 = 8;
const PROPS: u32 = 0x10;
const GLYPHS: u32 = 0x20;
const GLYPH: u32 = 0x40;
const ENCODING: u32 = 0x80;
const SWIDTH: u32 = 0x100;
const DWIDTH: u32 = 0x200;
const BBX: u32 = 0x400;
const BITMAP: u32 = 0x800;
const GLYPH_BITS: u32 = GLYPH | ENCODING | SWIDTH | DWIDTH | BBX | BITMAP;

/// Which function reads the next line
#[derive(Clone, Copy)]
enum State {
    Start,
    Properties,
    Glyphs,
    Bitmap,
    End,
}

/// `bdf_parse_t_` with the parts of `bdf_font_t` that it fills
struct Parser {
    state: State,
    flags: u32,
    file_len: u64,

    count: u64,
    row: u32,
    min_left: i16,
    max_right: i16,
    max_ascent: i16,
    max_descent: i16,
    glyph_code: i64,

    bbx_width: u16,
    bbx_ascent: i16,
    bbx_descent: i16,
    point_size: u64,
    resolution_x: u64,
    resolution_y: u64,
    bits_per_pixel: u16,
    properties: HashMap<Vec<u8>, Value>,

    glyphs: Vec<BdfGlyph>,
    allocated: usize,
    /// Glyphs without a code are never shown: only the last one is kept while it is read
    unencoded: BdfGlyph,
    unencoded_used: u64,
    current_is_unencoded: bool,
    pictures: Vec<u8>,
}

type Parsed = Result<(), Refused>;

impl Parser {
    fn new(file_len: u64) -> Parser {
        Parser {
            state: State::Start,
            flags: 0,
            file_len,
            count: 0,
            row: 0,
            min_left: i16::MAX,
            max_right: 0,
            max_ascent: 0,
            max_descent: 0,
            glyph_code: 0,
            bbx_width: 0,
            bbx_ascent: 0,
            bbx_descent: 0,
            point_size: 0,
            resolution_x: 0,
            resolution_y: 0,
            bits_per_pixel: 0,
            properties: HashMap::new(),
            glyphs: Vec::new(),
            allocated: 0,
            unencoded: BdfGlyph::default(),
            unencoded_used: 0,
            current_is_unencoded: false,
            pictures: Vec::new(),
        }
    }

    fn line(&mut self, line: &[u8]) -> Parsed {
        match self.state {
            State::Start => self.start(line),
            State::Properties => {
                self.property(line);
                Ok(())
            }
            State::Glyphs => self.glyph_line(line),
            State::Bitmap => self.bitmap_line(line),
            // Everything after `ENDFONT` is ignored
            State::End => Ok(()),
        }
    }

    /// `bdf_parse_start_`: the header
    fn start(&mut self, line: &[u8]) -> Parsed {
        if self.flags & START == 0 {
            if !line.starts_with(b"STARTFONT") {
                return Err(Refused::UnknownFormat);
            }
            self.flags |= START;
            return Ok(());
        }
        if line.starts_with(b"COMMENT") {
        } else if self.flags & PROPS == 0 && line.starts_with(b"STARTPROPERTIES ") {
            // The file needs at least 4 bytes for each property
            if atoul(next_word(line)).max(2) > self.file_len / 4 {
                return Err(Refused::Broken);
            }
            self.flags |= PROPS;
            self.state = State::Properties;
        } else if line.starts_with(b"FONTBOUNDINGBOX ") {
            let width = next_word(line);
            let height = next_word(width);
            let x = next_word(height);
            let y = next_word(x);
            self.bbx_width = atous(width);
            self.bbx_ascent = atous(height).wrapping_add(atos(y) as u16) as i16;
            self.bbx_descent = atos(y).wrapping_neg();
            self.flags |= FONT_BBX;
        } else if line.starts_with(b"FONT ") {
            // The name only decides `FT_FACE_FLAG_FIXED_WIDTH`, which nobody asks for
            self.flags |= FONT_NAME;
        } else if line.starts_with(b"SIZE ") {
            let point_size = next_word(line);
            let resolution_x = next_word(point_size);
            let resolution_y = next_word(resolution_x);
            let bits = next_word(resolution_y);
            self.point_size = atoul(point_size);
            self.resolution_x = atoul(resolution_x);
            self.resolution_y = atoul(resolution_y);
            self.bits_per_pixel = match atous(bits) {
                _ if bits.is_empty() => 1,
                5.. => 8,
                3.. => 4,
                2 => 2,
                _ => 1,
            };
            self.flags |= SIZE;
        } else if line.starts_with(b"CHARS ") {
            let needed = FONT_NAME | SIZE | FONT_BBX;
            if self.flags & needed != needed {
                return Err(Refused::Broken);
            }
            // The file needs at least 20 bytes for each glyph
            self.count = atoul(next_word(line)).min(self.file_len / 20);
            if self.count >= 0x11_0000 {
                return Err(Refused::Broken);
            }
            self.allocated = match self.count {
                0 => 64,
                n => n as usize,
            };
            self.flags |= GLYPHS;
            self.state = State::Glyphs;
        } else {
            return Err(Refused::Broken);
        }
        Ok(())
    }

    /// `bdf_parse_properties_`, `bdf_add_property_`
    fn property(&mut self, line: &[u8]) {
        if line.starts_with(b"COMMENT") {
            return;
        }
        if line.starts_with(b"ENDPROPERTIES") {
            self.state = State::Start;
            return;
        }
        if line.starts_with(b"_XFREE86_GLYPH_RANGES") {
            return;
        }
        let end = line.iter().position(|&b| b == b' ').unwrap_or(line.len());
        let format = format_of(&line[..end]);
        let (name, value) = match format {
            Format::Atom => split_atom(line),
            _ => (line[..end].to_vec(), next_word(line).to_vec()),
        };
        let value = match format {
            Format::Atom => Value::Atom(value),
            Format::Integer => Value::Integer(atol(&value)),
            Format::Cardinal => Value::Cardinal(atoul(&value)),
        };
        self.properties.insert(name, value);
    }

    /// The glyph that the last `ENCODING` started
    fn current(&mut self) -> &mut BdfGlyph {
        match self.glyphs.last_mut() {
            Some(glyph) if !self.current_is_unencoded => glyph,
            _ => &mut self.unencoded,
        }
    }

    /// `bdf_parse_glyphs_`
    fn glyph_line(&mut self, line: &[u8]) -> Parsed {
        if line.starts_with(b"COMMENT") {
        } else if line.starts_with(b"ENDFONT") {
            if self.flags & GLYPH_BITS != 0 {
                return Err(Refused::Broken);
            }
            // `qsort`; glyphs with the same code stay in their order, as with glibc
            self.glyphs.sort_by_key(|g| g.encoding);
            self.flags &= !START;
            self.state = State::End;
        } else if line.starts_with(b"ENDCHAR") {
            self.glyph_code = 0;
            self.flags &= !GLYPH_BITS;
        } else if line.starts_with(b"STARTCHAR ") {
            if self.flags & GLYPH_BITS != 0 {
                return Err(Refused::Broken);
            }
            self.flags |= GLYPH;
        } else if line.starts_with(b"ENCODING ") {
            if self.flags & GLYPH == 0 {
                return Err(Refused::Broken);
            }
            let first = next_word(line);
            self.glyph_code = atol(first).max(-1);
            // The form `ENCODING -1 n`
            let second = next_word(first);
            if self.glyph_code == -1 && !second.is_empty() {
                self.glyph_code = atol(second);
            }
            if !(-1..0x11_0000).contains(&self.glyph_code) {
                self.glyph_code = -1;
            }
            self.current_is_unencoded = self.glyph_code < 0;
            if self.glyph_code >= 0 {
                if self.glyphs.len() == self.allocated {
                    self.allocated += 64;
                }
                self.glyphs.push(BdfGlyph {
                    encoding: self.glyph_code as u64,
                    ..BdfGlyph::default()
                });
            } else {
                self.unencoded = BdfGlyph::default();
                self.unencoded_used += 1;
            }
            self.flags |= ENCODING;
        } else if self.flags & ENCODING == 0 {
            return Err(Refused::Broken);
        } else if line.starts_with(b"SWIDTH ") {
            self.flags |= SWIDTH;
        } else if line.starts_with(b"DWIDTH ") {
            self.current().dwidth = atous(next_word(line));
            self.flags |= DWIDTH;
        } else if self.flags & BITMAP != 0 {
        } else if line.starts_with(b"BBX ") {
            self.bounding_box(line);
        } else if line.starts_with(b"BITMAP") {
            if self.flags & BBX == 0 {
                return Err(Refused::Broken);
            }
            let bits = u32::from(self.bits_per_pixel);
            let start = self.pictures.len();
            let is_kept = !self.current_is_unencoded;
            let glyph = self.current();
            glyph.row_len = (u32::from(glyph.width) * bits + 7) >> 3;
            let len = u64::from(glyph.row_len) * u64::from(glyph.height);
            if glyph.row_len > 0xFFFF || len > 0xFFFF {
                return Err(Refused::Broken);
            }
            if len != 0 {
                if is_kept {
                    glyph.start = start as u32;
                    glyph.has_bitmap = true;
                    if start + len as usize > MAX_BITMAPS {
                        return Err(Refused::Broken);
                    }
                    self.pictures.resize(start + len as usize, 0);
                }
                self.row = 0;
                self.flags |= BITMAP;
                self.state = State::Bitmap;
            }
        } else {
            return Err(Refused::Broken);
        }
        Ok(())
    }

    /// The line `BBX`
    fn bounding_box(&mut self, line: &[u8]) {
        let width = next_word(line);
        let height = next_word(width);
        let x = next_word(height);
        let y = next_word(x);
        let (width, height) = (atous(width), atous(height));
        let (x, y) = (atos(x), atos(y));
        let ascent = height.wrapping_add(y as u16) as i16;
        let has_dwidth = self.flags & DWIDTH != 0;

        let glyph = self.current();
        glyph.width = width;
        glyph.height = height;
        glyph.x_offset = x;
        glyph.ascent = ascent;
        if !has_dwidth {
            glyph.dwidth = width;
        }

        self.max_ascent = self.max_ascent.max(ascent);
        self.max_descent = self.max_descent.max(y.wrapping_neg());
        self.max_right = self.max_right.max(width.wrapping_add(x as u16) as i16);
        self.min_left = self.min_left.min(x);
        self.flags |= BBX;
    }

    /// `bdf_parse_bitmap_`: a row in hexadecimal digits, not checked
    fn bitmap_line(&mut self, line: &[u8]) -> Parsed {
        let row = self.row as usize;
        let is_kept = !self.current_is_unencoded;
        let glyph = self.current();
        let (row_len, height) = (glyph.row_len as usize, u32::from(glyph.height));
        let start = glyph.start as usize + row * row_len;
        if is_kept && let Some(bytes) = self.pictures.get_mut(start..start + row_len) {
            let digit = |b: u8| b.wrapping_add((b >> 6 & 1) * 9) & 0x0F;
            for (byte, digits) in bytes.iter_mut().zip(line.chunks(2)) {
                *byte = match *digits {
                    [high, low] => digit(high) << 4 | digit(low),
                    _ => digit(digits[0]) << 4,
                };
            }
        }
        self.row += 1;
        if self.row >= height {
            self.state = State::Glyphs;
        }
        Ok(())
    }

    /// `bdf_readstream_`: the lines of the file, through a buffer whose size decides which lines
    /// are too long. Control characters end lines; a last line without one is not read.
    fn read(&mut self, data: &[u8]) -> Parsed {
        let mut buffer_len = 1024;
        // Where the buffer starts in the file, and how much of it is filled
        let mut base = 0;
        let mut avail = data.len().min(buffer_len);
        let mut new_bytes = avail;
        let mut start = 0;
        while new_bytes != 0 {
            let buffer = &data[base..base + avail];
            while start < avail && buffer[start] < b' ' {
                start += 1;
            }
            let rest = buffer.get(start + 1..).unwrap_or(&[]);
            let end = match rest.iter().position(|&b| b < b' ') {
                Some(i) => start + 1 + i,
                None => avail.max(start + 1),
            };
            if end >= avail {
                let cursor = if start == 0 {
                    if buffer_len >= 65536 {
                        return Err(Refused::Broken);
                    }
                    buffer_len *= 4;
                    avail
                } else {
                    base += start;
                    let rest = avail - start;
                    start = 0;
                    rest
                };
                new_bytes = (data.len() - (base + cursor)).min(buffer_len - cursor);
                avail = cursor + new_bytes;
                continue;
            }
            if buffer[start] != b'#' {
                self.line(&buffer[start..end])?;
            }
            start = end + 1;
        }
        Ok(())
    }

    fn integer(&self, name: &str) -> Option<i64> {
        match self.properties.get(name.as_bytes())? {
            Value::Integer(v) => Some(*v),
            // The same bits, read as `long`
            Value::Cardinal(v) => Some(*v as i64),
            Value::Atom(_) => None,
        }
    }

    /// The end of `bdf_load_font` and `BDF_Face_Init`
    fn finish(mut self) -> Result<Bdf, Refused> {
        // A file that ended before `ENDFONT`, or had no line at all
        if self.flags & START != 0 || self.flags & GLYPHS == 0 {
            return Err(Refused::Broken);
        }
        // `BDF_CORRECT_METRICS`: the box of the glyphs counts, not `FONTBOUNDINGBOX`
        if !self.glyphs.is_empty() || self.unencoded_used > 0 {
            self.bbx_width = self.max_right.wrapping_sub(self.min_left) as u16;
            self.bbx_ascent = self.max_ascent;
            self.bbx_descent = self.max_descent;
        }

        let clamp = |v: i64| v.clamp(0, 0x7FFF);
        let ascent = self.integer("FONT_ASCENT");
        let ascent = clamp(ascent.unwrap_or(i64::from(self.bbx_ascent))) as i32;
        let descent = self.integer("FONT_DESCENT");
        let descent = clamp(descent.unwrap_or(i64::from(self.bbx_descent))) as i32;

        let size = self.strike_size((ascent + descent) as i16);

        let default_char = match self.properties.get(b"DEFAULT_CHAR".as_slice()) {
            Some(Value::Cardinal(v)) => *v,
            _ => u64::MAX,
        };
        // The last allocated glyph with this code; the empty ones have the code 0
        let default_glyph = if default_char == 0 && self.allocated > self.glyphs.len() {
            self.allocated - 1
        } else {
            let found = self.glyphs.iter().rposition(|g| g.encoding == default_char);
            found.unwrap_or(0)
        };

        let family = match self.properties.get(b"FAMILY_NAME".as_slice()) {
            Some(Value::Atom(name)) => String::from_utf8_lossy(name).into_owned(),
            // No name: a null pointer, which the player would crash on
            _ => String::new(),
        };

        Ok(Bdf {
            family,
            sizes: [size],
            ascent,
            descent,
            max_width: self.bbx_width,
            glyphs: self.glyphs,
            pictures: self.pictures,
            allocated: self.allocated,
            default_glyph,
        })
    }

    /// The entry of `available_sizes`. `height` is `FONT_ASCENT + FONT_DESCENT` as `FT_Short`.
    fn strike_size(&self, height: i16) -> StrikeSize {
        // `FT_Open_Face` takes negative heights as positive ones, and gives up on -32768
        if height == i16::MIN {
            return StrikeSize::default();
        }
        // `FT_MulDiv` with a positive divisor
        let mul_div = |a: i64, b: i64, c: i64| {
            let q = (a.abs() * b.abs() + c / 2) / c;
            if (a < 0) != (b < 0) { -q } else { q }
        };

        let mut y_ppem = match self.integer("PIXEL_SIZE") {
            Some(v) if !(-0x7FFF..=0x7FFF).contains(&v) => 0x7FFF << 6,
            Some(v) => v.abs() << 6,
            None => 0,
        };
        if y_ppem == 0 {
            // The nominal size, from the point size or else the width
            let size = match self.integer("POINT_SIZE") {
                Some(v) if !(-0x504C2..=0x504C2).contains(&v) => 0x7FFF,
                Some(v) => mul_div(v.abs(), 64 * 7200, 72270),
                None if self.point_size > 0x7FFF => 0x7FFF,
                None if self.point_size != 0 => (self.point_size as i64) << 6,
                None => i64::from(self.average_width(height)) * 64,
            };
            y_ppem = size;
            let resolution = match self.integer("RESOLUTION_Y") {
                Some(v) => v,
                None => self.resolution_y as i64,
            };
            let resolution = match resolution {
                v if !(-0x7FFF..=0x7FFF).contains(&v) => 0x7FFF,
                v => v.abs(),
            };
            if resolution != 0 {
                y_ppem = mul_div(y_ppem, resolution, 72);
            }
        }
        StrikeSize {
            height: i32::from(height).abs(),
            y_ppem: y_ppem.abs() as i32,
        }
    }

    /// `available_sizes->width`, as `FT_Short`
    fn average_width(&self, height: i16) -> i16 {
        match self.integer("AVERAGE_WIDTH") {
            Some(v) if !(-(0x7FFF * 10 - 5)..=0x7FFF * 10 - 5).contains(&v) => 0x7FFF,
            Some(v) => (((v + 5) / 10) as i16).wrapping_abs(),
            None => ((i32::from(height) * 2 + 1) / 3) as i16,
        }
    }
}

/// `BDF_Face_Init`. A file has only one face, number 0.
pub fn open(data: &[u8], index: u32) -> Result<Bdf, Refused> {
    let mut parser = Parser::new(data.len() as u64);
    parser.read(data)?;
    let font = parser.finish()?;
    if index & 0xFFFF != 0 {
        return Err(Refused::Broken);
    }
    Ok(font)
}

impl Strikes for Bdf {
    fn format(&self) -> &'static str {
        "BDF"
    }

    fn faces(&self) -> u32 {
        1
    }

    fn family_name(&self) -> &str {
        &self.family
    }

    fn sizes(&self) -> &[StrikeSize] {
        &self.sizes
    }

    /// `BDF_Size_Select`
    fn select(&mut self, size: usize) -> Option<SizeMetrics> {
        (size == 0).then(|| SizeMetrics {
            ascender: self.ascent * 64,
            descender: -self.descent * 64,
            height: self.sizes[0].height * 64,
            max_advance: i32::from(self.max_width) * 64,
        })
    }

    /// `bdf_cmap_char_index`: the only character map. FreeType calls it Unicode or not by the
    /// font's `CHARSET_REGISTRY`; the player takes it in both cases.
    fn glyph_index(&self, code: u32) -> u32 {
        let code = u64::from(code);
        let (mut min, mut max) = (0, self.glyphs.len() as u64);
        let mut mid = (min + max) >> 1;
        while min < max {
            let at = self.glyphs[mid as usize].encoding;
            if code == at {
                // Glyph numbers have only 16 bits here
                let index = u32::from((mid as u16).wrapping_add(1));
                return if index as usize <= self.allocated {
                    index
                } else {
                    0
                };
            }
            if code < at {
                max = mid;
            } else {
                min = mid + 1;
            }
            // A good guess in a block without gaps
            mid = mid.wrapping_add(code.wrapping_sub(at));
            if mid >= max || mid < min {
                mid = (min + max) >> 1;
            }
        }
        0
    }

    /// `BDF_Glyph_Load`
    fn glyph(&self, index: u32) -> Option<Glyph> {
        let index = index as usize;
        if index > self.allocated {
            return None;
        }
        let empty = BdfGlyph::default();
        let index = match index {
            0 => self.default_glyph,
            i => i - 1,
        };
        let g = self.glyphs.get(index).unwrap_or(&empty);

        let (mut width, mut height) = (usize::from(g.width), usize::from(g.height));
        // Without `BITMAP` there is no picture to read (the player would crash): left blank
        if !g.has_bitmap && width * height > MAX_EMPTY_PICTURE {
            (width, height) = (0, 0);
        }
        let mut mask = vec![0; width * height];
        if g.has_bitmap && width != 0 {
            let row_len = g.row_len as usize;
            let bitmap = &self.pictures[g.start as usize..][..row_len * height];
            // With more than one bit for each pixel, the player still reads the rows as bits
            for (row, bits) in mask
                .chunks_exact_mut(width)
                .zip(bitmap.chunks_exact(row_len))
            {
                for (pixels, &bits) in row.chunks_mut(8).zip(bits) {
                    for (bit, pixel) in pixels.iter_mut().enumerate() {
                        *pixel = 0u8.wrapping_sub((bits >> (7 - bit)) & 1);
                    }
                }
            }
        }
        Some(Glyph {
            width: width as i32,
            height: height as i32,
            pixels: Pixels::Mask(mask),
            left: i32::from(g.x_offset),
            top: i32::from(g.ascent),
            advance: (i32::from(g.dwidth) * 64, 0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT: &str = "STARTFONT 2.1\n\
        FONT -x-Test\n\
        SIZE 8 75 75\n\
        FONTBOUNDINGBOX 8 8 0 -2\n\
        STARTPROPERTIES 3\n\
        FAMILY_NAME \"Test Font\"  \n\
        DEFAULT_CHAR 66\n\
        PIXEL_SIZE 8\n\
        ENDPROPERTIES\n\
        CHARS 3\n\
        STARTCHAR b\nENCODING 66\nDWIDTH 9 0\nBBX 9 2 1 -1\nBITMAP\nFF80\n8g\nENDCHAR\n\
        STARTCHAR a\nENCODING 65\nBBX 3 2 -1 0\nBITMAP\nA0\n40\nENDCHAR\n\
        STARTCHAR none\nENCODING -1\nDWIDTH 5 0\nBBX 4 7 0 3\nBITMAP\n\
        00\n00\n00\n00\n00\n00\n00\nENDCHAR\n\
        ENDFONT\n";

    fn mask(glyph: &Glyph) -> String {
        let Pixels::Mask(mask) = &glyph.pixels else {
            panic!("not a mask")
        };
        mask.iter()
            .map(|&p| if p == 255 { '#' } else { '.' })
            .collect()
    }

    #[test]
    fn a_font() {
        let mut font = open(FONT.as_bytes(), 0).unwrap();
        assert_eq!(font.faces(), 1);
        assert_eq!(font.family_name(), "Test Font");
        assert_eq!(
            font.sizes(),
            [StrikeSize {
                height: 11,
                y_ppem: 512
            }]
        );
        // Without `FONT_ASCENT` the glyphs count, also the one without a code
        assert_eq!(
            font.select(0),
            Some(SizeMetrics {
                ascender: 640,
                descender: -64,
                height: 704,
                max_advance: 704
            })
        );
        let codes = [64, 65, 66, 67].map(|c| font.glyph_index(c));
        assert_eq!(codes, [0, 1, 2, 0]);

        // Without `DWIDTH` the width of the picture is used
        let a = font.glyph(1).unwrap();
        assert_eq!((a.width, a.height, a.left, a.top), (3, 2, -1, 2));
        assert_eq!(a.advance, (192, 0));
        assert_eq!(mask(&a), "#.#.#.");
        // A letter that is no digit, and a missing digit
        let b = font.glyph(2).unwrap();
        assert_eq!((b.left, b.top, b.advance), (1, 1, (576, 0)));
        assert_eq!(mask(&b), "##########........");
        assert_eq!(font.glyph(0), Some(b));
        assert_eq!(font.glyph(4), None);
    }

    #[test]
    fn other_files_are_refused() {
        let refusal = |data: &str| open(data.as_bytes(), 0).unwrap_err();
        assert_eq!(refusal(""), Refused::Broken);
        assert_eq!(refusal("MZ\n"), Refused::UnknownFormat);
        assert_eq!(refusal(&FONT.replace("ENDFONT", "")), Refused::Broken);
        assert_eq!(
            refusal(&FONT.replace("SIZE 8 75 75\n", "")),
            Refused::Broken
        );
        let long = format!("COMMENT {}\nCHARS", "x".repeat(70_000));
        assert_eq!(refusal(&FONT.replace("CHARS", &long)), Refused::Broken);
        assert_eq!(open(FONT.as_bytes(), 1).unwrap_err(), Refused::Broken);
    }
}
