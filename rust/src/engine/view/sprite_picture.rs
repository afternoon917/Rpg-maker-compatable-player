//! A picture of an event command: `src/sprite_picture.cpp`. Its state is in `engine::pictures`.

use std::f64::consts::PI;
use std::rc::Rc;

use super::list::{Z, priority};
use super::sprite::Sprite;
use crate::engine::env::Env;
use crate::engine::game::Game;
use crate::engine::map::TILE_SIZE;
use crate::engine::pictures::Picture;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::{Color, Tone};
use crate::gfx::rect::Rect;
use crate::gfx::transform::Effects;
use crate::lcf::SavePicture;

pub struct SpritePicture {
    pub sprite: Sprite,
    pub z: Z,
    pub id: i32,
    /// The frame of the sheet that `sprite.src_rect` shows
    sheet_frame: Option<i32>,
}

impl SpritePicture {
    pub fn new(id: i32) -> Self {
        Self {
            sprite: Sprite::default(),
            z: priority::PICTURE_OLD + Z::from(id.max(0) as u32),
            id,
            sheet_frame: None,
        }
    }

    /// `OnPictureShow`, after the picture got its image.
    pub fn on_picture_show(&mut self, env: &Env, data: &SavePicture, is_battle: bool) {
        self.sheet_frame = None;
        if env.is_major_updated_version() {
            let layer = match is_battle {
                true => priority::for_battle_layer(data.battle_layer),
                false => priority::for_map_layer(data.map_layer),
            };
            if layer > 0 {
                self.z = layer + Z::from(self.id.max(0) as u32) * 10;
            }
        }
        self.sprite.visible = true;
    }

    pub fn set_bitmap(&mut self, bitmap: Option<Rc<Bitmap>>) {
        self.sprite.set_bitmap(bitmap);
    }

    /// Asks for everything only now.
    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let Some(picture) = game.pictures.get(self.id) else {
            return;
        };
        if self.refresh_state(game, picture) {
            self.sprite.draw(game, dst);
        }
    }

    /// `RefreshPictureState`: false if there is nothing to draw. M6 has more here: windows that
    /// are attached to a picture, `easyrpg_blend_mode`, and the height of the Maniac patch.
    fn refresh_state(&mut self, game: &Game, picture: &Picture) -> bool {
        let data = &picture.data;
        let sprite = &mut self.sprite;
        let Some((width, height)) = { sprite.bitmap() }.map(|b| (b.width(), b.height())) else {
            return false;
        };
        let is_wanted = match game.is_battle_running() {
            true => picture.is_on_battle(),
            false => picture.is_on_map(),
        };
        if !is_wanted {
            return false;
        }

        let frame = data.spritesheet_frame;
        if game.env.is_rpg2k3e_commands()
            && picture.sheet_frames() > 1
            && self.sheet_frame != Some(frame)
        {
            self.sheet_frame = Some(frame);
            // Not 0, but both can be negative. Then nothing is drawn
            let (columns, rows) = (data.spritesheet_cols, data.spritesheet_rows);
            let size = (width.wrapping_div(columns), height.wrapping_div(rows));
            let column = frame.wrapping_rem(columns);
            let row = frame.wrapping_div(columns).wrapping_rem(rows);
            sprite.src_rect = Rect {
                x: size.0.wrapping_mul(column),
                y: size.1.wrapping_mul(row),
                width: size.0,
                height: size.1,
            };
        }

        (sprite.x, sprite.y) = position(game, data);
        (sprite.ox, sprite.oy) = (sprite.width() / 2, sprite.height() / 2);
        sprite.effects = effects(data);

        // Only older versions have another transparency for the lower half
        let top = data.current_top_trans;
        let bottom = match game.env.is_rpg2k3() && !game.env.is_rpg2k3_e() {
            true => data.current_bot_trans,
            false => top,
        };
        let opacity = |transparency: f64| (255.0 * (100.0 - transparency) / 100.0) as i32;
        match opacity(bottom) {
            // Sic: -1 stands for the half
            -1 => sprite.set_opacity(opacity(top)),
            bottom => sprite.set_opacities(opacity(top), bottom),
        }
        sprite.bush_depth = if bottom != top {
            sprite.height() / 2
        } else {
            0
        };

        let part = |percent: f64| (percent * 128.0 / 100.0) as i32;
        let tone = Tone::new(
            part(data.current_red),
            part(data.current_green),
            part(data.current_blue),
            part(data.current_sat),
        );
        sprite.tone = match data.flags.affected_by_tint {
            true => tone.blend(game.screen.tone()),
            false => tone,
        };
        sprite.flash = match data.flags.affected_by_flash {
            true => game.screen.flash_color(),
            false => Color::default(),
        };
        sprite.flip_x = data.easyrpg_flip & SavePicture::EASYRPG_FLIP_X != 0;
        sprite.flip_y = data.easyrpg_flip & SavePicture::EASYRPG_FLIP_Y != 0;
        data.current_magnify > 0.0
    }
}

/// Where the center of the picture is on the screen
fn position(game: &Game, data: &SavePicture) -> (i32, i32) {
    let env = &game.env;
    let (mut x, mut y) = (data.current_x as i32, data.current_y as i32);
    if data.flags.affected_by_shake {
        x = x.wrapping_sub(game.screen.shake_offset_x());
        y = y.wrapping_sub(game.screen.shake_offset_y());
    }
    if !env.config.fake_resolution {
        return (x, y);
    }
    let offset = match data.fixed_to_map {
        // A small map is in the middle of the screen
        true => {
            let border = |screen: i32, tiles: i32| (screen - tiles * TILE_SIZE).max(0) / 2;
            (
                border(env.screen_width, game.map.tiles_x()),
                border(env.screen_height, game.map.tiles_y()),
            )
        }
        // As on a screen of 320x240
        false => env.menu_offset(),
    };
    (x.wrapping_add(offset.0), y.wrapping_add(offset.1))
}

fn effects(data: &SavePicture) -> Effects {
    const TURN: f64 = 2.0 * PI;
    let zoom = data.current_magnify / 100.0;
    let mut effects = Effects {
        zoom_x: zoom,
        zoom_y: zoom,
        ..Default::default()
    };
    match data.effect_mode {
        SavePicture::EFFECT_WAVE => {
            effects.waver_phase = f64::from(data.current_waver) * TURN / 256.0;
            effects.waver_depth = (data.current_effect_power * 2.0) as i32;
        }
        SavePicture::EFFECT_MANIAC_FIXED_ANGLE => {
            effects.angle = data.current_rotation * TURN / 360.0;
        }
        _ => effects.angle = data.current_rotation * TURN / 256.0,
    }
    effects
}
