//! Encodings, text normalisation and INI files. The cases come line by line on stdin,
//! see `reference/host/text.cpp` for their form.

use std::io::{self, BufWriter, Read, Write};
use std::rc::Rc;

use super::{Failure, Outcome};
use crate::engine::font::{Font, FontAssets};
use crate::engine::text_draw::{self, Align};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::gfx::rect::Rect;
use crate::lcf::Database;
use crate::text::{self, Encoding, Ini, detect};

pub fn run(args: &[String]) -> Outcome {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["decode", name] => {
            let encoding = encoding(name)?;
            each_line(|line, out| write_hex(out, encoding.decode(&from_hex(line)?).as_bytes()))
        }
        ["encode", name] => {
            let encoding = encoding(name)?;
            each_line(|line, out| write_hex(out, &encoding.encode(&text_from_hex(line)?)))
        }
        ["normalize"] => {
            each_line(|line, out| write_hex(out, text::normalize(&text_from_hex(line)?).as_bytes()))
        }
        ["draw"] => draw_texts(Vec::new()),
        ["draw", file] => draw_texts(std::fs::read(file)?),
        ["characters"] => each_line(|line, out| {
            let mut text = text::read_utf8(&from_hex(line)?);
            text.retain(|character| character != '\0');
            write_hex(out, text.as_bytes())
        }),
        ["lines"] => each_line(|line, out| {
            let data = from_hex(line)?;
            let mut rest = data.as_slice();
            while let Some(line) = text::read_line(&mut rest) {
                write_hex(out, line)?;
            }
            Ok(writeln!(out, "end")?)
        }),
        ["placeholders"] => each_line(placeholders),
        ["detect"] => each_line(|line, out| {
            let bytes = from_hex(line)?;
            for (name, confidence) in detect::detect_all(&bytes) {
                write!(out, "{name}={confidence} ")?;
            }
            Ok(writeln!(
                out,
                "> {}",
                detect::detect_encodings(&bytes).join(" ")
            )?)
        }),
        ["detect-database"] => each_line(|line, out| {
            let db = Database::read(&from_hex(line)?, Encoding::BYTES);
            let db = db.map_err(|error| refused(&error.to_string()))?;
            let names = detect::detect_database_encodings(&db);
            Ok(writeln!(out, "{}", names.join(" "))?)
        }),
        ["ini", file] => {
            let ini = Ini::parse(&std::fs::read(file)?);
            each_line(|line, out| query(&ini, line, out))
        }
        ["encoding", file] => {
            let ini = Ini::parse(&std::fs::read(file)?);
            let name = ini.encoding();
            println!("{}", name.as_deref().unwrap_or_default());
            let used = name.as_deref().unwrap_or("1252");
            let title = Encoding::for_name(used).map_or(Some(String::new()), |e| ini.game_title(e));
            println!("{}", title.as_deref().unwrap_or("EasyRPG Player"));
            Ok(())
        }
        _ => Err(Failure::Usage(
            "usage: headless text decode|encode ENC\n       \
             headless text normalize|characters|lines|placeholders\n       \
             headless text detect|detect-database\n       \
             headless text ini|encoding FILE\n       \
             headless text draw [EXFONT]"
                .to_owned(),
        )),
    }
}

/// The pictures and the font that `draw` works with
#[derive(Default)]
struct Canvas {
    assets: Rc<FontAssets>,
    dest: Option<Bitmap>,
    system: Option<Bitmap>,
    font: Option<Font>,
}

fn draw_texts(exfont: Vec<u8>) -> Outcome {
    let mut canvas = Canvas {
        assets: Rc::new(FontAssets::new(exfont)),
        ..Canvas::default()
    };
    each_line(move |line, out| canvas.command(line, out))
}

/// Pixels that both programs make from the same numbers
fn picture(width: i32, height: i32, transparent: bool, seed: u32) -> Option<Bitmap> {
    let mut bitmap = Bitmap::new(width, height, transparent)?;
    let mut pixels = bitmap.pixels_mut().iter_mut();
    for y in 0..height as u32 {
        for x in 0..width as u32 {
            let mut h = seed.wrapping_mul(2_654_435_761)
                ^ x.wrapping_mul(73_856_093)
                ^ y.wrapping_mul(19_349_663);
            h ^= h >> 13;
            h = h.wrapping_mul(0x5bd1_e995);
            h ^= h >> 15;
            let alpha = match (h >> 24) % 8 {
                0 => 0,
                1 => 128,
                _ => 255,
            };
            let part = |shift: u32| (h >> shift & 255).min(alpha);
            *pixels.next()? = alpha << 24 | part(0) << 16 | part(8) << 8 | part(16);
        }
    }
    Some(bitmap)
}

