//! Pictures of outlines with 256 shades of gray (`src/smooth/ftgrays.c`, `ftsmooth.c`). Only
//! the layers of fonts with colors need them.
//!
//! The rasterizer walks along the outline and adds up for each pixel how much of its height the
//! outline crosses (`cover`) and how much of its area is to the left of it (`area`). From that
//! follows which part of a pixel is inside.

use super::Outline;
use super::raster::{Pen, Picture, Point, Stop, control_box, picture_size, walk_contour};

/// `ONE_PIXEL`: positions have 256 steps for each pixel here, and 64 in the outline.
const ONE: i64 = 256;
const UPSCALE: i64 = 4;

/// `SCALE`: outlines with contours that overlap are drawn 4 times as large at first.
const FINER: usize = 4;

/// Pixels of the largest picture. FreeType has no such limit.
pub const LARGEST: usize = 1 << 24;

/// `FT_Render_Glyph` with `FT_RENDER_MODE_NORMAL`. `ppem` is the size of the font, a glyph that
/// is more than 16 times as large is refused. `has_overlaps` is `FT_OUTLINE_OVERLAP`.
pub fn render(outline: &Outline, has_overlaps: bool, ppem: (u16, u16)) -> Option<Picture> {
    let (left, bottom, right, top) = control_box(outline);
    let (left, bottom) = (left >> 6, bottom >> 6);
    let (right, top) = ((right + 63) >> 6, (top + 63) >> 6);
    let (width, height) = picture_size((left, bottom, right, top), ppem)?;
    let shift = (left * -64, bottom * -64);
    let pixels = if has_overlaps {
        overlapping(outline, shift, (width, height))?
    } else {
        draw(outline, shift, 1, (width, height))?
    };
    Some(Picture {
        width,
        height,
        pixels,
        left: left as i32,
        top: top as i32,
    })
}

/// `ft_smooth_raster_overlap`, `ft_smooth_overlap_spans`
fn overlapping(
    outline: &Outline,
    shift: (i64, i64),
    (width, height): (usize, usize),
) -> Option<Vec<u8>> {
    if width * FINER > 0x7fff {
        return None;
    }
    let size = (width * FINER, height * FINER);
    let fine = draw(outline, shift, FINER as i64, size)?;
    let mut pixels = vec![0; width * height];
    if pixels.is_empty() {
        return Some(pixels);
    }
    let rows = fine.chunks_exact(width * FINER * FINER);
    for (fine, row) in rows.zip(pixels.chunks_exact_mut(width)) {
        for fine in fine.chunks_exact(width * FINER) {
            for (fine, pixel) in fine.chunks_exact(FINER).zip(&mut *row) {
                for &shade in fine {
                    let sum = u16::from(*pixel) + (u16::from(shade) + 8) / 16;
                    *pixel = (sum - (sum >> 8)) as u8;
                }
            }
        }
    }
    Some(pixels)
}

/// `gray_raster_render`: the outline is moved and then made larger.
fn draw(
    outline: &Outline,
    shift: (i64, i64),
    scale: i64,
    (width, height): (usize, usize),
) -> Option<Vec<u8>> {
    if outline.ends.is_empty() || width == 0 || height == 0 {
        return Some(vec![0; width * height]);
    }
    if width * height > LARGEST {
        return None;
    }
    let mut worker = Worker {
        width: width as i64,
        height: height as i64,
        cells: vec![Cell::default(); (width + 1) * height],
        cell: None,
        at: (0, 0),
    };
    let place = |(x, y): (i32, i32)| {
        let (x, y) = (i64::from(x) + shift.0, i64::from(y) + shift.1);
        (x * scale, y * scale)
    };
    let mut first = 0;
    for &end in &outline.ends {
        walk_contour(outline, first, end.into(), place, &mut worker).ok()?;
        first = usize::from(end) + 1;
    }
    Some(worker.sweep(outline.is_even_odd))
}

