//! Everything that a map scene shows except windows: `src/spriteset_map.cpp`.
//!
//! The functions with `&mut Game` can be called at any time. Without a map scene they do
//! nothing.

use std::rc::Rc;

use super::cache;
use super::frame::Frame;
use super::list::{Id, List, priority};
use super::plane::Plane;
use super::screen::Screen;
use super::sprite_airship_shadow::SpriteAirshipShadow;
use super::sprite_character::SpriteCharacter;
use super::sprite_timer::SpriteTimer;
use super::tilemap::Tilemap;
use crate::engine::dynrpg;
use crate::engine::game::{CharId, Game};
use crate::engine::map::{self, SCREEN_TILE_SIZE, TILE_SIZE};
use crate::engine::parallax;
use crate::engine::vehicle::VehicleType;
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::rect::Rect;

pub struct SpritesetMap {
    pub tilemap: Tilemap,
    pub panorama: Plane,
    /// Empty without one
    panorama_name: String,
    pub characters: Vec<SpriteCharacter>,
    pub airship_shadows: Vec<SpriteAirshipShadow>,
    timers: [SpriteTimer; 2],
    pub screen: Screen,
    /// Only for RPG Maker 2003
    pub frame: Option<Frame>,
    /// The map has no end in this direction: everything has copies beyond the border.
    need_x_clone: bool,
    need_y_clone: bool,
    /// Where a map begins that is smaller than the screen, see `GameConfig::fake_resolution`
    map_render_ox: i32,
    map_render_oy: i32,
    /// Size of the map in pixels, at least 20x15 tiles
    map_width: i32,
    map_height: i32,
    /// A vehicle gets its sprite when it first is on this map.
    vehicle_loaded: [bool; 3],
}

/// The constructor, at the start of a map scene
pub fn create(game: &mut Game) {
    let is_2003 = game.env.is_rpg2k3();
    let list = &mut game.view.list;
    for id in [Id::Panorama, Id::Timer(0), Id::Timer(1), Id::Screen] {
        list.add(id);
    }
    if is_2003 {
        list.add(Id::Frame);
    }
    game.view.map = Some(SpritesetMap {
        tilemap: Tilemap::default(),
        panorama: Plane::default(),
        panorama_name: String::new(),
        characters: Vec::new(),
        airship_shadows: Vec::new(),
        timers: [0, 1].map(|which| SpriteTimer::new(game, which)),
        screen: Screen::default(),
        frame: is_2003.then(|| Frame::new(game)),
        need_x_clone: false,
        need_y_clone: false,
        map_render_ox: 0,
        map_render_oy: 0,
        map_width: 0,
        map_height: 0,
        vehicle_loaded: [false; 3],
    });
    parallax_updated(game);
    refresh(game);
    update(game);
}

/// Calls a function with the things of the map scene, if there is one, and the rest of the
/// game. In it `game.view.map` is `None`.
fn with_map(game: &mut Game, function: impl FnOnce(&mut SpritesetMap, &mut Game)) {
    if let Some(mut map) = game.view.map.take() {
        function(&mut map, game);
        game.view.map = Some(map);
    }
}

/// `Refresh`: another map, or other events.
pub fn refresh(game: &mut Game) {
    with_map(game, SpritesetMap::refresh);
}

/// `Scene_Map::UpdateGraphics`: in each frame after the update of the map, also of one that
/// had to stop for a command, and before the first picture of a transition
pub fn update(game: &mut Game) {
    with_map(game, SpritesetMap::update);
    dynrpg::update(game);
}

pub fn chipset_updated(game: &mut Game) {
    with_map(game, |map, game| map.chipset_updated(game));
}

/// `ParallaxUpdated`: loads the panorama if it is another one. The same picture on the next map
/// is not set up again.
pub fn parallax_updated(game: &mut Game) {
    let name = parallax::params(game).name.to_owned();
    let Some(map) = &mut game.view.map else {
        return;
    };
    if name.is_empty() {
        map.panorama_name.clear();
        map.panorama.set_bitmap(None);
        parallax::initialize(game, 0, 0);
        return;
    }
    if name == map.panorama_name {
        return;
    }
    map.panorama_name.clone_from(&name);
    if game.exit_flag {
        // A program that ends loads nothing any more
        return;
    }
    let bitmap = cache::panorama(game, &name);
    let size = (bitmap.width(), bitmap.height());
    if let Some(map) = &mut game.view.map {
        map.panorama.set_bitmap(Some(bitmap));
    }
    parallax::initialize(game, size.0, size.1);
    with_map(game, |map, game| map.calculate_panorama_render_offset(game));
}

