//! Fading the screen in and out: the drawing of `src/transition.cpp`. When it begins and ends,
//! and all that is random in it, is in `engine::transition`.

use std::f64::consts::PI;

use crate::engine::flash;
use crate::engine::game::Game;
use crate::engine::transition::Type;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;

/// Width and height of a random block (`size_random_blocks`)
pub const BLOCK: i32 = 4;

#[derive(Default)]
pub struct TransitionImages {
    /// The screen before the transition: for a transition that shows it, what the player saw
    /// last, else the scene without what is above the transition
    pub screen1: Option<Bitmap>,
    /// The screen after it, black if it is erased
    pub screen2: Option<Bitmap>,
    pub blocks: Option<Blocks>,
    /// The point that a zoom goes to
    pub zoom_position: (i32, i32),
    /// For each size of the squares of a mosaic, where they begin
    pub mosaic_offsets: Vec<i32>,
}

/// Blocks of `screen2` that appear one after the other
pub struct Blocks {
    /// Numbers of the blocks from left to right and from top to bottom
    pub order: Vec<u32>,
    /// How many are in `image`
    count: usize,
    image: Bitmap,
}

impl Blocks {
    /// `None` if there is no image of this size.
    pub fn new(width: i32, height: i32, order: Vec<u32>) -> Option<Self> {
        Some(Self {
            order,
            count: 0,
            image: Bitmap::new(width, height, true)?,
        })
    }

    /// Adds blocks of the screen until there are `count`. `width` is that of the display, which
    /// can be another one.
    fn add(&mut self, screen: &Bitmap, width: i32, count: usize) {
        let columns = (width / BLOCK).max(1) as u32;
        let new = { self.order.iter() }.take(count).skip(self.count);
        for &block in new {
            let (x, y) = ((block % columns) as i32, (block / columns) as i32);
            let rect = Rect::new(x * BLOCK, y * BLOCK, BLOCK, BLOCK);
            (self.image).blit(rect.x, rect.y, screen, &rect, Opacity::OPAQUE);
        }
        self.count = count;
    }
}

impl TransitionImages {
    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let transition = &game.transition;
        // It also exists if only flashes come after a screen that was dark already
        let Some(screen1) = self.screen1.as_ref().filter(|_| transition.is_active()) else {
            return;
        };
        if transition.flash_iterations > 0 {
            let color = flash::color(transition.flash_color, transition.flash_level);
            return dst.blend_blit(0, 0, screen1, &screen1.rect(), color, Opacity::OPAQUE);
        }
        let Some(screen2) = &self.screen2 else {
            return;
        };

        let (w, h) = (dst.width(), dst.height());
        let frame = transition.current_frame;
        // Only cuts are that short
        let last = (transition.total_frames - 1).max(1);
        let whole = Rect::new(0, 0, w, h);
        // These are drawn with the frames backwards and the screens swapped
        let is_backwards = matches!(
            transition.kind,
            Type::VerticalCombine
                | Type::HorizontalCombine
                | Type::CrossCombine
                | Type::ZoomOut
                | Type::MosaicIn
                | Type::WaveIn
        );
        let (from, to, step) = match is_backwards {
            true => (screen2, screen1, last - frame),
            false => (screen1, screen2, frame),
        };
        // How far a part has moved that comes to this length in the last frame. Each division
        // rounds to 0, so the order of the operations matters
        let moved = |length: i32| length * step / last;

