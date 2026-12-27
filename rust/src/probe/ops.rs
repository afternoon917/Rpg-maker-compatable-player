//! headless ops: variables, switches, random numbers and picture operations.
//!
//! Every command reads a script from stdin and prints the results. The format is
//! described in `reference/check_ops.py`.

use std::io::Read;
use std::rc::Rc;

use super::{Failure, Outcome, fnv1a};
use crate::engine::output::{self, Level};
use crate::engine::rand::Rand;
use crate::engine::switches::Switches;
use crate::engine::variables::{Op, Variables};
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::blend_mode::BlendMode;
use crate::gfx::color::{Color, Tone};
use crate::gfx::mask::AlphaMask;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use crate::gfx::transform::Effects;

pub fn run(args: &[String]) -> Outcome {
    let run = match args {
        [name] if name == "variables" => variables,
        [name] if name == "switches" => switches,
        [name] if name == "random" => random,
        [name] if name == "blit" => blit,
        _ => {
            let usage = "usage: headless ops variables|switches|random|blit < SCRIPT";
            return Err(Failure::Usage(usage.to_owned()));
        }
    };
    output::set_callback(if args[0] == "blit" {
        // Without what libpng says about small mistakes in images
        |level, message| {
            if level != Level::Debug {
                println!("log {message}");
            }
        }
    } else {
        |_, message| println!("log {message}")
    });
    let mut script = String::new();
    std::io::stdin().read_to_string(&mut script)?;
    run(&script)
}

/// One line of a script: a word followed by words and numbers.
struct Line<'a> {
    words: std::iter::Peekable<std::str::SplitAsciiWhitespace<'a>>,
}

type Parsed<T> = Result<T, Failure>;

fn wrong() -> Failure {
    Failure::Usage("headless ops: wrong line".to_owned())
}

impl<'a> Line<'a> {
    fn word(&mut self) -> Parsed<&'a str> {
        self.words.next().ok_or_else(wrong)
    }

    fn int(&mut self) -> Parsed<i32> {
        self.word()?.parse().map_err(|_| wrong())
    }

    fn double(&mut self) -> Parsed<f64> {
        self.word()?.parse().map_err(|_| wrong())
    }

    fn point(&mut self) -> Parsed<(i32, i32)> {
        Ok((self.int()?, self.int()?))
    }

    fn doubles(&mut self) -> Parsed<(f64, f64)> {
        Ok((self.double()?, self.double()?))
    }

    fn flag(&mut self) -> Parsed<bool> {
        Ok(self.int()? != 0)
    }

    fn ints(&mut self) -> Parsed<Vec<i32>> {
        let mut ints = Vec::new();
        while self.words.peek().is_some() {
            ints.push(self.int()?);
        }
        Ok(ints)
    }

    fn rect(&mut self) -> Parsed<Rect> {
        Ok(Rect::new(
            self.int()?,
            self.int()?,
            self.int()?,
            self.int()?,
        ))
    }

    fn color(&mut self) -> Parsed<Color> {
        let mut part = || self.int().map(|part| part as u8);
        Ok(Color::new(part()?, part()?, part()?, part()?))
    }

    fn opacity(&mut self) -> Parsed<Opacity> {
        Ok(Opacity::split(self.int()?, self.int()?, self.int()?))
    }

    fn tone(&mut self) -> Parsed<Tone> {
        Ok(Tone::new(
            self.int()?,
            self.int()?,
            self.int()?,
            self.int()?,
        ))
    }

    fn flags(&mut self) -> Parsed<Flags> {
        let flags = self.int()?;
        Ok(Flags {
            system: flags & 1 << 1 != 0,
            chipset: flags & 1 << 2 != 0,
            keep_system_background: flags & 1 << 3 != 0,
            read_only: flags & 1 << 16 != 0,
        })
    }

    fn op(&mut self) -> Parsed<Op> {
        Ok(match self.word()? {
            "=" => Op::Set,
            "+" => Op::Add,
            "-" => Op::Sub,
            "*" => Op::Mult,
            "/" => Op::Div,
            "%" => Op::Mod,
            "|" => Op::BitOr,
            "&" => Op::BitAnd,
            "^" => Op::BitXor,
            "<<" => Op::ShiftLeft,
            ">>" => Op::ShiftRight,
            _ => return Err(wrong()),
        })
    }
}