pub fn system_graphic_updated(game: &mut Game) {
    with_map(game, |map, game| {
        for shadow in &mut map.airship_shadows {
            shadow.recreate(game);
        }
    });
}

/// `OnSubstituteDown` and `OnSubstituteUp`: tiles of the layer were replaced.
pub fn on_substitute(game: &mut Game, layer: usize) {
    with_map(game, |map, game| {
        map.tilemap.on_substitute(&game.map, layer)
    });
}

/// After `map_tiles` has changed tiles of the layer
pub fn on_tiles_changed(game: &mut Game, layer: usize) {
    with_map(game, |map, game| {
        map.tilemap.on_tiles_changed(&game.map, layer)
    });
}

impl SpritesetMap {
    /// `GetRenderOx` and `GetRenderOy`: where the map begins on the screen.
    pub fn render_offset(&self) -> (i32, i32) {
        (self.map_render_ox, self.map_render_oy)
    }

    fn refresh(&mut self, game: &mut Game) {
        self.calculate_map_render_offset(game);
        self.tilemap = Tilemap::new(&game.map, self.render_offset());
        let is_old = |id| {
            matches!(
                id,
                Id::Tiles { .. } | Id::Character(_) | Id::AirshipShadow(_)
            )
        };
        game.view.list.remove_all(is_old);
        for layer in 0..2 {
            for above in [false, true] {
                game.view.list.push(Id::Tiles { layer, above });
            }
        }
        self.airship_shadows.clear();
        self.characters.clear();
        self.chipset_updated(game);

        self.need_x_clone = game.map.loop_horizontal();
        self.need_y_clone = game.map.loop_vertical();
        for index in 0..game.map.events.len() {
            self.create_sprite(game, CharId::Event(index));
        }
        for offset in self.offsets() {
            let mut shadow = SpriteAirshipShadow::new(game, offset);
            shadow.sprite.render_ox = self.map_render_ox;
            shadow.sprite.render_oy = self.map_render_oy;
            let id = Id::AirshipShadow(self.airship_shadows.len());
            game.view.list.push(id);
            self.airship_shadows.push(shadow);
        }
        self.create_sprite(game, CharId::Player);
        self.vehicle_loaded = [false; 3];
    }

    fn update(&mut self, game: &mut Game) {
        let tone = game.screen.tone();
        self.tilemap.ox = map::display_x(game) / (SCREEN_TILE_SIZE / TILE_SIZE);
        self.tilemap.oy = map::display_y(game) / (SCREEN_TILE_SIZE / TILE_SIZE);
        self.tilemap.set_tone(tone);
        for character in &mut self.characters {
            character.update(game);
            character.sprite.tone = tone;
        }
        (self.panorama.ox, self.panorama.oy) = parallax::position(game);
        self.panorama.tone = tone;
        for which in VehicleType::ALL {
            let vehicle = CharId::Vehicle(which);
            let is_loaded = &mut self.vehicle_loaded[which as usize];
            if !*is_loaded && game.character(vehicle).map_id == game.map_id() {
                *is_loaded = true;
                // It gets its tone in the next frame
                self.create_sprite(game, vehicle);
            }
        }
        for shadow in &mut self.airship_shadows {
            shadow.sprite.tone = tone;
            shadow.update(game);
        }
    }

    fn chipset_updated(&mut self, game: &Game) {
        let name = map::chipset_name(game);
        if name.is_empty() {
            if let Some(mut empty) = Bitmap::new(480, 256, true) {
                // The original looks at all pixels each time
                empty.check_pixels(Flags {
                    chipset: true,
                    ..Default::default()
                });
                self.tilemap.set_chipset(&game.map, &Rc::new(empty));
            }
        } else if !game.exit_flag {
            let chipset = cache::chipset(game, name);
            self.tilemap.set_chipset(&game.map, &chipset);
        }
        for character in &mut self.characters {
            character.chipset_updated();
        }
    }