/// `TCell`
#[derive(Clone, Copy, Default)]
struct Cell {
    cover: i32,
    area: i32,
}

/// `gray_TWorker`
struct Worker {
    width: i64,
    height: i64,
    /// Lines from below. Each begins with a cell for all that is left of the picture.
    cells: Vec<Cell>,
    /// The current one. `None` where the outline does not matter.
    cell: Option<usize>,
    at: Point,
}

impl Worker {
    /// `gray_set_cell`
    fn choose(&mut self, x: i64, y: i64) {
        let is_inside = (0..self.height).contains(&y) && x < self.width;
        let cell = y * (self.width + 1) + x.max(-1) + 1;
        self.cell = is_inside.then_some(cell as usize);
    }

    /// `FT_INTEGRATE`
    fn add(&mut self, cover: i64, middle: i64) {
        if let Some(cell) = self.cell.and_then(|cell| self.cells.get_mut(cell)) {
            cell.cover = cell.cover.wrapping_add(cover as i32);
            cell.area = cell.area.wrapping_add((cover * middle) as i32);
        }
    }

    /// `gray_render_line`
    fn line(&mut self, to: Point) {
        let from = std::mem::replace(&mut self.at, to);
        let (mut column, mut row) = (from.0 >> 8, from.1 >> 8);
        let (last_column, last_row) = (to.0 >> 8, to.1 >> 8);
        let is_outside = |row| !(0..self.height).contains(&row);
        if is_outside(row) && is_outside(last_row) && (row < 0) == (last_row < 0) {
            return;
        }
        let (mut x, mut y) = (from.0 & 255, from.1 & 255);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        if (column, row) == (last_column, last_row) {
        } else if dy == 0 {
            self.choose(last_column, last_row);
            return;
        } else if dx == 0 {
            let (end, step) = if dy > 0 { (ONE, 1) } else { (0, -1) };
            while row != last_row {
                self.add(end - y, x * 2);
                y = ONE - end;
                row += step;
                self.choose(column, row);
            }
        } else {
            let mut product = dx * y - dy * x;
            // `FT_UDIVPREP`, `FT_UDIV`: a division by a number that stays the same
            let prepare = |is_used: bool, divisor| if is_used { 0xffff_ffff / divisor } else { 0 };
            let by_dx = prepare(column != last_column, dx);
            let by_dy = prepare(row != last_row, dy);
            let divide = |a: i64, by: i64| ((a as u64).wrapping_mul(by as u64) >> 32) as i32;
            while (column, row) != (last_column, last_row) {
                let (wide, high) = (dx * ONE, dy * ONE);
                if product - wide > 0 && product <= 0 {
                    let end = divide(-product, -by_dx).into();
                    product -= high;
                    self.add(end - y, x);
                    (x, y) = (ONE, end);
                    column -= 1;
                } else if product - wide + high > 0 && product - wide <= 0 {
                    product -= wide;
                    let end: i64 = divide(-product, by_dy).into();
                    self.add(ONE - y, x + end);
                    (x, y) = (end, 0);
                    row += 1;
                } else if product + high >= 0 && product - wide + high <= 0 {
                    product += high;
                    let end = divide(product, by_dx).into();
                    self.add(end - y, x + ONE);
                    (x, y) = (0, end);
                    column += 1;
                } else {
                    let end: i64 = divide(product, -by_dy).into();
                    product += wide;
                    self.add(-y, x + end);
                    (x, y) = (end, ONE);
                    row -= 1;
                }
                self.choose(column, row);
            }
        }
        self.add((to.1 & 255) - y, x + (to.0 & 255));
    }

