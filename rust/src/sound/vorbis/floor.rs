//! The floor: a rough curve of how loud each frequency is.
//!
//! After `floor0.c`, `floor1.c` and `lsp.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD
//! licence.

use std::f64::consts::PI;
use std::sync::LazyLock;

use super::bits::{Bits, digits};
use super::codebook::{CodeTable, Codebook};

pub enum Floor {
    Filter(Filter),
    Lines(Lines),
}

/// What a block tells about the floor of a channel. Its memory is used for all blocks.
#[derive(Default)]
pub struct Shape {
    points: Vec<Height>,
    coefficients: Vec<f32>,
    loudness: f32,
}

impl Floor {
    pub fn read(bits: &mut Bits, books: &[Codebook]) -> Option<Self> {
        match bits.read(16)? {
            0 => Some(Self::Filter(Filter::read(bits, books)?)),
            1 => Some(Self::Lines(Lines::read(bits, books)?)),
            _ => None,
        }
    }

    /// Gets ready for blocks of these sizes.
    pub fn prepare(&mut self, block_sizes: [u16; 2]) {
        if let Self::Filter(filter) = self {
            filter.bands = block_sizes.map(|size| filter.bands_of(size / 2));
        }
    }

    /// `inverse1`: `None` if the channel is silent in this block.
    ///
    /// If the packet ends in the floor, the original may go on with a part of it. Nothing of that
    /// can be heard, because nothing else can be read then.
    pub fn read_shape(
        &self,
        bits: &mut Bits,
        books: &[CodeTable],
        shape: &mut Shape,
    ) -> Option<()> {
        match self {
            Self::Filter(filter) => filter.read_shape(bits, books, shape),
            Self::Lines(lines) => lines.read_shape(bits, books, shape),
        }
    }

    /// `inverse2`: makes the frequencies as loud as the shape says.
    pub fn apply(&self, shape: &mut Shape, is_long: bool, spectrum: &mut [f32]) {
        match self {
            Self::Filter(filter) => filter.apply(shape, is_long, spectrum),
            Self::Lines(lines) => lines.apply(&shape.points, spectrum),
        }
    }
}

/// Floor 0: the coefficients of a filter
pub struct Filter {
    order: usize,
    rate: u16,
    /// Count of the bands. They are as wide as the ear can tell them apart.
    band_count: u16,
    /// Digits of the loudness, and its largest value in decibels
    loudness_digits: u32,
    loudness: u32,
    books: Vec<usize>,
    /// The band of each frequency in short and in long blocks
    bands: [Vec<u16>; 2],
}

impl Filter {
    /// `floor0_unpack`
    fn read(bits: &mut Bits, books: &[Codebook]) -> Option<Self> {
        let (order, rate, band_count) = (bits.read(8)?, bits.read(16)?, bits.read(16)?);
        let (loudness_digits, loudness) = (bits.read(6)?, bits.read(8)?);
        if order == 0 || rate == 0 || band_count == 0 {
            return None;
        }
        let book_count = bits.read(4)? + 1;
        let filter_books = (0..book_count).map(|_| {
            let index = bits.index(8, books.len())?;
            let book = &books[index];
            (book.has_vectors() && book.dimensions > 0).then_some(index)
        });
        Some(Self {
            order: order as usize,
            rate: rate as u16,
            band_count: band_count as u16,
            loudness_digits,
            loudness,
            books: filter_books.collect::<Option<_>>()?,
            bands: Default::default(),
        })
    }

    /// `floor0_map_lazy_init`
    fn bands_of(&self, frequencies: u16) -> Vec<u16> {
        let bark = |frequency: f32| {
            let square = f64::from(frequency * frequency * 1.85e-8);
            let bark = f64::from(13.1f32) * f64::from(0.00074 * frequency).atan();
            let bark = bark + f64::from(2.24f32) * square.atan();
            bark + f64::from(1e-4 * frequency)
        };
        let highest = f32::from(self.rate) / 2.0;
        let scale = (f64::from(self.band_count) / bark(highest)) as f32;
        let band = |frequency: u16| {
            let frequency = highest / f32::from(frequencies) * f32::from(frequency);
            let band = (bark(frequency) * f64::from(scale)) as u16;
            band.min(self.band_count - 1)
        };
        (0..frequencies).map(band).collect()
    }

