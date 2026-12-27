//! Windows: `src/window.cpp` and `window_base.cpp`.
//!
//! A window belongs to the state of its scene (`WindowMessage`, `TitleWindow`, ...), which
//! has a `Window` for what is drawn. The caller of [`Window::new`] puts it on the list.

use std::cell::RefCell;
use std::f64::consts::FRAC_PI_2;
use std::rc::{Rc, Weak};

use super::cache;
use super::list::{Z, priority};
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::opacity::Opacity;
use crate::gfx::rect::Rect;
use crate::lcf;

pub struct Window {
    pub z: Z,
    pub visible: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// How far the contents are scrolled
    pub ox: i32,
    pub oy: i32,
    /// Between the edge and the contents
    pub border_x: i32,
    pub border_y: i32,
    pub opacity: i32,
    pub frame_opacity: i32,
    pub back_opacity: i32,
    pub contents_opacity: i32,
    /// Its cursor blinks. The keys go to it.
    pub active: bool,
    /// The arrow at the bottom blinks: the window waits for a button.
    pub pause: bool,
    /// The place of the cursor in the contents, empty without one
    pub cursor_rect: Rect,
    pub up_arrow: bool,
    pub down_arrow: bool,
    pub left_arrow: bool,
    pub right_arrow: bool,
    pub animate_arrows: bool,
    /// `SetBackgroundAlpha`
    pub background_alpha: bool,
    /// `SetBackgroundPreserveTransparentColor`
    pub keep_background: bool,
    /// The background is stretched, not repeated.
    pub stretch: bool,
    /// `IsSystemGraphicUpdateAllowed` is false: the window keeps the system graphic and the
    /// stretching that it was made with.
    pub keeps_system_graphic: bool,
    pub contents: Option<Bitmap>,
    /// Taken again in each update
    pub windowskin: Rc<Bitmap>,
    /// `SetClipRect` while it is drawn: rows at the top and at the bottom of the screen that
    /// the window leaves alone.
    pub margins: Option<(i32, i32)>,

    closing: bool,
    /// Frames until the window is open or closed
    animation_frames: i32,
    /// Half of the height that is visible while it opens or closes
    animation_count: f64,
    animation_increment: f64,
    movement: Option<Movement>,
    cursor_frame: i32,
    arrow_frame: i32,
    parts: RefCell<Parts>,
}

/// `InitMovement`
struct Movement {
    from: (i32, i32),
    to: (i32, i32),
    frame: i32,
    frames: i32,
}

/// `arrow_animation_frames`
pub const ARROW_FRAMES: i32 = 20;

/// Images made of the windowskin. They are made when they are drawn for the first time.
#[derive(Default)]
struct Parts {
    background: Made<Bitmap>,
    frame: Made<Frame>,
    /// Bright and dark
    cursor: Made<[Bitmap; 2]>,
}

/// The borders with the corners
struct Frame {
    up: Bitmap,
    down: Bitmap,
    /// Not for windows without space between the corners
    sides: Option<[Bitmap; 2]>,
}

/// Something with what it was made of
struct Made<T>(Option<(Source, T)>);

struct Source {
    /// Does not count as a use of the image for the cache.
    windowskin: Weak<Bitmap>,
    width: i32,
    height: i32,
    /// Only for the background: `stretch` and `background_alpha`
    kind: (bool, bool),
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.windowskin.ptr_eq(&other.windowskin)
            && (self.width, self.height, self.kind) == (other.width, other.height, other.kind)
    }
}

impl<T> Default for Made<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Made<T> {
    /// The old one, or a new one if it has to be made of something else now.
    fn get(&mut self, source: Source, make: impl FnOnce() -> Option<T>) -> Option<&T> {
        if self.0.as_ref().is_none_or(|(old, _)| *old != source) {
            self.0 = make().map(|new| (source, new));
        }
        self.0.as_ref().map(|(_, made)| made)
    }
}

