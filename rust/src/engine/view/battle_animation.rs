//! The picture of a battle animation: the drawing of `src/battle_animation.cpp`. Its frames,
//! sounds and flashes are in `engine::battle_animation`.

use super::cache;
use super::sprite::Sprite;
use crate::engine::character;
use crate::engine::game::Game;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Tone;
use crate::gfx::rect::Rect;
use crate::lcf::{self, Animation};

/// The cells of an animation at one place (`BattleAnimation`), for the map and for battles.
pub struct AnimationSprite {
    /// Its `flash` is for all cells.
    pub sprite: Sprite,
    /// `SetInvert`: left and right are swapped, for an enemy that attacks from the other side.
    pub invert: bool,
}

impl AnimationSprite {
    /// Loads the image.
    pub fn new(game: &Game, data: &Animation) -> Self {
        let mut sprite = Sprite::default();
        // A program that ends loads nothing any more
        if !data.animation_name.is_empty() && !game.exit_flag {
            let load = if data.large {
                cache::battle2
            } else {
                cache::battle
            };
            sprite.set_bitmap(Some(load(game, &data.animation_name)));
        }
        Self {
            sprite,
            invert: false,
        }
    }

    /// `DrawAt`. `frame` counts the frames of the database, from 0.
    pub fn draw_at(
        &mut self,
        game: &Game,
        data: &Animation,
        frame: i32,
        (x, y): (i32, i32),
        dst: &mut Bitmap,
    ) {
        let frame = usize::try_from(frame).ok();
        let Some(frame) = frame.and_then(|frame| data.frames.get(frame)) else {
            return;
        };
        let size = cell_size(data);
        let Self { sprite, invert } = self;
        // The editor leaves gaps where cells were deleted
        for cell in frame.cells.iter().filter(|cell| cell.valid != 0) {
            sprite.x = match invert {
                true => x.wrapping_sub(cell.x),
                false => x.wrapping_add(cell.x),
            };
            sprite.y = y.wrapping_add(cell.y);
            sprite.src_rect = Rect {
                x: (cell.cell_id % 5).wrapping_mul(size),
                y: (cell.cell_id / 5).wrapping_mul(size),
                width: size,
                height: size,
            };
            (sprite.ox, sprite.oy) = (size / 2, size / 2);
            let part = |percent: i32| percent.wrapping_mul(128) / 100;
            sprite.tone = Tone::new(
                part(cell.tone_red),
                part(cell.tone_green),
                part(cell.tone_blue),
                part(cell.tone_gray),
            );
            let opacity = 100i32.wrapping_sub(cell.transparency);
            sprite.set_opacity(opacity.wrapping_mul(255) / 100);
            sprite.effects.zoom_x = f64::from(cell.zoom) / 100.0;
            sprite.effects.zoom_y = sprite.effects.zoom_x;
            sprite.flip_x = *invert;
            sprite.draw(game, dst);
        }
    }
}

/// Width and height of a cell of the image (`GetAnimationCellWidth`)
pub fn cell_size(data: &Animation) -> i32 {
    if data.large { 128 } else { 96 }
}

/// `CalculateOffset`: how far the animation is below the center of a target of this height
pub fn target_offset(data: &Animation, target_height: i32) -> i32 {
    match data.position {
        Animation::POSITION_DOWN => target_height / 2,
        Animation::POSITION_UP => -(target_height / 2),
        _ => 0,
    }
}

/// The animation `game.screen.animation`
pub struct BattleAnimationMap {
    pub cells: AnimationSprite,
}

impl BattleAnimationMap {
    /// The state of the animation is there already.
    pub fn new(game: &Game, data: &Animation) -> Self {
        Self {
            cells: AnimationSprite::new(game, data),
        }
    }

    /// At the end of `BattleAnimation::Update`
    pub fn update(&mut self, game: &Game) {
        self.cells.sprite.flash = game.screen.flash_color();
    }

    /// `map_offset` is `GetRenderOx` and `GetRenderOy` of the map scene, for the target.
    pub fn draw(&mut self, game: &Game, map_offset: (i32, i32), dst: &mut Bitmap) {
        let Some(animation) = game.screen.animation.as_ref().filter(|a| !a.is_done()) else {
            return;
        };
        let Some(data) = lcf::element(&game.env.db.animations, animation.animation_id) else {
            return;
        };
        let frame = animation.real_frame();
        if animation.global {
            // Over the whole map, as often as it is on the screen
            let rect = game.screen.effects_rect(&game.env);
            for (y, x) in (-1..2).flat_map(|y| (-1..2).map(move |x| (y, x))) {
                let place = (rect.width * x + rect.x, rect.height * y + rect.y);
                self.cells.draw_at(game, data, frame, place, dst);
            }
            return;
        }
        let place = if data.scope == Animation::SCOPE_SCREEN {
            (game.env.screen_width / 2, game.env.screen_height / 2)
        } else {
            const CHARACTER_HEIGHT: i32 = 24;
            let Some(target) = animation.target(game) else {
                return;
            };
            let x = character::screen_x(game, target);
            let y = character::screen_y(game, target, false) - CHARACTER_HEIGHT / 2;
            (
                x.wrapping_add(map_offset.0),
                y.wrapping_add(map_offset.1 + target_offset(data, CHARACTER_HEIGHT)),
            )
        };
        self.cells.draw_at(game, data, frame, place, dst);
    }
}
