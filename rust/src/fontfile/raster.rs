//! Black and white pictures of outlines, as FreeType makes them (`src/raster/ftraster.c` and
//! `ftrend1.c`).
//!
//! A pass cuts the outline into profiles: pieces that only go up or only go down, with one x for
//! each line of pixels. Then it goes through the lines and fills between pairs of profiles. Where
//! a pair is so narrow that no center of a pixel lies between the two, the drop-out control
//! decides if one pixel is drawn anyway. The second pass does the same with x and y exchanged,
//! for thin horizontal strokes.

use super::{Outline, PointKind};

/// Mode of the drop-out control that never adds a pixel (`FT_OUTLINE_IGNORE_DROPOUTS`)
const NO_DROP_OUTS: u8 = 3;

/// Pixels of the largest picture. FreeType has no such limit.
const LARGEST: i64 = 1 << 24;

/// `FT_Bitmap` with its place
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Rows from the top, one byte for each pixel
    pub pixels: Vec<u8>,
    /// Column of the left edge, and line above the upper edge counted upwards
    pub left: i32,
    pub top: i32,
}

/// What the rasterizer has to know besides the points
#[derive(Clone, Copy, Debug, Default)]
pub struct Setting<'a> {
    /// `FT_OUTLINE_HIGH_PRECISION`: FreeType sets it for less than 24 pixels per em
    pub is_precise: bool,
    /// Contours that change the mode of the drop-out control for themselves and all later ones:
    /// the first point of each part of a composite glyph can have its own
    pub modes: &'a [(u16, u8)],
}

/// Why there is no picture
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// `Raster_Overflow`: the lines have to be drawn in two halves
    Full,
    Invalid,
}

pub type Point = (i64, i64);

/// `ft_raster1_render`. `ppem` is the size of the font, a glyph that is more than 16 times as
/// large is refused.
pub fn render(outline: &Outline, setting: Setting, ppem: (u16, u16)) -> Option<Picture> {
    let (left, bottom, right, top) = pixel_box(outline);
    let size = picture_size((left, bottom, right, top), ppem)?;
    let mut pixels = vec![0; size.0 * size.1];
    let shift = (left * -64, bottom * -64);
    draw(outline, shift, setting, size, &mut pixels)?;
    Some(Picture {
        width: size.0,
        height: size.1,
        pixels,
        left: left as i32,
        top: top as i32,
    })
}

/// `FT_Outline_Get_CBox`: left, bottom, right, top
pub fn control_box(outline: &Outline) -> (i64, i64, i64, i64) {
    let Some(&(x, y)) = outline.points.first() else {
        return (0, 0, 0, 0);
    };
    let mut all = (x, y, x, y);
    for &(x, y) in &outline.points {
        all = (all.0.min(x), all.1.min(y), all.2.max(x), all.3.max(y));
    }
    (all.0.into(), all.1.into(), all.2.into(), all.3.into())
}

/// `ft_glyphslot_preset_bitmap` for `FT_RENDER_MODE_MONO`: the box in whole pixels
fn pixel_box(outline: &Outline) -> (i64, i64, i64, i64) {
    let (x0, y0, x1, y1) = control_box(outline);
    let (left, right) = pixel_range(x0, x1);
    let (bottom, top) = pixel_range(y0, y1);
    (left, bottom, right, top)
}

fn pixel_range(low: i64, high: i64) -> (i64, i64) {
    let (first, last) = ((low + 31) >> 6, (high + 32) >> 6);
    if first != last {
        (first, last)
    } else if ((low + 31) & 63) - 31 + ((high + 32) & 63) - 32 < 0 {
        (first - 1, last)
    } else {
        (first, last + 1)
    }
}