impl Window {
    /// The constructor of `Window_Base`
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            z: priority::WINDOW,
            visible: true,
            x,
            y,
            width,
            height,
            ox: 0,
            oy: 0,
            border_x: 8,
            border_y: 8,
            opacity: 255,
            frame_opacity: 255,
            back_opacity: 255,
            contents_opacity: 255,
            active: true,
            pause: false,
            cursor_rect: Rect::default(),
            up_arrow: false,
            down_arrow: false,
            left_arrow: false,
            right_arrow: false,
            animate_arrows: false,
            background_alpha: false,
            keep_background: game.env.is_rpg2k(),
            stretch: is_stretched(game),
            contents: None,
            windowskin: cache::system_or_black(game, false),
            keeps_system_graphic: false,
            margins: None,
            closing: false,
            animation_frames: 0,
            animation_count: 0.0,
            animation_increment: 0.0,
            movement: None,
            cursor_frame: 0,
            arrow_frame: 0,
            parts: RefCell::default(),
        }
    }

    /// `SetContents` with an empty image
    pub fn create_contents(&mut self, width: i32, height: i32) {
        // `None` only for a size that no window has
        self.contents = Bitmap::new(width, height, true);
    }

    /// Contents that fill the window
    pub fn create_full_contents(&mut self) {
        self.create_contents(self.width - 16, self.height - 16);
    }

    pub fn clear_contents(&mut self) {
        if let Some(contents) = &mut self.contents {
            contents.clear();
        }
    }

    /// Width and height
    pub fn contents_size(&self) -> (i32, i32) {
        let contents = self.contents.as_ref();
        contents.map_or((0, 0), |contents| (contents.width(), contents.height()))
    }

    /// `contents->TextDraw`: `color` is one of the system graphic. For [`Align::Right`] the text
    /// ends at `at`. Returns its width.
    pub fn draw_text(
        &mut self,
        game: &Game,
        at: (i32, i32),
        color: i32,
        text: &str,
        align: Align,
    ) -> i32 {
        let font = Font::current(&game.env, &game.system.data);
        // Not the windowskin: that can be one with another background
        let system = cache::system_or_black(game, false);
        let Some(contents) = &mut self.contents else {
            return 0;
        };
        let text = text_draw::resolve_symbols(game, text);
        text_draw::draw(contents, at, &font, (&system, color), &text, align).0
    }

    /// `contents->TextDraw` with a rectangle, in which the text is aligned. Returns its width.
    pub fn draw_text_in(
        &mut self,
        game: &Game,
        rect: Rect,
        color: i32,
        text: &str,
        align: Align,
    ) -> i32 {
        let font = Font::current(&game.env, &game.system.data);
        let text = text_draw::resolve_symbols(game, text);
        let free = rect.width - text_draw::size(&font, &text).width;
        let x = match align {
            Align::Left => rect.x,
            Align::Center => rect.x + free / 2,
            Align::Right => rect.x + free,
        };
        self.draw_text(game, (x, rect.y), color, &text, Align::Left)
    }

    /// `IsOpeningOrClosing`
    pub fn is_animated(&self) -> bool {
        self.animation_frames > 0
    }

    pub fn is_closing(&self) -> bool {
        self.animation_frames > 0 && self.closing
    }

    /// `SetOpenAnimation`: 0 frames for at once.
    pub fn open(&mut self, frames: i32) {
        self.closing = false;
        self.visible = true;
        self.animation_frames = frames.max(0);
        if frames > 0 {
            self.animation_count = 0.0;
            self.animation_increment = f64::from(self.height) / 2.0 / f64::from(frames);
        }
    }

    /// `SetCloseAnimation`
    pub fn close(&mut self, frames: i32) {
        if frames > 0 {
            self.closing = true;
            self.animation_frames = frames;
            self.animation_count = f64::from(self.height) / 2.0;
            self.animation_increment = -self.animation_count / f64::from(frames);
        } else {
            self.visible = false;
        }
    }

    /// `InitMovement`: moves in so many frames. False if it is there already.
    pub fn start_movement(&mut self, from: (i32, i32), to: (i32, i32), frames: i32) -> bool {
        (self.x, self.y) = from;
        self.movement = (from != to && frames > 0).then_some(Movement {
            from,
            to,
            frame: 0,
            frames,
        });
        from != to
    }

    /// `IsMovementActive`: still for one frame after the window has come to its place
    pub fn is_moving(&self) -> bool {
        self.movement.is_some()
    }

    fn update_movement(&mut self) {
        let Some(movement) = &mut self.movement else {
            return;
        };
        movement.frame += 1;
        let Movement {
            from,
            to,
            frame,
            frames,
        } = *movement;
        if frame > frames {
            (self.x, self.y) = to;
            self.movement = None;
        } else {
            self.x = from.0 + (to.0 - from.0) * frame / frames;
            self.y = from.1 + (to.1 - from.1) * frame / frames;
        }
    }

    pub fn set_pause(&mut self, pause: bool) {
        self.pause = pause;
        self.arrow_frame = 0;
    }

    /// `Window_Base::Update`, once in each frame of the scene
    pub fn update(&mut self, game: &Game) {
        self.update_animation();
        if !self.is_closing() && !self.keeps_system_graphic {
            self.windowskin = cache::system_or_black(game, self.keep_background);
            self.stretch = is_stretched(game);
        }
        self.update_movement();
    }

    /// `Window::Update`
    pub fn update_animation(&mut self) {
        if self.active {
            self.cursor_frame = (self.cursor_frame + 1) % 21;
            if self.pause || self.animate_arrows {
                self.arrow_frame = (self.arrow_frame + 1) % (ARROW_FRAMES * 2);
            }
        }
        if self.animation_frames > 0 {
            self.animation_frames -= 1;
            self.animation_count += self.animation_increment;
            if self.closing && self.animation_frames == 0 {
                self.visible = false;
                self.closing = false;
            }
        }
    }

    /// It has no access to the game: `update` has taken over all it needs.
    pub fn draw(&self, dst: &mut Bitmap) {
        let Some((top, bottom)) = self.margins else {
            return self.draw_all(dst);
        };
        let (width, height) = (dst.width(), dst.height());
        // Most windows of a list do not reach there
        let is_reached = |(y, rows): &(i32, i32)| self.y < y + rows && self.y + self.height > *y;
        let rows = [(0, top), (height - bottom, bottom)];
        let rows = rows.into_iter().filter(is_reached);
        let kept: Vec<_> = rows
            .filter_map(|(y, rows)| {
                let rows = Rect::new(0, y, width, rows);
                Bitmap::from_part(dst, &rows, dst.is_transparent()).map(|part| (y, part))
            })
            .collect();
        self.draw_all(dst);
        for (y, part) in kept {
            dst.blit_fast(0, y, &part, &part.rect(), Opacity::OPAQUE);
        }
    }

    fn draw_all(&self, dst: &mut Bitmap) {
        let (x, y, width, height) = (self.x, self.y, self.width, self.height);
        if width <= 0 || height <= 0 {
            return;
        }
        if x < -width || x > dst.width() || y < -height || y > dst.height() {
            return;
        }
        let mut parts = self.parts.borrow_mut();
        let opacity = self.back_opacity * self.opacity / 255;
        if width > 4 && height > 4 && opacity > 0 {
            self.draw_background(dst, &mut parts.background, Opacity::new(opacity));
        }
        if self.opacity > 0 {
            let opacity = Opacity::new(self.frame_opacity * self.opacity / 255);
            self.draw_frame(dst, &mut parts.frame, opacity);
        }
        // An animation shows no contents
        if self.animation_frames == 0 {
            self.draw_cursor(dst, &mut parts.cursor);
            self.draw_contents(dst);
        }
        self.draw_arrows(dst);
    }

    fn source(&self, width: i32, height: i32) -> Source {
        Source {
            windowskin: Rc::downgrade(&self.windowskin),
            width,
            height,
            kind: (false, false),
        }
    }

    fn draw_background(&self, dst: &mut Bitmap, made: &mut Made<Bitmap>, opacity: Opacity) {
        let source = Source {
            kind: (self.stretch, self.background_alpha),
            ..self.source(self.width, self.height)
        };
        let make = || {
            let mut bitmap = Bitmap::new(self.width, self.height, self.background_alpha)?;
            let (whole, pattern) = (bitmap.rect(), Rect::new(0, 0, 32, 32));
            if self.stretch {
                bitmap.stretch_blit(&whole, &self.windowskin, &pattern, Opacity::OPAQUE);
            } else {
                let skin = &self.windowskin;
                bitmap.tiled_blit((0, 0), &pattern, skin, &whole, Opacity::OPAQUE);
            }
            Some(bitmap)
        };
        let Some(background) = made.get(source, make) else {
            return;
        };
        let rect = if self.animation_frames > 0 {
            // From the middle to both sides
            let half = self.animation_count as i32;
            Rect::new(0, self.height / 2 - half, self.width, half * 2)
        } else {
            background.rect()
        };
        dst.blit(self.x, self.y + rect.y, background, &rect, opacity);
    }

    fn draw_frame(&self, dst: &mut Bitmap, made: &mut Made<Frame>, opacity: Opacity) {
        let (x, y, width, height) = (self.x, self.y, self.width, self.height);
        let source = self.source(width, height);
        let make = || Frame::new(&self.windowskin, width, height);
        let Some(Frame { up, down, sides }) = made.get(source, make) else {
            return;
        };
        if self.animation_frames == 0 {
            dst.blit(x, y, up, &up.rect(), opacity);
            dst.blit(x, y + height - 8, down, &down.rect(), opacity);
            if let Some([left, right]) = sides {
                dst.blit(x, y + 8, left, &left.rect(), opacity);
                dst.blit(x + width - 8, y + 8, right, &right.rect(), opacity);
            }
            return;
        }
        let half = self.animation_count as i32;
        let middle = y + height / 2;
        if half > 8 {
            let rect = Rect::new(0, height / 2 - half, 8, half * 2 - 16);
            if let Some([left, right]) = sides {
                dst.blit(x, y + 8 + rect.y, left, &rect, opacity);
                dst.blit(x + width - 8, y + 8 + rect.y, right, &rect, opacity);
            }
            dst.blit(x, middle - half, up, &up.rect(), opacity);
            dst.blit(x, middle + half - 8, down, &down.rect(), opacity);
        } else {
            let rect = Rect::new(0, 0, width, half);
            dst.blit(x, middle - half, up, &rect, opacity);
            let rect = Rect::new(0, 8 - half, width, half);
            dst.blit(x, middle, down, &rect, opacity);
        }
    }

    fn draw_cursor(&self, dst: &mut Bitmap, made: &mut Made<[Bitmap; 2]>) {
        let cursor = &self.cursor_rect;
        if self.width < 16 || self.height <= 16 || cursor.width <= 4 || cursor.height <= 4 {
            return;
        }
        let source = self.source(cursor.width, cursor.height);
        let make = || {
            let of = |column| cursor_image(&self.windowskin, column, cursor.width, cursor.height);
            Some([of(64)?, of(96)?])
        };
        let Some([bright, dark]) = made.get(source, make) else {
            return;
        };
        let (x, y) = (cursor.x + self.border_x, cursor.y + self.border_y);
        let rect = Rect::new(
            -x.min(0),
            -y.min(0),
            cursor.width.min(self.width - cursor.x + self.border_x),
            cursor.height.min(self.height - cursor.y + self.border_y),
        );
        let image = if self.cursor_frame <= 10 {
            bright
        } else {
            dark
        };
        dst.blit(self.x + x, self.y + y, image, &rect, Opacity::OPAQUE);
    }

    fn draw_contents(&self, dst: &mut Bitmap) {
        let Some(contents) = &self.contents else {
            return;
        };
        let (ox, oy) = (self.ox, self.oy);
        let width = self.width - 2 * self.border_x;
        let height = self.height - 2 * self.border_y;
        if width <= 0 || height <= 0 || -ox >= width || -oy >= height {
            return;
        }
        let rect = Rect::new(
            ox.max(0),
            oy.max(0),
            width.min(width + ox),
            height.min(height + oy),
        );
        let (x, y) = (self.x + self.border_x, self.y + self.border_y);
        let opacity = Opacity::new(self.contents_opacity);
        dst.blit(x.max(x - ox), y.max(y - oy), contents, &rect, opacity);
    }

    fn draw_arrows(&self, dst: &mut Bitmap) {
        const UP: Rect = Rect::new(40, 8, 16, 8);
        const DOWN: Rect = Rect::new(40, 16, 16, 8);
        let blinks = self.arrow_frame < ARROW_FRAMES && self.animation_frames == 0;
        let is_shown = |arrow: bool| arrow && (blinks || !self.animate_arrows);
        let skin = &self.windowskin;
        let (right, bottom) = (self.x + self.width, self.y + self.height);
        let (middle_x, middle_y) = (self.x + self.width / 2, self.y + self.height / 2);
        if (self.pause && blinks) || is_shown(self.down_arrow) {
            dst.blit(middle_x - 8, bottom - 8, skin, &DOWN, Opacity::OPAQUE);
        }
        if is_shown(self.up_arrow) {
            dst.blit(middle_x - 8, self.y, skin, &UP, Opacity::OPAQUE);
        }
        let mut draw_turned = |x, arrow| {
            dst.rotate_zoom_opacity_blit(
                (x, middle_y - 8),
                (16, 0),
                skin,
                arrow,
                -FRAC_PI_2,
                (1.0, 1.0),
                Opacity::OPAQUE,
            );
        };
        if is_shown(self.right_arrow) {
            draw_turned(right - 8, &DOWN);
        }
        if is_shown(self.left_arrow) {
            draw_turned(self.x, &UP);
        }
    }
}

