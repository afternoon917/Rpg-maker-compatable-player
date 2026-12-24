//! The picture of the scenes `Title` and `Language`: `CreateTitleGraphic` of
//! `src/scene_title.cpp`.

use std::rc::Rc;

use super::cache;
use super::list::Id;
use super::sprite::Sprite;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;

pub fn create(game: &mut Game) {
    let name = &game.env.db.system.title_name;
    let (width, height) = (game.env.screen_width, game.env.screen_height);
    let bitmap = if name.is_empty() {
        Bitmap::with_color(width, height, Color::new(0, 0, 0, 255)).map(Rc::new)
    } else {
        (!game.exit_flag).then(|| cache::title(game, name))
    };
    let mut sprite = Sprite::default();
    if let Some(bitmap) = bitmap {
        // In the middle of a larger screen
        let (x, y) = game.env.menu_offset();
        if bitmap.width() < width {
            sprite.x = x;
        }
        if bitmap.height() < height {
            sprite.y = y;
        }
        sprite.set_bitmap(Some(bitmap));
    }
    game.view.title = Some(sprite);
    game.view.list.add(Id::Title);
}