/// The checks at the end of `ft_glyphslot_preset_bitmap`
pub fn picture_size(
    (left, bottom, right, top): (i64, i64, i64, i64),
    ppem: (u16, u16),
) -> Option<(usize, usize)> {
    let (width, height) = (right - left, top - bottom);
    let is_far = |low: i64, high: i64| low < -0x100_0000 || high >= 0x100_0000;
    if width >= 0x10000 || height >= 0x10000 || is_far(left, right) || is_far(bottom, top) {
        return None;
    }
    if width > 16 * i64::from(ppem.0) || height > 16 * i64::from(ppem.1) {
        return None;
    }
    if width * height > LARGEST {
        return None;
    }
    Some((usize::try_from(width).ok()?, usize::try_from(height).ok()?))
}

/// `ft_black_render`: draws into a picture that starts at 0, one byte for each pixel
pub fn draw(
    outline: &Outline,
    shift: (i64, i64),
    setting: Setting,
    (width, height): (usize, usize),
    pixels: &mut [u8],
) -> Option<()> {
    let Some(&end) = outline.ends.last() else {
        return Some(());
    };
    if outline.points.is_empty() {
        return Some(());
    }
    if usize::from(end) + 1 != outline.points.len() || outline.kinds.len() != outline.points.len() {
        return None;
    }
    if width == 0 || height == 0 {
        return Some(());
    }
    let mut worker = Worker::new(outline, shift, setting, width, height);
    worker
        .pass::<false>(&mut Target {
            width,
            height,
            pixels,
        })
        .ok()?;
    worker
        .pass::<true>(&mut Target {
            width,
            height,
            pixels,
        })
        .ok()
}

struct Target<'a> {
    width: usize,
    height: usize,
    pixels: &'a mut [u8],
}

impl Target<'_> {
    /// `Vertical_Sweep_Span`, `Horizontal_Sweep_Span`: `from` and `to` are the centers of pixels
    /// or lie between them. The second pass only adds pixels whose center is on the outline.
    fn span<const FLIPPED: bool>(&mut self, line: i32, from: i64, to: i64, unit: Unit) {
        let (first, last) = (unit.ceil(from), unit.floor(to));
        if FLIPPED {
            if first == from {
                self.set::<true>(line, first >> unit.bits);
            }
            if last == to {
                self.set::<true>(line, last >> unit.bits);
            }
            return;
        }
        let Some(row) = self.row(line) else { return };
        let (first, last) = ((first >> unit.bits).max(0), (last >> unit.bits) + 1);
        let last = last.clamp(0, row.len() as i64) as usize;
        if let Some(pixels) = row.get_mut(first as usize..last) {
            pixels.fill(255);
        }
    }

    /// `Vertical_Sweep_Drop`, `Horizontal_Sweep_Drop`: one pixel, unless its neighbour is there
    fn drop_out<const FLIPPED: bool>(&mut self, line: i32, pixel: i64, neighbour: i64) {
        let length = if FLIPPED { self.height } else { self.width } as i64;
        let mut pixel = pixel;
        if !(0..length).contains(&pixel) {
            pixel = neighbour;
        } else if self
            .at::<FLIPPED>(line, neighbour)
            .is_some_and(|other| *other != 0)
        {
            return;
        }
        self.set::<FLIPPED>(line, pixel);
    }

    fn row(&mut self, line: i32) -> Option<&mut [u8]> {
        let row = self
            .height
            .checked_sub(1)?
            .checked_sub(usize::try_from(line).ok()?)?;
        self.pixels
            .get_mut(row * self.width..(row + 1) * self.width)
    }

    fn at<const FLIPPED: bool>(&mut self, line: i32, pixel: i64) -> Option<&mut u8> {
        if FLIPPED {
            self.row(i32::try_from(pixel).ok()?)?
                .get_mut(usize::try_from(line).ok()?)
        } else {
            self.row(line)?.get_mut(usize::try_from(pixel).ok()?)
        }
    }

    fn set<const FLIPPED: bool>(&mut self, line: i32, pixel: i64) {
        if let Some(pixel) = self.at::<FLIPPED>(line, pixel) {
            *pixel = 255;
        }
    }
}

/// `Set_High_Precision`: how fine positions are
#[derive(Clone, Copy)]
struct Unit {
    /// `precision_bits`
    bits: u32,
    /// `precision`: the width of a pixel
    one: i64,
    /// `precision_step`: shorter pieces of curves are straight
    step: i64,
}