        match transition.kind {
            Type::FadeIn | Type::FadeOut => {
                slide(dst, from, 0, 0);
                let opacity = 255 * (frame + 1) / (last - 1).max(1);
                dst.blit(0, 0, to, &to.rect(), Opacity::new(opacity));
            }
            Type::RandomBlocks | Type::RandomBlocksDown | Type::RandomBlocksUp => {
                slide(dst, from, 0, 0);
                if let Some(blocks) = &mut self.blocks {
                    let count = blocks.order.len() * (frame + 1).max(0) as usize / last as usize;
                    blocks.add(to, w, count);
                    slide(dst, &blocks.image, 0, 0);
                }
            }
            Type::BlindOpen => {
                let open = (frame + 5) / 5;
                for y in (0..h / 8).map(|row| row * 8) {
                    show(dst, from, 0, y, w, 8 - open);
                    show(dst, to, 0, y + 8 - open, w, open);
                }
            }
            Type::BlindClose => {
                let closed = (frame + 5) / 5;
                for y in (0..h / 8).map(|row| row * 8) {
                    show(dst, from, 0, y + closed, w, 8 - closed);
                    show(dst, to, 0, y, w, closed);
                }
            }
            Type::VerticalStripesIn | Type::VerticalStripesOut => {
                for y in (0..last - (frame + 1)).map(|row| row * 6) {
                    show(dst, from, 0, y + 3, w, 3);
                    show(dst, from, 0, h - y, w, 3);
                }
                for y in (0..frame + 1).map(|row| row * 6) {
                    show(dst, to, 0, y, w, 3);
                    show(dst, to, 0, h - 3 - y, w, 3);
                }
            }
            Type::HorizontalStripesIn | Type::HorizontalStripesOut => {
                for x in (0..last - (frame + 1)).map(|column| column * 8) {
                    show(dst, from, x + 4, 0, 4, h);
                    show(dst, from, w - x, 0, 4, h);
                }
                for x in (0..frame + 1).map(|column| column * 8) {
                    show(dst, to, x, 0, 4, h);
                    show(dst, to, w - 4 - x, 0, 4, h);
                }
            }
            Type::BorderToCenterIn | Type::BorderToCenterOut => {
                slide(dst, to, 0, 0);
                let (x, y) = (moved(w / 2), moved(h / 2));
                show(dst, from, x, y, w - moved(w), h - moved(h));
            }
            Type::CenterToBorderIn | Type::CenterToBorderOut => {
                slide(dst, from, 0, 0);
                let (x, y) = (w / 2 - moved(w / 2), h / 2 - moved(h / 2));
                show(dst, to, x, y, moved(w), moved(h));
            }
            Type::ScrollUpIn | Type::ScrollUpOut => {
                slide(dst, from, 0, moved(-h));
                slide(dst, to, 0, h - moved(h));
            }
            Type::ScrollDownIn | Type::ScrollDownOut => {
                slide(dst, from, 0, moved(h));
                slide(dst, to, 0, -h + moved(h));
            }
            Type::ScrollLeftIn | Type::ScrollLeftOut => {
                slide(dst, from, moved(-w), 0);
                slide(dst, to, w - moved(w), 0);
            }
            Type::ScrollRightIn | Type::ScrollRightOut => {
                slide(dst, from, moved(w), 0);
                slide(dst, to, -w + moved(w), 0);
            }
            Type::VerticalCombine | Type::VerticalDivision => {
                let (top, bottom) = (moved(-(h / 2)), h / 2 + moved(h / 2));
                for (y, half) in [(top, 0), (bottom, h / 2)] {
                    let rect = Rect::new(0, half, w, h / 2);
                    dst.blit(0, y, from, &rect, Opacity::OPAQUE);
                }
                show(dst, to, 0, h / 2 - moved(h / 2), w, moved(h));
            }
            Type::HorizontalCombine | Type::HorizontalDivision => {
                let (left, right) = (moved(-(w / 2)), w / 2 + moved(w / 2));
                for (x, half) in [(left, 0), (right, w / 2)] {
                    let rect = Rect::new(half, 0, w / 2, h);
                    dst.blit(x, 0, from, &rect, Opacity::OPAQUE);
                }
                show(dst, to, w / 2 - moved(w / 2), 0, moved(w), h);
            }
            Type::CrossCombine | Type::CrossDivision => {
                let (left, right) = (moved(-(w / 2)), w / 2 + moved(w / 2));
                let (top, bottom) = (moved(-(h / 2)), h / 2 + moved(h / 2));
                for (x, half_x) in [(left, 0), (right, w / 2)] {
                    for (y, half_y) in [(top, 0), (bottom, h / 2)] {
                        let rect = Rect::new(half_x, half_y, w / 2, h / 2);
                        dst.blit(x, y, from, &rect, Opacity::OPAQUE);
                    }
                }
                let (x, y) = (w / 2 - moved(w / 2), h / 2 - moved(h / 2));
                show(dst, to, x, 0, moved(w), y);
                show(dst, to, x, bottom, moved(w), bottom);
                show(dst, to, 0, y, w, moved(h));
            }
            Type::ZoomIn | Type::ZoomOut => {
                let step = step.min(last - 1);
                let (x, width) = zoom_range(w, self.zoom_position.0, step, last);
                let (y, height) = zoom_range(h, self.zoom_position.1, step, last);
                let part = Rect::new(x, y, width, height);
                dst.stretch_blit(&whole, from, &part, Opacity::OPAQUE);
            }
            Type::MosaicIn | Type::MosaicOut => {
                let offset = self.mosaic_offsets.get(step.max(0) as usize);
                draw_mosaic(dst, from, step + 1, offset.copied().unwrap_or(0));
            }
            Type::WaveIn | Type::WaveOut => {
                let depth = step + 1;
                let phase = f64::from(depth * 5) * PI / f64::from(last) + PI;
                dst.fill_rect(&whole, Color::new(0, 0, 0, 255));
                let (zoom, rect) = ((1.0, 1.0), from.rect());
                dst.waver_blit((0, 0), zoom, from, &rect, depth, phase, Opacity::OPAQUE);
            }
            Type::CutIn => slide(dst, to, 0, 0),
            Type::CutOut => slide(dst, from, 0, 0),
            Type::None => {}
        }
    }
}