    /// `floor0_inverse1`
    fn read_shape(&self, bits: &mut Bits, books: &[CodeTable], shape: &mut Shape) -> Option<()> {
        if self.loudness_digits > 32 {
            // `oggpack_read` cannot do that, afterwards the packet is at its end.
            bits.skip(bits.rest() + 1)?;
        }
        let loudness = bits.read(self.loudness_digits)?;
        if loudness == 0 {
            return None;
        }
        let book = bits.read(digits(self.books.len() as u32))? as usize;
        let book = &books[*self.books.get(book)?];
        if book.dimensions() == 0 {
            // A damaged one, with which the original never comes to an end.
            return None;
        }
        let most = ((1u64 << self.loudness_digits) - 1) as f32;
        shape.loudness = loudness as f32 / most * self.loudness as f32;

        shape.coefficients.clear();
        shape.coefficients.resize(self.order, 0.0);
        if !book.is_empty() {
            let mut last = 0.0;
            for part in shape.coefficients.chunks_mut(book.dimensions()) {
                for (coefficient, value) in part.iter_mut().zip(book.read_vector(bits)?) {
                    *coefficient = value + last;
                }
                last = part[part.len() - 1];
            }
        }
        Some(())
    }

    /// `vorbis_lsp_to_curve`
    fn apply(&self, shape: &mut Shape, is_long: bool, spectrum: &mut [f32]) {
        let double_cosine = |angle: f32| 2.0 * f64::from(angle).cos() as f32;
        for coefficient in &mut shape.coefficients {
            *coefficient = double_cosine(*coefficient);
        }
        let step = (PI / f64::from(self.band_count)) as f32;
        let bands = &self.bands[usize::from(is_long)];
        let mut rest = spectrum;
        for bands in bands.chunk_by(|a, b| a == b) {
            let place = double_cosine(step * f32::from(bands[0]));
            let (mut p, mut q) = (0.5, 0.5);
            let (pairs, single) = shape.coefficients.as_chunks::<2>();
            for [first, second] in pairs {
                q *= place - first;
                p *= place - second;
            }
            // Both are squared, each with a factor.
            let (p, q) = if let [last] = single {
                q *= place - last;
                (p * (p * (4.0 - place * place)), q * q)
            } else {
                (p * (p * (2.0 - place)), q * (q * (2.0 + place)))
            };
            let decibels = f64::from(shape.loudness) / f64::from(p + q).sqrt();
            let factor = loudness_factor(decibels - f64::from(self.loudness));
            let part;
            (part, rest) = std::mem::take(&mut rest).split_at_mut(bands.len());
            part.iter_mut().for_each(|value| *value *= factor);
        }
    }
}

/// `fromdB`
fn loudness_factor(decibels: f64) -> f32 {
    (decibels * f64::from(0.115_129_25f32)).exp() as f32
}

/// The steps that a floor 1 has for the loudness: `FLOOR1_fromdB_LOOKUP`
static LOUDNESS: LazyLock<[f32; 256]> = LazyLock::new(|| {
    const RANGE: f64 = 140.0;
    let factor = |step: f64| ((step - 255.0) * RANGE / 256.0 * 0.115_129_25).exp() as f32;
    std::array::from_fn(|step| factor(step as f64))
});

/// Floor 1: lines between points
pub struct Lines {
    /// For each part the class of its points
    parts: Vec<usize>,
    classes: Vec<Class>,
    /// Factor for the heights of the points, and how many heights there are
    factor: i32,
    height_count: i32,
    points: Vec<Point>,
    /// The points after the first one from left to right
    order: Vec<usize>,
}

#[derive(Default)]
struct Class {
    point_count: usize,
    /// Digits of the choice among the books for one point
    choice_digits: u32,
    choice_book: usize,
    books: Vec<Option<usize>>,
}

/// A point of a floor 1, and the nearest ones on both sides of those that come before in the file
struct Point {
    x: i32,
    left: usize,
    right: usize,
}

#[derive(Clone, Copy)]
struct Height {
    y: i32,
    /// False if the point just lies on the line between its neighbours.
    is_corner: bool,
}