    /// The character itself and its copies
    fn offsets(&self) -> Vec<(i32, i32)> {
        let (width, height) = (self.map_width, self.map_height);
        let mut offsets = vec![(0, 0)];
        if self.need_x_clone {
            offsets.extend([(-width, 0), (width, 0)]);
        }
        if self.need_y_clone {
            offsets.extend([(0, -height), (0, height)]);
        }
        if self.need_x_clone && self.need_y_clone {
            offsets.extend([
                (width, height),
                (-width, height),
                (width, -height),
                (-width, -height),
            ]);
        }
        offsets
    }

    fn create_sprite(&mut self, game: &mut Game, character: CharId) {
        for offset in self.offsets() {
            let mut sprite = SpriteCharacter::new(game, character, offset);
            sprite.sprite.render_ox = self.map_render_ox;
            sprite.sprite.render_oy = self.map_render_oy;
            game.view.list.push(Id::Character(self.characters.len()));
            self.characters.push(sprite);
        }
    }

    /// Where the map begins on the screen
    fn calculate_map_render_offset(&mut self, game: &Game) {
        let (tiles_x, tiles_y) = (game.map.tiles_x(), game.map.tiles_y());
        self.map_width = tiles_x.max(20) * TILE_SIZE;
        self.map_height = tiles_y.max(15) * TILE_SIZE;
        self.map_render_ox = 0;
        self.map_render_oy = 0;
        self.panorama.render_ox = 0;
        self.panorama.render_oy = 0;
        self.screen.viewport = Rect::default();
        if game.env.config.fake_resolution {
            self.map_render_ox = (game.env.screen_width - self.map_width).max(0) / 2;
            self.map_render_oy = (game.env.screen_height - self.map_height).max(0) / 2;
            self.calculate_panorama_render_offset(game);
            self.screen.viewport = Rect::new(
                self.map_render_ox,
                self.map_render_oy,
                self.map_width,
                self.map_height,
            );
        }
    }

    fn calculate_panorama_render_offset(&mut self, game: &Game) {
        if game.env.config.fake_resolution {
            let width = game.map.tiles_x() * TILE_SIZE;
            if width < game.env.screen_width {
                self.panorama.render_ox = (game.env.screen_width - width) / 2;
            }
            let height = game.map.tiles_y() * TILE_SIZE;
            if height < game.env.screen_height {
                self.panorama.render_oy = (game.env.screen_height - height) / 2;
            }
        }
    }

    /// `RequireClear`: whether the screen has to be cleared before the drawing. Also decides if
    /// the lower tiles can be drawn faster.
    pub(super) fn requires_clear(&mut self, game: &Game, list: &List) -> bool {
        let Some((first_z, _)) = list.first() else {
            return true;
        };
        if game.env.screen_width % TILE_SIZE != 0 || game.env.screen_height % TILE_SIZE != 0 {
            return true;
        }
        self.tilemap.fast_blit = false;
        if !self.panorama_name.is_empty() {
            // It covers the whole screen
            return false;
        }
        if first_z >= priority::TILESET_BELOW {
            self.tilemap.fast_blit = true;
        }
        true
    }

    pub(super) fn draw(&mut self, game: &Game, id: Id, dst: &mut Bitmap) {
        match id {
            Id::Panorama => self.panorama.draw(game, dst),
            Id::Tiles { layer, above } => self.tilemap.draw(game, layer, above, dst),
            Id::Character(index) => {
                if let Some(character) = self.characters.get_mut(index) {
                    character.draw(game, dst);
                }
            }
            Id::AirshipShadow(index) => {
                if let Some(shadow) = self.airship_shadows.get_mut(index) {
                    shadow.draw(game, dst);
                }
            }
            Id::Timer(which) => {
                if let Some(timer) = self.timers.get_mut(which) {
                    timer.draw(game, dst);
                }
            }
            Id::Screen => self.screen.draw(game, dst),
            Id::Frame => {
                if let Some(frame) = &self.frame {
                    frame.draw(dst);
                }
            }
            _ => {}
        }
    }
}
