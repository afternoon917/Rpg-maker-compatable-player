//! The player, vehicles and events: `src/sprite_character.cpp`.

use std::rc::Rc;

use super::cache;
use super::list::{Z, priority};
use super::sprite::Sprite;
use crate::engine::game::{CharId, Game};
use crate::engine::map::TILE_SIZE;
use crate::engine::{character, map, output, passability};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::rect::Rect;
use crate::lcf::EventPage;

pub struct SpriteCharacter {
    pub sprite: Sprite,
    pub z: Z,
    /// An event is valid as long as the sprite: with other events the spriteset is new too.
    pub character: CharId,
    /// Where the copy is that a map without ends needs beyond its border, in pixels
    pub offset: (i32, i32),
    /// What the image is: a tile, or a character in a charset if there is a name
    tile_id: i32,
    name: String,
    index: i32,
    /// Size of one pose in the charset
    width: i32,
    height: i32,
    /// `ChipsetUpdated`: another image for the same tile
    refresh_bitmap: bool,
}

impl SpriteCharacter {
    pub fn new(game: &Game, character: CharId, offset: (i32, i32)) -> Self {
        let mut sprite = Self {
            sprite: Sprite::default(),
            z: priority::PLAYER,
            character,
            offset,
            tile_id: -1,
            name: String::new(),
            index: 0,
            width: 0,
            height: 0,
            refresh_bitmap: false,
        };
        sprite.update(game);
        sprite
    }

    /// Takes over the image, `z` and visibility of the character.
    pub fn update(&mut self, game: &Game) {
        let character = game.character(self.character);
        if self.tile_id != character.tile_id()
            || self.name != character.sprite_name
            || self.index != character.sprite_id
            || self.refresh_bitmap
        {
            self.tile_id = character.tile_id();
            self.name.clone_from(&character.sprite_name);
            self.index = character.sprite_id;
            self.refresh_bitmap = false;
            if self.uses_charset() {
                self.load_charset(game);
            } else {
                self.load_tile(game);
            }
        }
        self.sprite.visible = character::is_visible(game, self.character);
        self.z = screen_z(game, self.character, self.offset);
    }

    fn uses_charset(&self) -> bool {
        !self.name.is_empty()
    }

    fn load_charset(&mut self, game: &Game) {
        if game.exit_flag {
            return;
        }
        let bitmap = cache::charset(game, &self.name);
        let rect = character_rect(game, &self.name, self.index, &bitmap.rect());
        (self.width, self.height) = (rect.width / 3, rect.height / 4);
        self.sprite.set_bitmap(Some(bitmap));
        self.sprite.sprite_rect = rect;
        (self.sprite.ox, self.sprite.oy) = (self.width / 2, self.height);
    }

    fn load_tile(&mut self, game: &Game) {
        let chipset = map::chipset_name(game);
        let bitmap = if chipset.is_empty() {
            Bitmap::new(TILE_SIZE, TILE_SIZE, true).map(Rc::new)
        } else if game.exit_flag {
            return;
        } else {
            Some(cache::tile(game, chipset, self.tile_id))
        };
        self.sprite.set_bitmap(bitmap);
        (self.sprite.ox, self.sprite.oy) = (TILE_SIZE / 2, TILE_SIZE);
    }

    /// Characters that look like a tile need the new chipset.
    pub fn chipset_updated(&mut self) {
        self.refresh_bitmap |= !self.uses_charset();
    }

    /// Asks for position, direction, step, flash, opacity and bush only now.
    pub fn draw(&mut self, game: &Game, dst: &mut Bitmap) {
        let character = game.character(self.character);
        if self.uses_charset() {
            let frame = match character.anim_frame {
                EventPage::FRAME_MIDDLE2.. => EventPage::FRAME_MIDDLE,
                frame => frame,
            };
            self.sprite.src_rect = Rect::new(
                frame.wrapping_mul(self.width),
                character.facing.wrapping_mul(self.height),
                self.width,
                self.height,
            );
        }
        self.sprite.flash = character.flash_color();
        self.sprite.set_opacity(character.opacity());
        let (x, y) = self.offset;
        self.sprite.x = character::screen_x(game, self.character).wrapping_add(x);
        self.sprite.y = character::screen_y(game, self.character, true).wrapping_add(y);

        let height = self.sprite.height();
        self.sprite.bush_depth = match bush_depth(game, self.character) {
            ..1 => 0,
            // The original divides by 0 for 4, which the editor does not know
            depth => height.checked_div(4 - depth).unwrap_or(height),
        };
        self.sprite.draw(game, dst);
    }
}

/// `Game_Character::GetBushDepth`: 0 to 3 quarters of the character are in the bush.
fn bush_depth(game: &Game, id: CharId) -> i32 {
    let character = game.character(id);
    if character.layer != EventPage::LAYERS_SAME || character.jumping || character.flying {
        return 0;
    }
    passability::bush_depth(game, character.position_x, character.position_y)
}

/// `Game_Character::GetScreenZ`: the layer in the highest byte, then 16 bits each for the row,
/// the column and the ID of the event.
pub fn screen_z(game: &Game, id: CharId, offset: (i32, i32)) -> Z {
    let character = game.character(id);
    let priority = match character.layer {
        _ if character.flying => priority::EVENTS_FLYING,
        EventPage::LAYERS_BELOW => priority::EVENTS_BELOW,
        EventPage::LAYERS_SAME => priority::PLAYER,
        EventPage::LAYERS_ABOVE => priority::EVENTS_ABOVE,
        _ => 0,
    };
    // So that numbers a little below 0 become positive
    let part = |place: i32, offset: i32| place.wrapping_add(offset).wrapping_add(0x8000) as Z;
    let y = part(character::screen_y(game, id, false), offset.1);
    let x = part(character::screen_x(game, id), offset.0);
    let z = priority.wrapping_add(y << 32).wrapping_add(x << 16);
    match id {
        // Above the events in the same row
        CharId::Player => z | 0xFFFF << 16,
        CharId::Vehicle(_) => z,
        CharId::Event(index) => z.wrapping_add(game.event(index).data.id as Z),
    }
}

/// `GetCharacterRect`: the part of a charset with all poses of a character
pub fn character_rect(game: &Game, name: &str, index: i32, bitmap: &Rect) -> Rect {
    let (mut width, mut height) = (24 * 3, 32 * 4);
    if name.starts_with('$') {
        if game.env.has_easyrpg_extensions() {
            (width, height) = (bitmap.width / 4, bitmap.height / 2);
        } else {
            output::debug(format_args!(
                "Ignoring large charset {name}. EasyRPG Extension not enabled."
            ));
        }
    }
    let (x, y) = (index % 4 * width, (index / 4).wrapping_mul(height));
    Rect::new(x, y, width, height)
}
