//! The flash of the whole screen: `src/screen.cpp`.

use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::rect::Rect;

#[derive(Default)]
pub struct Screen {
    /// Empty, or the only part that is not black, for small maps on a larger screen
    pub viewport: Rect,
    /// The part that a flash covers: the picture at the first flash. It is another one than
    /// that of the game when the display refuses the size of the game.
    flash: Option<Rect>,
}

impl Screen {
    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let color = game.screen.flash_color();
        if color.alpha > 0 {
            let rect = self.flash.get_or_insert(dst.rect());
            dst.fill_rect(rect, color);
        }
        let (width, height) = (dst.width(), dst.height());
        let Rect { x: dx, y: dy, .. } = self.viewport;
        if dx > 0 {
            dst.clear_rect(&Rect::new(0, 0, dx, height));
            dst.clear_rect(&Rect::new(width - dx, 0, dx, height));
        }
        if dy > 0 {
            dst.clear_rect(&Rect::new(0, 0, width, dy));
            dst.clear_rect(&Rect::new(0, height - dy, width, dy));
        }
    }
}