impl Frame {
    /// `RefreshFrame`: the frame is in the windowskin at 32, 0 and has 32x32 pixels.
    fn new(skin: &Bitmap, width: i32, height: i32) -> Option<Self> {
        // The upper or the lower border, 8 pixels high
        let horizontal = |y| {
            let mut bitmap = Bitmap::new(width, 8, true)?;
            let middle = Rect::new(8, 0, (width - 16).max(1), 8);
            let pattern = Rect::new(40, y, 16, 8);
            bitmap.tiled_blit((8, 0), &pattern, skin, &middle, Opacity::OPAQUE);
            for (x, column) in [(0, 32), (width - 8, 56)] {
                let corner = Rect::new(column, y, 8, 8);
                bitmap.blit(x, 0, skin, &corner, Opacity::OPAQUE);
            }
            Some(bitmap)
        };
        let vertical = |column| {
            let mut bitmap = Bitmap::new(8, height - 16, true)?;
            let (whole, pattern) = (bitmap.rect(), Rect::new(column, 8, 8, 16));
            bitmap.tiled_blit((0, 8), &pattern, skin, &whole, Opacity::OPAQUE);
            Some(bitmap)
        };
        Some(Self {
            up: horizontal(0)?,
            down: horizontal(24)?,
            sides: match height > 16 {
                true => Some([vertical(32)?, vertical(56)?]),
                false => None,
            },
        })
    }
}

