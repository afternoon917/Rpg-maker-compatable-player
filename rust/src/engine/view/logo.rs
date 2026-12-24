//! The pictures of the scene `Logo`: the drawing of `src/scene_logo.cpp`.

use std::rc::Rc;

use super::list::Id;
use super::message_overlay;
use super::sprite::Sprite;
use crate::engine::font;
use crate::engine::game::Game;
use crate::engine::text_draw::{self, Align};
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::color::Color;
use crate::gfx::rect::Rect;

/// The version of the original that this engine follows
pub const VERSION: &str = "0.8.1";
/// Which build this is, for example its commit; given by the environment when it is compiled.
const BUILD: Option<&str> = option_env!("EASYRPG_BUILD");
const WEBSITE: &str = "easyrpg.org";

/// `Version::GetVersionString` with the build
pub fn version_string() -> String {
    match BUILD {
        Some(build) => format!("{VERSION} {build}"),
        None => VERSION.to_owned(),
    }
}

/// `LoadLogo` and `DrawLogo`. The logo of EasyRPG has two pictures, and `is_second` chooses the
/// rare one; the others belong to the game, `scenes.logo.index` is 1 for the first of them.
pub fn create(game: &mut Game, is_second: bool) {
    let mut sprite = Sprite::default();
    if let Some(bitmap) = load(game, is_second) {
        sprite.x = (game.env.screen_width - bitmap.width()) / 2;
        sprite.y = (game.env.screen_height - bitmap.height()) / 2;
        sprite.set_bitmap(Some(Rc::new(bitmap)));
    }
    game.view.logo = Some(sprite);
    game.view.list.add(Id::Logo);
}

fn load(game: &Game, is_second: bool) -> Option<Bitmap> {
    let bytes = match game.scenes.logo.index.checked_sub(1) {
        None if is_second => font::LOGO2_PNG,
        None => font::LOGO_PNG,
        Some(index) => game.scenes.extra_logos.get(index)?,
    };
    // A damaged one shows nothing
    font::is_picture(bytes).then(|| Bitmap::from_file(bytes, "", false, Flags::default()))?
}

/// `DrawTextOnLogo`: version and address, for as long as SHIFT is down more of it.
pub fn draw_text(game: &mut Game, verbose: bool) {
    if game.scenes.logo.index > 0 {
        return;
    }
    let font = message_overlay::font(game);
    let Some(logo) = &mut game.view.logo else {
        return;
    };
    let Some(mut bitmap) = logo.bitmap().map(|bitmap| Bitmap::clone(bitmap)) else {
        return;
    };
    let mut version = format!("v{VERSION}");
    let mut rect = Rect::new(17, 215, 320 - 32, 0);
    if verbose {
        rect.height = 16;
        if let Some(build) = BUILD {
            version += &format!(" {build}");
        }
    }
    bitmap.clear_rect(&rect);
    let (color, shadow) = (Color::new(185, 199, 173, 255), Color::new(69, 69, 69, 255));
    for color in [shadow, color] {
        text_draw::draw_color_in(&mut bitmap, &rect, &font, color, &version, Align::Left);
        if !verbose {
            text_draw::draw_color_in(&mut bitmap, &rect, &font, color, WEBSITE, Align::Right);
        }
        rect.x -= 1;
        rect.y -= 1;
    }
    logo.set_bitmap(Some(Rc::new(bitmap)));
}