/// Draws a whole screen. It is smaller than `dst` when the logo of the program makes place for a
/// small game, and the rest of `dst` stays as it is then.
fn slide(dst: &mut Bitmap, screen: &Bitmap, x: i32, y: i32) {
    dst.blit(x, y, screen, &screen.rect(), Opacity::OPAQUE);
}

/// Draws a part of a screen at its own place.
fn show(dst: &mut Bitmap, screen: &Bitmap, x: i32, y: i32, width: i32, height: i32) {
    let rect = Rect::new(x, y, width, height);
    dst.blit(x, y, screen, &rect, Opacity::OPAQUE);
}

/// Start and length of the part of a screen that fills all of it during a zoom, for one
/// direction. `center` is the point where it ends.
fn zoom_range(length: i32, center: i32, step: i32, last: i32) -> (i32, i32) {
    let (min, max) = (length / 4, length * 3 / 4);
    let start = center.min(max).max(min) * step / last;
    let size = length * (last - step) / last;
    // Near an edge the part first stays at the edge and leaves it in this step
    let (is_after, leaves_edge) = if center < min {
        (false, last - last * center / min)
    } else if center > max {
        (true, last * (center - max) / (length - max))
    } else {
        return (start, size);
    };
    if leaves_edge == 0 || step <= 0 {
        return (start, size);
    }
    let start = if step < leaves_edge {
        if is_after { length - size } else { 0 }
    } else {
        let edge_start = start * leaves_edge / step;
        let edge_size = length * (last - leaves_edge) / last;
        match is_after {
            true => start + length - edge_start - edge_size,
            false => start - edge_start,
        }
    };
    (start, size)
}

/// Each square with the color of one of its pixels. The squares begin `offset` pixels before
/// the corner of the screen, moved by the half of their size.
fn draw_mosaic(dst: &mut Bitmap, screen: &Bitmap, size: i32, offset: i32) {
    let (width, height) = (dst.width() as usize, dst.height() as usize);
    // The original reads what is behind a screen that is smaller than the display
    let is_smaller = screen.width() < dst.width() || screen.height() < dst.height();
    if is_smaller || size <= 0 || width == 0 {
        return;
    }
    let half = size / 2;
    // The pixel of the screen for a column or row
    let source = |place: usize, length: usize| {
        let square = (place as i32 + offset + half) / size;
        (square * size - half).clamp(0, length as i32 - 1) as usize
    };
    let mut last_row = None;
    for row in 0..height {
        let source_row = source(row, height);
        let start = row * width;
        if last_row == Some(source_row) {
            (dst.pixels_mut()).copy_within(start - width..start, start);
            continue;
        }
        last_row = Some(source_row);
        let from = &screen.pixels()[source_row * screen.width() as usize..][..width];
        let to = &mut dst.pixels_mut()[start..][..width];
        let mut column = 0;
        while column < width {
            // Up to where the next square begins
            let count = size - (column as i32 + offset + half) % size;
            let end = (column + count as usize).min(width);
            to[column..end].fill(from[source(column, width)]);
            column = end;
        }
    }
}