impl Unit {
    fn new(is_precise: bool) -> Self {
        if is_precise {
            Self {
                bits: 12,
                one: 1 << 12,
                step: 256,
            }
        } else {
            Self {
                bits: 6,
                one: 1 << 6,
                step: 32,
            }
        }
    }

    fn half(self) -> i64 {
        self.one >> 1
    }

    fn floor(self, x: i64) -> i64 {
        x & -self.one
    }

    fn ceil(self, x: i64) -> i64 {
        (x + self.one - 1) & -self.one
    }
}

/// `TProfile`: a part of the outline that goes in one direction
struct Profile {
    is_up: bool,
    /// `Overshoot_Top`, `Overshoot_Bottom`: it ends at least half a pixel away from the center of
    /// its last pixel
    is_over_top: bool,
    is_over_bottom: bool,
    mode: u8,
    /// The first line, and how many are left
    start: i32,
    height: i32,
    /// Place of its first x in `Worker::xs`
    first: usize,
    /// Place of the current x
    now: usize,
    x: i64,
    /// `next`: the profile that follows in the same contour
    next: usize,
}

/// Longs that the header of a `TProfile` takes away from the pool
const HEADER: usize = 5;

/// `black_TWorker`
struct Worker<'a> {
    outline: &'a Outline,
    shift: (i64, i64),
    modes: &'a [(u16, u8)],
    unit: Unit,
    /// `bTop`, `bRight`: the last line and column
    last_line: i32,
    last_column: i32,
    /// `sizeBuff`: FreeType gives up and draws the lines in two halves when profiles, positions
    /// and turns together have this many longs
    pool: usize,
    profiles: Vec<Profile>,
    xs: Vec<i64>,
    /// `maxBuff`, `numTurns`: the lines where profiles start, from the last to the first, and
    /// before them the line after the last one
    turns: Vec<i32>,
    /// `gProfile`: the first profile of the contour
    contour_start: Option<usize>,
    /// `num_Profs`
    count: usize,
    /// `dropOutControl`
    mode: u8,
    /// `lastX`, `lastY`
    last: Point,
    lowest: i64,
    highest: i64,
    /// `state`
    is_up: Option<bool>,
    arcs: Box<[Point; 97]>,
}

impl<'a> Worker<'a> {
    fn new(
        outline: &'a Outline,
        shift: (i64, i64),
        setting: Setting<'a>,
        width: usize,
        height: usize,
    ) -> Self {
        let around = width + height - 2;
        Self {
            outline,
            shift,
            modes: setting.modes,
            unit: Unit::new(setting.is_precise && around < 256),
            last_line: height as i32 - 1,
            last_column: width as i32 - 1,
            pool: (around * 8 + 480).max(2048),
            profiles: Vec::with_capacity(32),
            xs: Vec::with_capacity(256),
            turns: Vec::with_capacity(32),
            contour_start: None,
            count: 0,
            mode: outline.drop_out.unwrap_or(NO_DROP_OUTS) & 7,
            last: (0, 0),
            lowest: 0,
            highest: 0,
            is_up: None,
            arcs: Box::new([(0, 0); 97]),
        }
    }

    /// `Render_Single_Pass`
    fn pass<const FLIPPED: bool>(&mut self, target: &mut Target) -> Result<(), Stop> {
        let mut from = 0;
        let mut to = if FLIPPED {
            self.last_column
        } else {
            self.last_line
        };
        let mut below = Vec::new();
        loop {
            self.lowest = i64::from(from) * self.unit.one;
            self.highest = i64::from(to) * self.unit.one;
            match self.convert::<FLIPPED>() {
                Ok(()) => {
                    self.sweep::<FLIPPED>(target);
                    let Some(lower) = below.pop() else {
                        return Ok(());
                    };
                    to = from - 1;
                    from = lower;
                }
                Err(Stop::Full) if from != to => {
                    below.push(from);
                    from = (from + to + 1) >> 1;
                }
                Err(stop) => return Err(stop),
            }
        }
    }

