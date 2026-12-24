//! The flash of the whole screen: `src/screen.cpp`.

use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::rect::Rect;

#[derive(Default)]
pub struct Screen {
    /// Empty, or the only part that is not black, for small maps on a larger screen
    pub viewport: Rect,
}

impl Screen {
    pub fn draw(&self, game: &Game, dst: &mut Bitmap) {
        let color = game.screen.flash_color();
        if color.alpha > 0 {
            dst.fill_rect(&dst.rect(), color);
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