/// `RefreshCursor` with the one that is at `column` in the windowskin
fn cursor_image(skin: &Bitmap, column: i32, width: i32, height: i32) -> Option<Bitmap> {
    let mut bitmap = Bitmap::new(width, height, true)?;
    let (right, bottom) = (width - 8, height - 8);
    let (inner_width, inner_height) = (width - 16, height - 16);
    // Borders: the part of the cursor, where the pattern begins, and where it goes
    for ((x, y, w, h), origin, to) in [
        ((8, 0, 16, 8), (8, 0), (8, 0, inner_width, 8)),
        ((8, 24, 16, 8), (8, 0), (8, bottom, inner_width, 8)),
        ((0, 8, 8, 16), (0, 8), (0, 8, 8, inner_height)),
        ((24, 8, 8, 16), (0, 8), (right, 8, 8, inner_height)),
    ] {
        let pattern = Rect::new(column + x, y, w, h);
        let to = Rect::new(to.0, to.1, to.2, to.3);
        bitmap.tiled_blit(origin, &pattern, skin, &to, Opacity::OPAQUE);
    }
    for (x, y, from_x, from_y) in [
        (0, 0, 0, 0),
        (right, 0, 24, 0),
        (0, bottom, 0, 24),
        (right, bottom, 24, 24),
    ] {
        let corner = Rect::new(column + from_x, from_y, 8, 8);
        bitmap.blit(x, y, skin, &corner, Opacity::OPAQUE);
    }
    let pattern = Rect::new(column + 8, 8, 16, 16);
    let inside = Rect::new(8, 8, inner_width, inner_height);
    bitmap.tiled_blit((8, 8), &pattern, skin, &inside, Opacity::OPAQUE);
    Some(bitmap)
}