/// FNV-1a, going on from `hash`
fn add_to_hash(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn hash_pixels(hash: u64, bitmap: &Bitmap) -> u64 {
    let pixels = bitmap.pixels().iter();
    pixels.fold(hash, |hash, pixel| add_to_hash(hash, &pixel.to_le_bytes()))
}

const HASH_START: u64 = 0xcbf2_9ce4_8422_2325;

impl Canvas {
    fn command(&mut self, line: &str, out: &mut dyn Write) -> Result<(), Failure> {
        let mut words = line.split(' ');
        let command = words.next().unwrap_or_default();
        let bad = || refused("bad line");
        let mut word = || words.next().ok_or_else(bad);
        macro_rules! number {
            () => {
                word()?.parse::<i32>().map_err(|_| bad())?
            };
        }
        macro_rules! color {
            () => {
                Color::new(
                    number!() as u8,
                    number!() as u8,
                    number!() as u8,
                    number!() as u8,
                )
            };
        }
        macro_rules! text {
            () => {
                match word()? {
                    "-" => String::new(),
                    hex => text_from_hex(hex)?,
                }
            };
        }
        match command {
            "dest" | "system" => {
                let (width, height) = (number!(), number!());
                let (transparent, seed) = (number!() != 0, number!() as u32);
                let bitmap = picture(width, height, transparent, seed).ok_or_else(bad)?;
                if command == "dest" {
                    self.dest = Some(bitmap);
                } else {
                    self.system = Some(bitmap);
                }
                return Ok(());
            }
            "font" => {
                let encoding = encoding(word()?)?;
                let font = Font::new(encoding, number!() != 0);
                self.font = Some(font.with_assets(self.assets.clone()));
                return Ok(());
            }
            _ => {}
        }
        let (Some(dest), Some(system), Some(font)) = (&mut self.dest, &self.system, &self.font)
        else {
            return Err(bad());
        };
        let (width, height) = match command {
            "glyph" => {
                let (x, y, color) = (number!(), number!(), number!());
                let (glyph, is_exfont) = (number!() as u32, number!() != 0);
                let advance =
                    text_draw::draw_glyph(dest, x, y, font, system, color, glyph, is_exfont);
                (advance, 0)
            }
            "glyphc" => {
                let (x, y, color) = (number!(), number!(), color!());
                let (glyph, is_exfont) = (number!() as u32, number!() != 0);
                let advance =
                    text_draw::draw_glyph_color(dest, x, y, font, color, glyph, is_exfont);
                (advance, 0)
            }
            "text" => {
                let (x, y, color) = (number!(), number!(), number!());
                let align = align(number!());
                text_draw::draw(dest, x, y, font, system, color, &text!(), align)
            }
            "bench" => {
                let (count, x, y, color) = (number!(), number!(), number!(), number!());
                let text = text!();
                let mut size = (0, 0);
                for _ in 0..count {
                    size = text_draw::draw(dest, x, y, font, system, color, &text, Align::Left);
                }
                size
            }
            "textc" => {
                let (x, y, color) = (number!(), number!(), color!());
                text_draw::draw_color(dest, x, y, font, color, &text!())
            }
            "rectc" => {
                let rect = Rect::new(number!(), number!(), number!(), number!());
                let (color, align) = (color!(), align(number!()));
                text_draw::draw_color_in(dest, &rect, font, color, &text!(), align)
            }
            "size" => {
                let size = text_draw::size(font, &text!());
                return Ok(writeln!(out, "{} {}", size.width, size.height)?);
            }
            "glyphsize" => {
                let size = text_draw::glyph_size(font, number!() as u32, number!() != 0);
                return Ok(writeln!(out, "{} {}", size.width, size.height)?);
            }
            "wrap" => {
                let limit = number!();
                let mut parts = Vec::new();
                let count = text_draw::word_wrap(font, &text!(), limit, |part| {
                    part.bytes().for_each(|byte| {
                        parts.extend(format!("{byte:02x}").into_bytes());
                    });
                    parts.push(b';');
                });
                out.write_all(&parts)?;
                return Ok(writeln!(out, "{count}")?);
            }
            "chars" => {
                let (first, count, color) = (number!(), number!(), number!());
                let is_exfont = number!() != 0;
                let before = dest.pixels().to_vec();
                let mut hash = HASH_START;
                for index in 0..count {
                    dest.pixels_mut().copy_from_slice(&before);
                    let code = (first + index) as u32;
                    let code = if is_exfont { 0xff_0000 | code } else { code };
                    let advance =
                        text_draw::draw_glyph(dest, 1, 1, font, system, color, code, is_exfont);
                    let size = text_draw::glyph_size(font, code, is_exfont);
                    hash = add_to_hash(hash, &advance.to_le_bytes());
                    hash = add_to_hash(hash, &size.width.to_le_bytes());
                    hash = hash_pixels(hash, dest);
                }
                dest.pixels_mut().copy_from_slice(&before);
                return Ok(writeln!(out, "{hash:016x}")?);
            }
            _ => return Err(bad()),
        };
        let hash = hash_pixels(HASH_START, dest);
        Ok(writeln!(out, "{width} {height} {hash:016x}")?)
    }
}

fn align(number: i32) -> Align {
    match number {
        1 => Align::Center,
        2 => Align::Right,
        _ => Align::Left,
    }
}

fn refused(why: &str) -> Failure {
    Failure::Refused(why.to_owned())
}

fn encoding(name: &str) -> Result<Encoding, Failure> {
    // liblcf leaves texts as they are without a name
    let name = if name.is_empty() { "UTF-8" } else { name };
    Encoding::for_name(name).ok_or_else(|| refused("unknown encoding"))
}

type Output<'a> = BufWriter<io::StdoutLock<'a>>;

fn each_line(mut run: impl FnMut(&str, &mut Output) -> Outcome) -> Outcome {
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let mut out = BufWriter::new(io::stdout().lock());
    for line in input.lines() {
        run(line, &mut out)?;
    }
    Ok(out.flush()?)
}

fn from_hex(hex: &str) -> Result<Vec<u8>, Failure> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let (pairs, rest) = hex.as_bytes().as_chunks::<2>();
    let bytes = pairs
        .iter()
        .map(|&[high, low]| Some((digit(high)? << 4 | digit(low)?) as u8));
    match bytes.collect() {
        Some(bytes) if rest.is_empty() => Ok(bytes),
        _ => Err(refused("a line is not hex")),
    }
}