impl Lines {
    /// `floor1_unpack`
    fn read(bits: &mut Bits, books: &[Codebook]) -> Option<Self> {
        const MOST_POINTS: usize = 63 + 2;
        let part_count = bits.read(5)?;
        let parts = (0..part_count).map(|_| bits.index(4, 16));
        let parts = parts.collect::<Option<Vec<_>>>()?;
        let class_count = parts.iter().max().map_or(0, |&class| class + 1);
        let classes = (0..class_count).map(|_| Class::read(bits, books));
        let classes = classes.collect::<Option<Vec<_>>>()?;
        let factor = bits.read(2)? as i32 + 1;
        let digits = bits.read(4)?;
        let mut points = vec![0, 1 << digits];
        for &class in &parts {
            for _ in 0..classes[class].point_count {
                points.push(bits.read(digits)? as i32);
            }
            if points.len() > MOST_POINTS {
                return None;
            }
        }
        let mut order = (0..points.len()).collect::<Vec<_>>();
        order.sort_unstable_by_key(|&index| points[index]);
        if !order.is_sorted_by(|&a, &b| points[a] < points[b]) {
            return None;
        }
        order.remove(0);
        Some(Self {
            parts,
            classes,
            factor,
            height_count: [256, 128, 86, 64][factor as usize - 1],
            points: points_with_neighbours(&points),
            order,
        })
    }

    /// `floor1_inverse1`
    fn read_shape(&self, bits: &mut Bits, books: &[CodeTable], shape: &mut Shape) -> Option<()> {
        if !bits.is_set()? {
            return None;
        }
        let heights = &mut shape.points;
        heights.clear();
        let mut add = |y: u32| {
            heights.push(Height {
                y: y as i32,
                is_corner: true,
            });
        };
        for _ in 0..2 {
            add(bits.read(digits(self.height_count as u32 - 1))?);
        }
        for &class in &self.parts {
            let class = &self.classes[class];
            let mut choices = 0;
            if class.choice_digits > 0 {
                choices = books[class.choice_book].read(bits)?;
            }
            for _ in 0..class.point_count {
                let choice = choices & ((1 << class.choice_digits) - 1);
                choices >>= class.choice_digits;
                let book = class.books[choice as usize];
                add(book.map_or(Some(0), |book| books[book].read(bits))?);
            }
        }
        for (index, point) in self.points.iter().enumerate().skip(2) {
            let (left, right) = (heights[point.left], heights[point.right]);
            let (left_x, right_x) = (self.points[point.left].x, self.points[point.right].x);
            let off = (right.y - left.y).abs() * (point.x - left_x) / (right_x - left_x);
            let expected = left.y + if right.y < left.y { -off } else { off };
            let value = heights[index].y;
            heights[index] = if value == 0 {
                Height {
                    y: expected,
                    is_corner: false,
                }
            } else {
                heights[point.left].is_corner = true;
                heights[point.right].is_corner = true;
                let difference = difference(value, expected, self.height_count - expected);
                Height {
                    y: (expected + difference) & 0x7fff,
                    is_corner: true,
                }
            };
        }
        Some(())
    }

    /// `floor1_inverse2`
    fn apply(&self, heights: &[Height], spectrum: &mut [f32]) {
        let loudness = &*LOUDNESS;
        let height = |height: Height| (height.y * self.factor).clamp(0, 255);
        let (mut x, mut y) = (0, height(heights[0]));
        for &index in &self.order {
            if !heights[index].is_corner {
                continue;
            }
            let (next_x, next_y) = (self.points[index].x, height(heights[index]));
            if let Some(part) = spectrum.get_mut(x as usize..) {
                draw_line(part, next_x - x, y, next_y, loudness);
            }
            (x, y) = (next_x, next_y);
        }
        if let Some(rest) = spectrum.get_mut(x as usize..) {
            rest.iter_mut()
                .for_each(|value| *value *= loudness[y as usize]);
        }
    }
}

impl Class {
    fn read(bits: &mut Bits, books: &[Codebook]) -> Option<Self> {
        let point_count = bits.read(3)? as usize + 1;
        let choice_digits = bits.read(2)?;
        let choice_book = if choice_digits > 0 {
            bits.index(8, books.len())?
        } else {
            0
        };
        // 0 is none.
        let class_books = (0..1 << choice_digits).map(|_| bits.index(8, books.len() + 1));
        let class_books = class_books.map(|book| book.map(|book| book.checked_sub(1)));
        Some(Self {
            point_count,
            choice_digits,
            choice_book,
            books: class_books.collect::<Option<_>>()?,
        })
    }
}