fn is_stretched(game: &Game) -> bool {
    game.system.message_stretch(&game.env) == lcf::System::STRETCH_STRETCH
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::game;
    use crate::gfx::color::Color;

    #[test]
    fn a_window_moves_and_is_still_for_a_frame() {
        let game = game(vec![]);
        let mut window = Window::new(&game, 0, 0, 64, 64);
        assert!(!window.start_movement((8, 40), (8, 40), 7));
        assert!(!window.is_moving());
        assert!(window.start_movement((0, 40), (0, -24), 7));
        let mut places = Vec::new();
        while window.is_moving() {
            window.update(&game);
            places.push(window.y);
        }
        assert_eq!(places, [31, 22, 13, 4, -5, -14, -24, -24]);
    }

    #[test]
    fn margins_stay_as_they_were() {
        let game = game(vec![]);
        let mut window = Window::new(&game, 0, 0, 16, 32);
        window.margins = Some((10, 4));
        let mut screen = Bitmap::new(16, 32, false).unwrap();
        screen.fill(Color::new(9, 9, 9, 255));
        let before = screen.pixels().to_vec();
        window.draw(&mut screen);
        let is_kept = |y: usize| screen.pixels()[y * 16..][..16] == before[y * 16..][..16];
        assert!((0..10).chain(28..32).all(is_kept));
        assert!(!(10..28).any(is_kept));
    }
}