fn each_line(script: &str, mut f: impl FnMut(&str, &mut Line) -> Outcome) -> Outcome {
    for text in script.lines() {
        let mut line = Line {
            words: text.split_ascii_whitespace().peekable(),
        };
        let Some(name) = line.words.next() else {
            continue;
        };
        f(name, &mut line)?;
        if line.words.next().is_some() {
            return Err(wrong());
        }
    }
    Ok(())
}

/// Commands that change the random number generator. Returns whether it was one.
fn random_command(rand: &mut Rand, name: &str, line: &mut Line) -> Parsed<bool> {
    match name {
        "seed" => rand.seed(line.int()?),
        "lock" => rand.lock(line.int()?),
        "unlock" => rand.unlock(),
        _ => return Ok(false),
    }
    Ok(true)
}

fn random(script: &str) -> Outcome {
    let mut rand = Rand::default();
    each_line(script, |name, line| {
        if random_command(&mut rand, name, line)? {
            return Ok(());
        }
        match name {
            "raw" => println!("{}", rand.next_u32()),
            "number" => println!("{}", rand.number(line.int()?, line.int()?)),
            _ => return Err(wrong()),
        }
        Ok(())
    })
}

fn hash_values(values: &[i32]) -> u64 {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    fnv1a(&bytes)
}

/// Refuses some values and writes the same or another variable, which can make the
/// storage grow.
fn variable_hook(variables: &mut Variables, id: i32, value: i32) -> bool {
    println!("hook {id} {value}");
    if id % 5 < 2 {
        let hook = variables.set_write_hook(None);
        let other = if id % 5 == 0 { id + 3 } else { id };
        variables.op(other, Op::Set, value / 2);
        variables.set_write_hook(hook);
    }
    value % 3 != 0
}

fn switch_hook(switches: &mut Switches, id: i32) {
    println!("hook {id}");
    if id % 5 < 2 {
        let hook = switches.set_write_hook(None);
        switches.flip(if id % 5 == 0 { id + 3 } else { id });
        switches.set_write_hook(hook);
    }
}

fn variables(script: &str) -> Outcome {
    let create = |min, max| {
        let refused = || Failure::Refused("headless ops: refused".to_owned());
        Variables::new(min, max).ok_or_else(refused)
    };
    let mut v = create(Variables::MIN_2K3, Variables::MAX_2K3)?;
    let mut rand = Rand::default();
    each_line(script, |name, line| {
        if random_command(&mut rand, name, line)? {
            return Ok(());
        }
        let mut result = 0;
        match name {
            "new" => {
                v = create(line.int()?, line.int()?)?;
                result = v.max_digits() as i32;
            }
            "data" => v.set_data(line.ints()?),
            "limit" => {
                v.set_lower_limit(line.int()? as usize);
                result = v.size_with_limit() as i32;
            }
            "warnings" => v.set_warnings(line.int()?),
            "hook" => {
                let hook = line.flag()?.then(|| Rc::new(variable_hook) as _);
                v.set_write_hook(hook);
            }
            "get" => result = v.get(line.int()?),
            "getindirect" => result = v.get_indirect(line.int()?),
            "valid" => result = v.is_valid(line.int()?) as i32,
            "getrange" => {
                let range = v.range_mut(line.int()?, line.int()?);
                result = hash_values(range) as i32;
            }
            "putrange" => {
                for value in v.range_mut(line.int()?, line.int()?) {
                    result += 1;
                    *value = result;
                }
            }
            "one" => {
                let op = line.op()?;
                result = v.op(line.int()?, op, line.int()?);
            }
            "range" | "variable" | "indirect" | "array" => {
                let op = line.op()?;
                let (first, last, value) = (line.int()?, line.int()?, line.int()?);
                match name {
                    "range" => v.op_range(first, last, op, value),
                    "variable" => v.op_range_variable(first, last, op, value),
                    "indirect" => v.op_range_indirect(first, last, op, value),
                    _ => v.op_array(first, last, op, value),
                }
            }
            "random" => {
                let op = line.op()?;
                let (first, last) = (line.int()?, line.int()?);
                let limits = (line.int()?, line.int()?);
                v.op_range_random(first, last, op, limits, &mut rand);
            }
            "dump" => {
                let values: String = v.data().iter().map(|value| format!("{value} ")).collect();
                println!("{values}");
            }
            _ => {
                let (first, last) = (line.int()?, line.int()?);
                match name {
                    "shuffle" => v.shuffle_range(first, last, &mut rand),
                    "reverse" => v.reverse_range(first, last),
                    "enumerate" => v.enumerate_range(first, last, line.int()?),
                    "sort" => v.sort_range(first, last, line.flag()?),
                    "swap" => v.swap_array(first, last, line.int()?),
                    "deref" => v.deref_array(first, last, line.int()?),
                    "shufflesync" => v.shuffle_sync_range(first, last, line.int()?, &mut rand),
                    "sortsync" => v.sort_sync_range(first, last, line.int()?, line.flag()?),
                    _ => return Err(wrong()),
                }
            }
        }
        let data = v.data();
        println!("{result} {} {:016x}", data.len(), hash_values(data));
        Ok(())
    })
}