    /// `Convert_Glyph`: makes the profiles of the lines between `lowest` and `highest`
    fn convert<const FLIPPED: bool>(&mut self) -> Result<(), Stop> {
        self.profiles.clear();
        self.xs.clear();
        self.turns.clear();
        self.count = 0;
        let outline = self.outline;
        let scale = self.unit.one >> 6;
        let half = self.unit.half();
        let shift = self.shift;
        let place = |(x, y): (i32, i32)| {
            let x = (i64::from(x) + shift.0) * scale - half;
            let y = (i64::from(y) + shift.1) * scale - half;
            if FLIPPED { (y, x) } else { (x, y) }
        };
        let mut first = 0;
        for (number, &end) in outline.ends.iter().enumerate() {
            self.is_up = None;
            self.contour_start = None;
            if let Some(&(_, mode)) = self.modes.iter().find(|mode| usize::from(mode.0) == number) {
                self.mode = mode & 7;
            }
            walk_contour(outline, first, end.into(), place, self)?;
            first = usize::from(end) + 1;
            let Some(start) = self.contour_start else {
                continue;
            };
            let y = self.last.1;
            if y & (self.unit.one - 1) == 0 && (self.lowest..=self.highest).contains(&y) {
                // The first line of the contour is not counted twice.
                let is_up = self.profiles.get(start).map(|profile| profile.is_up);
                if is_up == self.profiles.last().map(|profile| profile.is_up) {
                    self.xs.pop();
                }
            }
            self.end_profile()?;
        }
        self.link_profiles();
        Ok(())
    }

    /// `Finalize_Profile_Table`: `next` of the last profile of a contour stays its first one
    fn link_profiles(&mut self) {
        // FreeType counts with 16 bits: of 65537 profiles only the first is drawn.
        self.count = (self.count.wrapping_sub(1) & 0xFFFF)
            .wrapping_add(1)
            .min(self.count);
        for number in 1..self.count.min(self.profiles.len()) {
            if self.profiles[number].next == self.profiles[number - 1].next {
                self.profiles[number - 1].next = number;
            }
        }
    }

    /// Longs between `buff` and `top`
    fn used(&self) -> usize {
        self.profiles.len() * HEADER + self.xs.len()
    }

    /// Longs between `buff` and `maxBuff`
    fn limit(&self) -> usize {
        self.pool.saturating_sub(self.turns.len().max(1))
    }

    /// `New_Profile`
    fn new_profile(&mut self, is_up: bool) -> Result<(), Stop> {
        // A profile without lines is used again.
        let reused = self.profiles.pop_if(|profile| profile.height == 0);
        if reused.is_none() && self.used() + HEADER >= self.limit() {
            return Err(Stop::Full);
        }
        let (x, y) = self.last;
        let unit = self.unit;
        let line = if is_up { unit.ceil(y) } else { unit.floor(y) };
        let line = line.min(self.highest).max(self.lowest);
        let is_over = line_distance(unit, y, is_up) >= unit.half();
        let first = reused.map_or(self.xs.len(), |profile| profile.first);
        self.profiles.push(Profile {
            is_up,
            is_over_top: !is_up && is_over,
            is_over_bottom: is_up && is_over,
            mode: self.mode,
            start: (line >> unit.bits) as i32,
            height: 0,
            first,
            now: first,
            x: 0,
            next: 0,
        });
        if y == line {
            self.xs.push(x);
        }
        self.is_up = Some(is_up);
        Ok(())
    }

