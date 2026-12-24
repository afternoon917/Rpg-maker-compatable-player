//! Pictures that fill the screen of a scene: `CreateTitleGraphic` of `src/scene_title.cpp` and
//! others like it.

use std::rc::Rc;

use super::SceneSprite;
use super::cache;
use super::list::Id;
use super::sprite::Sprite;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;

/// The picture of the title, also for the settings and the list of languages. Black without one.
pub fn create(game: &mut Game) {
    let name = &game.env.db.system.title_name;
    let (width, height) = (game.env.screen_width, game.env.screen_height);
    let bitmap = if name.is_empty() {
        Bitmap::with_color(width, height, Color::new(0, 0, 0, 255)).map(Rc::new)
    } else {
        (!game.exit_flag).then(|| cache::title(game, name))
    };
    show(game, bitmap);
}

/// Puts a picture behind everything else of the scene, as sprite 0.
pub fn show(game: &mut Game, bitmap: Option<Rc<Bitmap>>) {
    let mut sprite = Sprite::default();
    if let Some(bitmap) = bitmap {
        // In the middle of a larger screen
        let (x, y) = game.env.menu_offset;
        if bitmap.width() < game.env.screen_width {
            sprite.x = x;
        }
        if bitmap.height() < game.env.screen_height {
            sprite.y = y;
        }
        sprite.set_bitmap(Some(bitmap));
    }
    game.view.sprites = vec![SceneSprite { z: 0, sprite }];
    game.view.list.add(Id::Sprite(0));
}