fn switches(script: &str) -> Outcome {
    let mut s = Switches::default();
    each_line(script, |name, line| {
        let mut result = 0;
        match name {
            "new" => s = Switches::default(),
            "data" => s.set_data(line.ints()?.iter().map(|&value| value != 0).collect()),
            "limit" => {
                s.set_lower_limit(line.int()? as usize);
                result = s.size_with_limit() as i32;
            }
            "warnings" => s.set_warnings(line.int()?),
            "hook" => {
                let hook = line.flag()?.then_some(switch_hook as _);
                s.set_write_hook(hook);
            }
            "get" => result = s.get(line.int()?) as i32,
            "valid" => result = s.is_valid(line.int()?) as i32,
            "set" => result = s.set(line.int()?, line.flag()?) as i32,
            "flip" => result = s.flip(line.int()?) as i32,
            "setrange" => s.set_range(line.int()?, line.int()?, line.flag()?),
            "fliprange" => s.flip_range(line.int()?, line.int()?),
            _ => return Err(wrong()),
        }
        let data: Vec<u8> = s.data().iter().map(|&value| value as u8).collect();
        println!("{result} {} {:016x}", data.len(), fnv1a(&data));
        Ok(())
    })
}

/// Fills an image with runs of pixels, for `random` in the blit scripts.
fn random_pixels(bitmap: &mut Bitmap, kind: &str, seed: i32) -> Outcome {
    let mut state = seed as u32 as u64;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 32) as u32
    };
    if !["opaque", "clear", "onebit", "mixed", "any"].contains(&kind) {
        return Err(wrong());
    }
    let (mut run, mut run_type) = (0, 0);
    for to in bitmap.pixels_mut() {
        if run == 0 {
            run = 1 + next() % 20;
            run_type = next() % 4;
        }
        run -= 1;
        let pixel = next();
        *to = match (kind, run_type) {
            ("opaque", _) | ("onebit" | "mixed" | "any", 0) => pixel | 0xff00_0000,
            ("clear" | "onebit", _) | ("mixed", 1) => 0,
            ("mixed", _) => {
                let a = pixel >> 24;
                let multiply = |shift: u32| ((pixel >> shift & 0xff) * a / 255) << shift;
                a << 24 | multiply(16) | multiply(8) | multiply(0)
            }
            (_, 1) => pixel & 0x00ff_ffff,
            _ => pixel,
        };
    }
    Ok(())
}

fn rectangles(line: &mut Line) -> Outcome {
    let name = line.word()?;
    let mut a = line.rect()?;
    let text = |r: &Rect| format!("{} {} {} {}", r.x, r.y, r.width, r.height);
    if name == "size" {
        a.adjust_to_size(line.int()?, line.int()?);
        println!("{}", text(&a));
        return Ok(());
    }
    let mut b = line.rect()?;
    match name {
        "adjust" => {
            a.adjust(&b);
            println!("{}", text(&a));
        }
        "sub" => println!("{}", text(&a.sub_rect(&b))),
        "outside" => println!("{} {}", a.is_out_of_bounds(&b) as i32, a.is_empty() as i32),
        "pair" => {
            let some = Rect::adjust_pair(&mut a, &mut b, &line.rect()?);
            println!("{} {} {}", some as i32, text(&a), text(&b));
        }
        _ => return Err(wrong()),
    }
    Ok(())
}