    /// `End_Profile`
    fn end_profile(&mut self) -> Result<(), Stop> {
        let number = self.profiles.len().wrapping_sub(1);
        let unit = self.unit;
        let y = self.last.1;
        let end = self.xs.len();
        let Some(profile) = self.profiles.last_mut() else {
            return Err(Stop::Invalid);
        };
        // `Raster_Negative_Height`
        let height = end.checked_sub(profile.first).ok_or(Stop::Invalid)?;
        if height == 0 {
            return Ok(());
        }
        profile.height = height as i32;
        let is_over = line_distance(unit, y, !profile.is_up) >= unit.half();
        if profile.is_up {
            profile.is_over_top |= is_over;
            profile.now = profile.first;
        } else {
            profile.is_over_bottom |= is_over;
            profile.start = profile.start + 1 - height as i32;
            profile.now = end - 1;
        }
        profile.x = self.xs[profile.now];
        let (bottom, top) = (profile.start, profile.start + height as i32);
        profile.next = *self.contour_start.get_or_insert(number);
        self.count += 1;
        self.insert_turns(bottom, top)
    }

    /// `Insert_Y_Turns`
    fn insert_turns(&mut self, bottom: i32, top: i32) -> Result<(), Stop> {
        match self.turns.first_mut() {
            Some(last) => *last = top.max(*last),
            None => self.turns.push(top),
        }
        let place = 1 + self.turns[1..]
            .iter()
            .take_while(|&&turn| bottom < turn)
            .count();
        if self.turns.get(place) != Some(&bottom) {
            self.turns.insert(place, bottom);
            if self.limit() <= self.used() {
                return Err(Stop::Full);
            }
        }
        Ok(())
    }

    /// Starts a new profile if the direction changes
    fn turn(&mut self, is_up: bool) -> Result<(), Stop> {
        if self.is_up != Some(is_up) {
            if self.is_up.is_some() {
                self.end_profile()?;
            }
            self.new_profile(is_up)?;
        }
        Ok(())
    }

    /// The lines that a piece crosses, in units: the first, the last, and how many
    fn lines(&self, low: i64, high: i64, range: (i64, i64)) -> Result<Option<(i64, usize)>, Stop> {
        let unit = self.unit;
        if high < range.0 || low > range.1 {
            return Ok(None);
        }
        let last = if high > range.1 {
            range.1
        } else {
            unit.floor(high)
        };
        let mut first = if low < range.0 {
            range.0
        } else {
            unit.ceil(low)
        };
        if low == first {
            first += unit.one;
        }
        if last < first {
            return Ok(None);
        }
        let count = ((last - first) >> unit.bits) as usize + 1;
        if self.used() + count >= self.limit() {
            Err(Stop::Full)
        } else {
            Ok(Some((first, count)))
        }
    }

    /// `Line_Up`, and `Line_Down` with the signs of y changed
    fn line_up(&mut self, from: Point, to: Point, range: (i64, i64)) -> Result<(), Stop> {
        let Some((first, count)) = self.lines(from.1, to.1, range)? else {
            return Ok(());
        };
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        if dx == 0 {
            self.xs.extend(std::iter::repeat_n(from.0, count));
            return Ok(());
        }
        // x grows by the same amount for each line, the rests are collected.
        let step = (first - from.1) * dx / dy;
        let mut x = from.0 + step;
        self.xs.push(x);
        if count == 1 {
            return Ok(());
        }
        let mut rest = dx * (first - from.1) - dy * step;
        let step = self.unit.one * dx / dy;
        let mut rest_step = dx * self.unit.one - dy * step;
        let mut one = 1;
        if to.0 < x {
            (rest, rest_step, one) = (-rest, -rest_step, -1);
        }
        self.xs.extend((1..count).map(|_| {
            x += step;
            rest += rest_step;
            if rest >= dy {
                rest -= dy;
                x += one;
            }
            x
        }));
        Ok(())
    }