/// `floor1_look`. The first two points are the ends.
fn points_with_neighbours(points: &[i32]) -> Vec<Point> {
    let neighbours = |(index, &x): (usize, &i32)| {
        let before = || (0..index).map(|index| (points[index], index));
        Point {
            x,
            left: before()
                .filter(|other| other.0 < x)
                .max()
                .map_or(0, |other| other.1),
            right: before()
                .filter(|other| other.0 > x)
                .min()
                .map_or(1, |other| other.1),
        }
    };
    points.iter().enumerate().map(neighbours).collect()
}

/// How far a point lies from the expected height, where `below` and `above` are the room on both
/// sides. While there is room on both, the numbers alternate between them.
fn difference(value: i32, below: i32, above: i32) -> i32 {
    if value >= 2 * below.min(above) {
        if above > below {
            value - below
        } else {
            above - value - 1
        }
    } else if value % 2 == 1 {
        -(value + 1) / 2
    } else {
        value / 2
    }
}

/// `render_line`: multiplies up to `width` values with the loudness on a line.
fn draw_line(spectrum: &mut [f32], width: i32, from: i32, to: i32, loudness: &[f32; 256]) {
    let (step, rest) = ((to - from) / width, ((to - from) % width).abs());
    let direction = if to < from { -1 } else { 1 };
    let (mut y, mut error) = (from, 0);
    for value in spectrum.iter_mut().take(width as usize) {
        *value *= loudness[y as usize & 0xff];
        error += rest;
        y += step;
        if error >= width {
            error -= width;
            y += direction;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bits::tests::Writer;
    use super::*;

    #[test]
    fn loudness_is_in_steps_of_decibels() {
        assert_eq!(LOUDNESS[0], 1.064_986_3e-7);
        assert_eq!(LOUDNESS[255], 1.0);
    }

    #[test]
    fn neighbours_are_the_nearest_of_those_before() {
        let points = points_with_neighbours(&[0, 128, 40, 100, 60]);
        let neighbours = points.iter().skip(2).map(|point| (point.left, point.right));
        assert!(neighbours.eq([(0, 1), (2, 1), (2, 3)]));
    }

    #[test]
    fn differences_alternate_while_there_is_room() {
        let values = [1, 2, 3, 4, 5, 6].map(|value| difference(value, 2, 10));
        assert_eq!(values, [-1, 1, -2, 2, 3, 4]);
        let values = [1, 2, 3, 4, 5].map(|value| difference(value, 9, 1));
        assert_eq!(values, [-1, -2, -3, -4, -5]);
    }

    #[test]
    fn lines_go_from_point_to_point() {
        let loudness = std::array::from_fn(|step| step as f32);
        let mut spectrum = [1.0; 6];
        draw_line(&mut spectrum, 4, 10, 3, &loudness);
        assert_eq!(spectrum, [10.0, 9.0, 7.0, 5.0, 1.0, 1.0]);
        draw_line(&mut spectrum[..2], 4, 0, 200, &loudness);
        assert_eq!(spectrum[..2], [0.0, 450.0]);
    }

    /// Ends at 0 and 8 and one point at 4 without a book.
    #[test]
    fn floor_of_lines_is_applied() {
        let mut writer = Writer::default();
        writer.put(1, 16).put(1, 5).put(0, 4);
        writer.put(0, 3).put(0, 2).put(0, 8);
        writer.put(3, 2).put(3, 4).put(4, 3);
        let floor = Floor::read(&mut Bits::new(&writer.bytes), &[]).unwrap();
        let mut writer = Writer::default();
        writer.put(1, 1).put(10, 6).put(60, 6);
        let mut shape = Shape::default();
        let mut bits = Bits::new(&writer.bytes);
        assert!(floor.read_shape(&mut bits, &[], &mut shape).is_some());
        let mut spectrum = [1.0; 10];
        floor.apply(&mut shape, false, &mut spectrum);
        let expected = [40, 65, 90, 115, 140, 165, 190, 215, 240, 240];
        assert_eq!(spectrum, expected.map(|step| LOUDNESS[step]));
        assert!(floor.read_shape(&mut bits, &[], &mut shape).is_none());
    }
}
