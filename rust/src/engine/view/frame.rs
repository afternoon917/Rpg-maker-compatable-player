//! The frame around the map in RPG Maker 2003: `src/frame.cpp`.

use std::rc::Rc;

use super::cache;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::opacity::Opacity;

pub struct Frame {
    bitmap: Option<Rc<Bitmap>>,
}

impl Frame {
    pub fn new(game: &Game) -> Self {
        let system = &game.env.db.system;
        let is_shown = !system.frame_name.is_empty() && system.show_frame;
        let is_loaded = is_shown && !game.exit_flag;
        Self {
            bitmap: is_loaded.then(|| cache::frame(game, &system.frame_name, true)),
        }
    }

    pub fn draw(&self, dst: &mut Bitmap) {
        if let Some(bitmap) = &self.bitmap {
            dst.blit(0, 0, bitmap, &bitmap.rect(), Opacity::OPAQUE);
        }
    }
}