    /// `Bezier_Up` for the curve at `arcs[start]`, whose points are stored from the end to the
    /// start: cuts it until the pieces are short
    fn curve_up<const DEGREE: usize>(
        &mut self,
        start: usize,
        range: (i64, i64),
    ) -> Result<(), Stop> {
        let (low, high) = (self.arcs[start + DEGREE].1, self.arcs[start].1);
        let Some((mut line, count)) = self.lines(low, high, range)? else {
            return Ok(());
        };
        let unit = self.unit;
        let last = line + ((count as i64 - 1) << unit.bits);
        let mut at = start;
        while line <= last {
            let ((x2, y2), (x1, y1)) = (self.arcs[at], self.arcs[at + DEGREE]);
            if y2 > line {
                let (dx, dy) = (x2 - x1, y2 - y1);
                if dy > unit.step || dx.abs() > unit.step {
                    split::<DEGREE>(&mut self.arcs[..], at)?;
                    at += DEGREE;
                    continue;
                }
                self.xs
                    .push(x2 - ((y2 - line) * dx).checked_div(dy).unwrap_or(0));
                line += unit.one;
            } else if y2 == line {
                self.xs.push(x2);
                line += unit.one;
            }
            match at.checked_sub(DEGREE) {
                Some(before) => at = before,
                None => break,
            }
        }
        Ok(())
    }

    /// The part of `Conic_To` and `Cubic_To` that is the same
    fn curve<const DEGREE: usize>(&mut self) -> Result<(), Stop> {
        let mut at = 0;
        loop {
            let (y1, y2) = (self.arcs[at + DEGREE].1, self.arcs[at].1);
            let (low, high) = (y1.min(y2), y1.max(y2));
            let controls = &self.arcs[at + 1..at + DEGREE];
            let (floor, ceil) = (self.unit.floor(low), self.unit.ceil(high));
            if controls
                .iter()
                .any(|point| point.1 < floor || point.1 > ceil)
            {
                // Not in one direction
                split::<DEGREE>(&mut self.arcs[..], at)?;
                at += DEGREE;
                continue;
            }
            if y1 != y2 {
                self.turn(y1 < y2)?;
                if y1 < y2 {
                    self.curve_up::<DEGREE>(at, (self.lowest, self.highest))?;
                } else {
                    for point in &mut self.arcs[at..=at + DEGREE] {
                        point.1 = -point.1;
                    }
                    self.curve_up::<DEGREE>(at, (-self.highest, -self.lowest))?;
                    self.arcs[at].1 = y2;
                }
            }
            self.last = (self.arcs[at].0, y2);
            match at.checked_sub(DEGREE) {
                Some(before) => at = before,
                None => return Ok(()),
            }
        }
    }

    /// `Draw_Sweep`
    fn sweep<const FLIPPED: bool>(&mut self, target: &mut Target) {
        let unit = self.unit;
        let count = self.count.min(self.profiles.len());
        let mut waiting: Vec<usize> = (0..count).collect();
        waiting.sort_by_key(|&number| self.profiles[number].start);
        let mut waiting = waiting.into_iter().peekable();
        let (mut up, mut down) = (Vec::with_capacity(16), Vec::with_capacity(16));
        let mut drop_outs = Vec::new();
        for turn in (1..self.turns.len()).rev() {
            let (end, start) = (self.turns[turn - 1], self.turns[turn]);
            while let Some(number) = waiting.next_if(|&number| self.profiles[number].start == start)
            {
                let list = if self.profiles[number].is_up {
                    &mut up
                } else {
                    &mut down
                };
                let x = self.profiles[number].x;
                let place = list
                    .iter()
                    .take_while(|&&other: &&usize| self.profiles[other].x < x);
                list.insert(place.count(), number);
            }
            for line in start..end {
                for (&left, &right) in up.iter().zip(&down) {
                    let (x1, x2) = (self.profiles[left].x, self.profiles[right].x);
                    let (x1, x2) = (x1.min(x2), x1.max(x2));
                    if unit.ceil(x1) <= unit.floor(x2) {
                        target.span::<FLIPPED>(line, x1, x2, unit);
                    } else if let Some(pixels) = self.drop_out(left, right, x1, x2) {
                        drop_outs.push(pixels);
                    }
                }
                for (pixel, neighbour) in drop_outs.drain(..) {
                    target.drop_out::<FLIPPED>(line, pixel, neighbour);
                }
                self.next_line(&mut up, 1);
                self.next_line(&mut down, -1);
            }
        }
    }