fn pixel_hash(bitmap: &Bitmap) -> u64 {
    let bytes: Vec<u8> = bitmap
        .pixels()
        .iter()
        .flat_map(|p| p.to_le_bytes())
        .collect();
    fnv1a(&bytes)
}

fn color_text(color: Color) -> String {
    let Color {
        red,
        green,
        blue,
        alpha,
    } = color;
    format!("{red} {green} {blue} {alpha}")
}

/// What `check_pixels` found out.
fn checked_text(bitmap: &Bitmap, flags: Flags) -> String {
    let tiles = |size: i32| {
        0..if flags.chipset {
            size / Bitmap::TILE_SIZE
        } else {
            0
        }
    };
    let tiles: String = tiles(bitmap.height())
        .flat_map(|y| tiles(bitmap.width()).map(move |x| (x, y)))
        .map(|(x, y)| (bitmap.tile_opacity(x, y) as i32).to_string())
        .collect();
    format!(
        "{} {} {} {tiles}",
        color_text(bitmap.background_color()),
        color_text(bitmap.shadow_color()),
        bitmap.image_opacity() as i32
    )
}

/// `load SLOT TRANSPARENT FLAGS FILE`
fn load(line: &mut Line) -> Parsed<Option<Bitmap>> {
    let (transparent, flags) = (line.flag()?, line.flags()?);
    let path = line.words.by_ref().collect::<Vec<_>>().join(" ");
    let bytes = std::fs::read(&path).map_err(|_| wrong())?;
    let Some(bitmap) = Bitmap::from_file(&bytes, &path, transparent, flags) else {
        println!("no image");
        return Ok(None);
    };
    println!(
        "{} {} {} {} {}\n{:016x}",
        bitmap.width(),
        bitmap.height(),
        bitmap.original_bpp(),
        bitmap.is_transparent() as i32,
        checked_text(&bitmap, flags),
        pixel_hash(&bitmap)
    );
    Ok(Some(bitmap))
}

type Slots = [Option<Bitmap>; 16];

fn blit(script: &str) -> Outcome {
    let mut bitmaps: Slots = Default::default();
    each_line(script, |name, line| {
        if name == "rect" {
            return rectangles(line);
        }
        let dst_slot = slot(line)?;
        match name {
            "new" => {
                let bitmap = Bitmap::new(line.int()?, line.int()?, line.flag()?);
                let refused = || Failure::Refused("headless ops: refused".to_owned());
                bitmaps[dst_slot] = Some(bitmap.ok_or_else(refused)?);
                return Ok(());
            }
            "load" => {
                bitmaps[dst_slot] = load(line)?;
                return Ok(());
            }
            "part" => {
                let src = source(&bitmaps, line)?;
                let part = Bitmap::from_part(src, &line.rect()?, line.flag()?).ok_or_else(wrong)?;
                println!("{:016x}", pixel_hash(&part));
                bitmaps[dst_slot] = Some(part);
                return Ok(());
            }
            _ => {}
        }
        // Taken out of its slot, because the source can be in another one
        let mut dst = bitmaps[dst_slot].take().ok_or_else(wrong)?;
        let result = match name {
            "opacity" => Some((dst.compute_opacity(&dst.rect()) as i32).to_string()),
            "rectopacity" => Some((dst.compute_opacity(&line.rect()?) as i32).to_string()),
            "readonly" => {
                dst.detect_opacity();
                Some((dst.image_opacity() as i32).to_string())
            }
            "color" => Some(color_text(dst.color_at(line.int()?, line.int()?)) + " "),
            "check" => {
                let flags = line.flags()?;
                dst.check_pixels(flags);
                Some(checked_text(&dst, flags))
            }
            _ => {
                change(name, &mut dst, line, &bitmaps)?;
                None
            }
        };
        println!(
            "{}",
            result.unwrap_or_else(|| format!("{:016x}", pixel_hash(&dst)))
        );
        bitmaps[dst_slot] = Some(dst);
        Ok(())
    })
}

