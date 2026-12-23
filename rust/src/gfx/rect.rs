//! Rectangles: `src/rect.cpp`. Sums wrap around as they do in the original.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// First column to the right of the rectangle.
    pub fn right(&self) -> i32 {
        self.x.wrapping_add(self.width)
    }

    /// First row below the rectangle.
    pub fn bottom(&self) -> i32 {
        self.y.wrapping_add(self.height)
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Whether no part of the rectangle is inside of `bounds`.
    pub fn is_out_of_bounds(&self, bounds: &Rect) -> bool {
        self.is_empty()
            || self.x >= bounds.right()
            || self.y >= bounds.bottom()
            || self.right() <= bounds.x
            || self.bottom() <= bounds.y
    }

    /// Cuts the rectangle to an image of the given size. Unlike [`Rect::adjust`]
    /// this leaves the size as it is when the rectangle starts outside of the image.
    pub fn adjust_to_size(&mut self, width: i32, height: i32) {
        if self.x < 0 {
            self.width = self.width.wrapping_add(self.x);
            self.x = 0;
        }
        if self.y < 0 {
            self.height = self.height.wrapping_add(self.y);
            self.y = 0;
        }
        if self.x < width && self.y < height {
            if width < self.right() {
                self.width = width - self.x;
            }
            if height < self.bottom() {
                self.height = height - self.y;
            }
        }
    }

    /// Cuts the rectangle to the part inside of `bounds`. Width or height are
    /// negative when nothing is left.
    pub fn adjust(&mut self, bounds: &Rect) {
        if self.x < bounds.x {
            self.width = self.right().wrapping_sub(bounds.x);
            self.x = bounds.x;
        }
        if self.y < bounds.y {
            self.height = self.bottom().wrapping_sub(bounds.y);
            self.y = bounds.y;
        }
        if bounds.right() < self.right() {
            self.width = bounds.right().wrapping_sub(self.x);
        }
        if bounds.bottom() < self.bottom() {
            self.height = bounds.bottom().wrapping_sub(self.y);
        }
    }

    /// The part of `part` inside of this rectangle. `part` is relative to its corner.
    pub fn sub_rect(&self, part: &Rect) -> Rect {
        let mut rect = Rect {
            x: part.x.wrapping_add(self.x),
            y: part.y.wrapping_add(self.y),
            ..*part
        };
        rect.adjust(self);
        rect
    }

    /// Cuts `src` to `bounds` and changes `dst` in the same way. Returns
    /// whether something is left.
    pub fn adjust_pair(src: &mut Rect, dst: &mut Rect, bounds: &Rect) -> bool {
        let old = *src;
        src.adjust(bounds);
        dst.x = dst.x.wrapping_add(src.x.wrapping_sub(old.x));
        dst.y = dst.y.wrapping_add(src.y.wrapping_sub(old.y));
        dst.width = src.width;
        dst.height = src.height;
        !src.is_empty()
    }
}