    /// The drop-out control of `Draw_Sweep`: the pixel to draw between two profiles that have no
    /// center of a pixel between them, and its neighbour
    fn drop_out(&self, left: usize, right: usize, x1: i64, x2: i64) -> Option<(i64, i64)> {
        let unit = self.unit;
        let (one, other) = (&self.profiles[left], &self.profiles[right]);
        if one.mode & 2 != 0 {
            return None;
        }
        if one.mode & 1 != 0 {
            // Not at the ends of a stroke ("stubs")
            let is_wide = x2 - x1 >= unit.half();
            if one.height == 1 && one.next == right && !(one.is_over_top && is_wide) {
                return None;
            }
            if one.now == one.first && other.next == left && !(one.is_over_bottom && is_wide) {
                return None;
            }
        }
        let (pixel, neighbour) = if one.mode & 4 != 0 {
            // `SMART`: the nearer one
            let pixel = unit.floor((x1 + x2 + unit.one * 63 / 64) >> 1);
            (
                pixel,
                if x1 > pixel {
                    pixel + unit.one
                } else {
                    pixel - unit.one
                },
            )
        } else {
            (unit.floor(x2), unit.ceil(x1))
        };
        Some((pixel >> unit.bits, neighbour >> unit.bits))
    }

    /// `Increment`: takes away the profiles that end and sorts the others by x
    fn next_line(&mut self, list: &mut Vec<usize>, step: isize) {
        let mut kept = 0;
        for place in 0..list.len() {
            let number = list[place];
            let profile = &mut self.profiles[number];
            profile.height -= 1;
            if profile.height == 0 {
                continue;
            }
            profile.now = profile.now.wrapping_add_signed(step);
            profile.x = self.xs.get(profile.now).copied().unwrap_or(0);
            let x = profile.x;
            let mut to = kept;
            while to > 0 && self.profiles[list[to - 1]].x > x {
                list[to] = list[to - 1];
                to -= 1;
            }
            list[to] = number;
            kept += 1;
        }
        list.truncate(kept);
    }
}

/// How far the line above or below `y` is
fn line_distance(unit: Unit, y: i64, is_above: bool) -> i64 {
    if is_above {
        unit.ceil(y) - y
    } else {
        y - unit.floor(y)
    }
}

/// `Split_Conic` and `Split_Cubic`: the two halves of the curve at `at`, the second one first
fn split<const DEGREE: usize>(arcs: &mut [Point], at: usize) -> Result<(), Stop> {
    // The array of FreeType has room for all curves that `picture_size` lets through.
    let base = arcs.get_mut(at..=at + 2 * DEGREE).ok_or(Stop::Invalid)?;
    if DEGREE == 2 {
        let cut = |p0: i64, p1: i64, p2: i64| {
            let (a, b) = (p0 + p1, p1 + p2);
            (a >> 1, (a + b) >> 2, b >> 1)
        };
        let (p0, p1, p2) = (base[0], base[1], base[2]);
        let (x, y) = (cut(p0.0, p1.0, p2.0), cut(p0.1, p1.1, p2.1));
        base[1] = (x.0, y.0);
        base[2] = (x.1, y.1);
        base[3] = (x.2, y.2);
        base[4] = p2;
    } else {
        let cut = |p0: i64, p1: i64, p2: i64, p3: i64| {
            let (a, b, c) = (p0 + p1, p1 + p2, p2 + p3);
            (
                a >> 1,
                (a + b) >> 2,
                (a + b + b + c) >> 3,
                (b + c) >> 2,
                c >> 1,
            )
        };
        let (p0, p1, p2, p3) = (base[0], base[1], base[2], base[3]);
        let x = cut(p0.0, p1.0, p2.0, p3.0);
        let y = cut(p0.1, p1.1, p2.1, p3.1);
        base[1] = (x.0, y.0);
        base[2] = (x.1, y.1);
        base[3] = (x.2, y.2);
        base[4] = (x.3, y.3);
        base[5] = (x.4, y.4);
        base[6] = p3;
    }
    Ok(())
}