fn slot(line: &mut Line) -> Parsed<usize> {
    let slot = line.int()? as usize;
    if slot < 16 { Ok(slot) } else { Err(wrong()) }
}

fn source<'a>(bitmaps: &'a Slots, line: &mut Line) -> Parsed<&'a Bitmap> {
    bitmaps[slot(line)?].as_ref().ok_or_else(wrong)
}

/// The operations that change an image.
fn change(name: &str, dst: &mut Bitmap, line: &mut Line, bitmaps: &Slots) -> Outcome {
    match name {
        "random" => random_pixels(dst, line.word()?, line.int()?)?,
        "clear" => dst.clear(),
        "clearrect" => dst.clear_rect(&line.rect()?),
        "fill" => dst.fill(line.color()?),
        "fillrect" => dst.fill_rect(&line.rect()?, line.color()?),
        "flip" => dst.flip(line.flag()?, line.flag()?),
        "tone" => dst.tone(line.tone()?),
        "blend" => dst.blend(line.color()?),
        "tiled" => {
            let origin = line.point()?;
            let src = source(bitmaps, line)?;
            let (src_rect, dst_rect) = (line.rect()?, line.rect()?);
            dst.tiled_blit(origin, &src_rect, src, &dst_rect, line.opacity()?);
        }
        "stretch" | "double" => {
            let dst_rect = line.rect()?;
            let (src, rect) = (source(bitmaps, line)?, line.rect()?);
            if name == "stretch" {
                dst.stretch_blit(&dst_rect, src, &rect, line.opacity()?);
            } else {
                dst.blit_2x(&dst_rect, src, &rect);
            }
        }
        "masked" | "maskedfill" => {
            let dst_rect = line.rect()?;
            let mask = AlphaMask::from_bitmap(source(bitmaps, line)?);
            let mask_pos = line.point()?;
            if name == "maskedfill" {
                dst.masked_fill(&dst_rect, &mask, mask_pos, line.color()?);
            } else {
                let src = source(bitmaps, line)?;
                dst.masked_blit(&dst_rect, &mask, mask_pos, src, line.point()?);
            }
        }
        "zoom" | "rotate" | "effects" | "mixed" => {
            let (pos, origin) = (line.point()?, line.point()?);
            let (src, rect) = (source(bitmaps, line)?, line.rect()?);
            let (opacity, zoom) = (line.opacity()?, line.doubles()?);
            if name == "zoom" {
                dst.zoom_opacity_blit(pos, origin, src, &rect, zoom, opacity);
                return Ok(());
            }
            let angle = line.double()?;
            if name == "rotate" {
                dst.rotate_zoom_opacity_blit(pos, origin, src, &rect, angle, zoom, opacity);
                return Ok(());
            }
            let effects = Effects {
                zoom_x: zoom.0,
                zoom_y: zoom.1,
                angle,
                waver_depth: line.int()?,
                waver_phase: line.double()?,
                blend_mode: match name {
                    "mixed" => BlendMode::from_number(line.int()?),
                    _ => BlendMode::Default,
                },
            };
            dst.effects_blit(pos, origin, src, &rect, opacity, &effects);
        }
        _ => {
            let (x, y) = line.point()?;
            let (src, rect) = (source(bitmaps, line)?, line.rect()?);
            if name == "hue" {
                dst.hue_change_blit(x, y, src, &rect, line.double()?);
                return Ok(());
            }
            let opacity = line.opacity()?;
            match name {
                "blit" => dst.blit(x, y, src, &rect, opacity),
                "fast" => dst.blit_fast(x, y, src, &rect, opacity),
                "waver" => {
                    let (zoom, depth) = (line.doubles()?, line.int()?);
                    dst.waver_blit((x, y), zoom, src, &rect, depth, line.double()?, opacity);
                }
                "flipped" => {
                    dst.flip_blit(x, y, src, &rect, line.flag()?, line.flag()?, opacity);
                }
                "mirrored" => {
                    dst.edge_mirror_blit(x, y, src, &rect, line.flag()?, line.flag()?, opacity);
                }
                "tinted" => dst.tone_blit(x, y, src, &rect, line.tone()?, opacity),
                "blended" => dst.blend_blit(x, y, src, &rect, line.color()?, opacity),
                _ => return Err(wrong()),
            }
        }
    }
    Ok(())
}
