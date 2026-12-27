//! Random outlines, drawn by both rasterizers. FreeType 2.15 gave the same picture for each of
//! them, and refused the same ones.

use super::raster::{self, Setting};
use super::truetype::tests::make::Random;
use super::{Outline, PointKind, smooth};
use crate::probe::fnv1a;

const COUNT: usize = 2000;
/// The largest coordinate that FreeType draws
const FAR: i64 = 1 << 24;

struct Drawing {
    outline: Outline,
    /// The drop-out mode of contours, as in fonts for TrueType
    modes: Vec<(u16, u8)>,
    is_precise: bool,
    width: usize,
    height: usize,
}

fn coordinate(random: &mut Random, size: usize, grid: i64) -> i32 {
    let position = match random.below(80) {
        0 => random.below(2 * FAR + 1) - FAR,
        _ => random.below(size as i64 * 64 + 200) - 100,
    };
    (position / grid * grid) as i32
}

fn contour(random: &mut Random, drawing: &mut Drawing, style: i64, grid: i64) {
    let outline = &mut drawing.outline;
    let first = outline.points.len();
    for number in 0..1 + random.below(12) {
        let kind = match (style, number % 3) {
            (0, _) | (2, 0) => PointKind::On,
            (2, _) => PointKind::Cubic,
            _ if random.below(2) == 0 => PointKind::On,
            _ => PointKind::Conic,
        };
        let x = coordinate(random, drawing.width, grid);
        let y = coordinate(random, drawing.height, grid);
        outline.points.push((x, y));
        outline.kinds.push(kind);
    }
    if random.below(30) == 0 {
        let number = random.below((outline.points.len() - first) as i64) as usize;
        outline.kinds[first + number] = PointKind::Cubic;
    }
    if random.below(4) == 0 {
        let mode = random.below(6) as u8;
        drawing.modes.push((outline.ends.len() as u16, mode));
    }
    outline.ends.push(outline.points.len() as u16 - 1);
}

fn drawings() -> impl Iterator<Item = Drawing> {
    let mut random = Random(20);
    (0..COUNT).map(move |_| {
        let random = &mut random;
        let mut drawing = Drawing {
            outline: Outline::default(),
            modes: Vec::new(),
            is_precise: random.below(2) == 0,
            width: 1 + random.below(40) as usize,
            height: 1 + random.below(40) as usize,
        };
        drawing.outline.drop_out = Some(random.below(6) as u8);
        let style = random.below(3);
        let grid = [1, 1, 16, 32, 64][random.below(5) as usize];
        for _ in 0..1 + random.below(3) {
            contour(random, &mut drawing, style, grid);
        }
        drawing
    })
}

/// 0 or 1 for each pixel, or `None` if FreeType refuses the outline
fn black_and_white(drawing: &Drawing) -> Option<Vec<u8>> {
    let mut pixels = vec![0; drawing.width * drawing.height];
    let setting = Setting {
        is_precise: drawing.is_precise,
        modes: &drawing.modes,
    };
    let size = (drawing.width, drawing.height);
    raster::draw(&drawing.outline, (0, 0), setting, size, &mut pixels)?;
    Some(pixels)
}

/// Every third outline is drawn with `FT_OUTLINE_OVERLAP`.
fn gray(number: usize, drawing: &Drawing) -> Option<raster::Picture> {
    smooth::render(&drawing.outline, number.is_multiple_of(3), (20, 20))
}

#[test]
fn the_black_and_white_rasterizer_draws_like_freetype() {
    let mut all = Vec::new();
    let mut refused = 0;
    for drawing in drawings() {
        match black_and_white(&drawing) {
            Some(pixels) => all.extend(pixels),
            None => refused += 1,
        }
    }
    assert_eq!((fnv1a(&all), refused), (0x9ebb_e885_4e8a_bb3e, 431));
}

#[test]
fn the_smooth_rasterizer_draws_like_freetype() {
    let mut all = Vec::new();
    let mut refused = 0;
    for (number, drawing) in drawings().enumerate() {
        let Some(picture) = gray(number, &drawing) else {
            refused += 1;
            continue;
        };
        let place = [picture.left, picture.top, picture.width as i32];
        all.extend(place.iter().flat_map(|value| value.to_le_bytes()));
        all.extend(picture.pixels);
    }
    assert_eq!((fnv1a(&all), refused), (0xe082_9ccd_5395_b847, 828));
}