/// The pieces of a contour
pub trait Pen {
    fn start(&mut self, at: Point) -> Result<(), Stop>;
    fn line_to(&mut self, to: Point) -> Result<(), Stop>;
    fn conic_to(&mut self, control: Point, to: Point) -> Result<(), Stop>;
    fn cubic_to(&mut self, control1: Point, control2: Point, to: Point) -> Result<(), Stop>;
}

impl Pen for Worker<'_> {
    fn start(&mut self, at: Point) -> Result<(), Stop> {
        self.last = at;
        Ok(())
    }

    /// `Line_To`
    fn line_to(&mut self, to: Point) -> Result<(), Stop> {
        let from = self.last;
        if to.1 != from.1 {
            self.turn(from.1 < to.1)?;
            if from.1 < to.1 {
                self.line_up(from, to, (self.lowest, self.highest))?;
            } else {
                let range = (-self.highest, -self.lowest);
                self.line_up((from.0, -from.1), (to.0, -to.1), range)?;
            }
        }
        self.last = to;
        Ok(())
    }

    /// `Conic_To`
    fn conic_to(&mut self, control: Point, to: Point) -> Result<(), Stop> {
        self.arcs[..3].copy_from_slice(&[to, control, self.last]);
        self.curve::<2>()
    }

    /// `Cubic_To`
    fn cubic_to(&mut self, control1: Point, control2: Point, to: Point) -> Result<(), Stop> {
        self.arcs[..4].copy_from_slice(&[to, control2, control1, self.last]);
        self.curve::<3>()
    }
}

/// `Decompose_Curve`, `FT_Outline_Decompose`: the contour from the point `first` to the point `last`
pub fn walk_contour(
    outline: &Outline,
    first: usize,
    last: usize,
    place: impl Fn((i32, i32)) -> Point,
    pen: &mut impl Pen,
) -> Result<(), Stop> {
    let middle = |a: Point, b: Point| ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
    let get = |number: usize| {
        let point = outline.points.get(number).ok_or(Stop::Invalid)?;
        let kind = outline.kinds.get(number).ok_or(Stop::Invalid)?;
        Ok((place(*point), *kind))
    };
    if last < first {
        // An empty contour. FreeType looks at the kinds of the points around it.
        return Ok(());
    }
    // `next` is the point that comes next, `end` the one after the last.
    let (mut next, mut end) = (first + 1, last + 1);
    let (mut start, kind) = get(first)?;
    if kind != PointKind::On {
        let (last_point, last_kind) = get(last)?;
        if last_kind == PointKind::On {
            start = last_point;
            end -= 1;
        } else if last_kind == kind {
            start = middle(start, last_point);
        } else {
            return Err(Stop::Invalid);
        }
        next -= 1;
    }
    pen.start(start)?;
    while next < end {
        let (point, kind) = get(next)?;
        next += 1;
        match kind {
            PointKind::On => pen.line_to(point)?,
            PointKind::Conic => {
                let mut control = point;
                loop {
                    if next >= end {
                        return pen.conic_to(control, start);
                    }
                    let (point, kind) = get(next)?;
                    next += 1;
                    match kind {
                        PointKind::On => {
                            pen.conic_to(control, point)?;
                            break;
                        }
                        PointKind::Conic => {
                            pen.conic_to(control, middle(control, point))?;
                            control = point;
                        }
                        PointKind::Cubic => return Err(Stop::Invalid),
                    }
                }
            }
            PointKind::Cubic => {
                if next >= end {
                    return Err(Stop::Invalid);
                }
                let (control2, PointKind::Cubic) = get(next)? else {
                    return Err(Stop::Invalid);
                };
                next += 1;
                if next >= end {
                    return pen.cubic_to(point, control2, start);
                }
                match get(next)? {
                    (_, PointKind::Conic) => return Err(Stop::Invalid),
                    (to, PointKind::On) => {
                        pen.cubic_to(point, control2, to)?;
                        next += 1;
                    }
                    // Between two pairs of control points the curve goes through the middle.
                    (to, PointKind::Cubic) => {
                        pen.cubic_to(point, control2, middle(control2, to))?;
                    }
                }
            }
        }
    }
    pen.line_to(start)
}