    /// `gray_sweep`: rows from the top
    fn sweep(&self, is_even_odd: bool) -> Vec<u8> {
        let shade = |area: i32| {
            let shade = area >> 9;
            if is_even_odd {
                (if shade & 256 != 0 { !shade } else { shade }) as u8
            } else {
                (if shade < 0 { !shade } else { shade }).min(255) as u8
            }
        };
        let mut pixels = Vec::with_capacity((self.width * self.height) as usize);
        for line in self.cells.chunks_exact(self.width as usize + 1).rev() {
            let mut cover = 0i32;
            for (column, cell) in line.iter().enumerate() {
                cover = cover.wrapping_add(cell.cover.wrapping_mul(512));
                if column > 0 {
                    pixels.push(shade(cover.wrapping_sub(cell.area)));
                }
            }
        }
        pixels
    }
}

fn upscaled((x, y): Point) -> Point {
    (x * UPSCALE, y * UPSCALE)
}

impl Pen for Worker {
    /// `gray_move_to`
    fn start(&mut self, at: Point) -> Result<(), Stop> {
        self.at = upscaled(at);
        self.choose(self.at.0 >> 8, self.at.1 >> 8);
        Ok(())
    }

    fn line_to(&mut self, to: Point) -> Result<(), Stop> {
        self.line(upscaled(to));
        Ok(())
    }

    /// `gray_render_conic`
    fn conic_to(&mut self, control: Point, to: Point) -> Result<(), Stop> {
        let (from, control, to) = (self.at, upscaled(control), upscaled(to));
        let b = (control.0 - from.0, control.1 - from.1);
        let a = (to.0 - control.0 - b.0, to.1 - control.1 - b.1);
        let mut bend = a.0.abs().max(a.1.abs());
        if bend <= ONE / 4 {
            self.line(to);
            return Ok(());
        }
        let mut shift = 16;
        while bend > ONE / 4 {
            bend >>= 2;
            shift -= 1;
        }
        // Steps of the same length, with 32 more bits
        let axis = |from: i64, a: i64, b: i64| {
            let r = a << (2 * shift);
            (from << 32, (b << (shift + 17)).wrapping_add(r), r * 2)
        };
        let (mut x, mut y) = (axis(from.0, a.0, b.0), axis(from.1, a.1, b.1));
        for _ in 0..0x10000 >> shift {
            for (place, way, change) in [&mut x, &mut y] {
                *place = place.wrapping_add(*way);
                *way = way.wrapping_add(*change);
            }
            self.line((x.0 >> 32, y.0 >> 32));
        }
        Ok(())
    }

    /// `gray_render_cubic`
    fn cubic_to(&mut self, control1: Point, control2: Point, to: Point) -> Result<(), Stop> {
        let mut arcs = vec![[
            self.at,
            upscaled(control1),
            upscaled(control2),
            upscaled(to),
        ]];
        while let Some(arc @ [a, b, c, d]) = arcs.pop() {
            let is_flat = |a: i64, b: i64, c: i64, d: i64| {
                (2 * d - 3 * c + a).abs() <= ONE / 2 && (d - 3 * b + 2 * a).abs() <= ONE / 2
            };
            if is_flat(a.0, b.0, c.0, d.0) && is_flat(a.1, b.1, c.1, d.1) {
                self.line(d);
            } else {
                let [first, second] = halves(arc);
                arcs.extend([second, first]);
            }
        }
        Ok(())
    }
}

/// `gray_split_cubic`
fn halves([a, b, c, d]: [Point; 4]) -> [[Point; 4]; 2] {
    let axis = |a: i64, b: i64, c: i64, d: i64| {
        let (ab, bc, cd) = (a + b, b + c, c + d);
        let (abc, bcd) = (ab + bc, bc + cd);
        [ab >> 1, abc >> 2, (abc + bcd) >> 3, bcd >> 2, cd >> 1]
    };
    let (x, y) = (axis(a.0, b.0, c.0, d.0), axis(a.1, b.1, c.1, d.1));
    let at = |number: usize| (x[number], y[number]);
    [[a, at(0), at(1), at(2)], [at(2), at(3), at(4), d]]
}