fn text_from_hex(hex: &str) -> Result<String, Failure> {
    String::from_utf8(from_hex(hex)?).map_err(|_| refused("a line is not UTF-8"))
}

fn write_hex(out: &mut Output, bytes: &[u8]) -> Outcome {
    let digit = |value: u8| b"0123456789abcdef"[usize::from(value)];
    for &byte in bytes {
        out.write_all(&[digit(byte >> 4), digit(byte & 15)])?;
    }
    Ok(out.write_all(b"\n")?)
}

fn placeholders(line: &str, out: &mut Output) -> Outcome {
    let mut fields = line.split('\t');
    let template = text_from_hex(fields.next().unwrap_or_default())?;
    let letters = fields.next().unwrap_or_default().chars();
    let values: Vec<String> = fields.map(text_from_hex).collect::<Result<_, _>>()?;
    let values: Vec<_> = letters.zip(values.iter().map(String::as_str)).collect();
    write_hex(
        out,
        text::replace_placeholders(&template, &values).as_bytes(),
    )
}

fn query(ini: &Ini, line: &str, out: &mut Output) -> Outcome {
    let fields: Vec<&str> = line.split('\t').collect();
    let &[kind, section, name, default] = fields.as_slice() else {
        return Err(refused("a query needs four fields"));
    };
    match kind {
        "get" => {
            let value = ini.get(section, name).unwrap_or(default.as_bytes());
            return write_hex(out, value);
        }
        "string" => {
            let value = ini.get_string(section, name).unwrap_or(default.as_bytes());
            return write_hex(out, value);
        }
        "integer" => {
            let default = default.parse().map_err(|_| refused("not a number"))?;
            let value = ini.get_integer(section, name).unwrap_or(default);
            writeln!(out, "{value}")?;
        }
        "boolean" => {
            let value = ini.get_boolean(section, name).unwrap_or(default == "1");
            writeln!(out, "{}", u8::from(value))?;
        }
        "has" => writeln!(out, "{}", u8::from(ini.get(section, name).is_some()))?,
        "section" => writeln!(out, "{}", u8::from(ini.has_section(section)))?,
        "error" => writeln!(out, "{}", ini.error_line())?,
        _ => return Err(refused("unknown kind of query")),
    }
    Ok(())
}
