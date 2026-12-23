//! The picture behind the map: `Game_Map::Parallax` of `src/game_map.cpp`.

use super::game::Game;
use super::images;
use super::map::TILE_SIZE;

/// What the original keeps in static variables, so that a new game after the title begins with
/// the values of the last one.
#[derive(Clone, Debug)]
pub struct Parallax {
    /// Size of the picture in pixels, 0 before the first one
    pub width: i32,
    pub height: i32,
    pub on_map_init: bool,
    reset_x_on_next_init: bool,
    reset_y_on_next_init: bool,
    /// The picture that the map scene has loaded (`Spriteset_Map::panorama_name`), empty
    /// without one. `None` before the scene has its sprites: then a change loads nothing.
    shown: Option<String>,
}

impl Parallax {
    /// Taken over by a new game
    pub fn without_spriteset(mut self) -> Self {
        self.shown = None;
        self
    }
}

impl Default for Parallax {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            on_map_init: true,
            reset_x_on_next_init: false,
            reset_y_on_next_init: false,
            shown: None,
        }
    }
}

/// `Params`; no name means that there is no picture.
#[derive(Clone, Debug, Default)]
pub struct Params<'a> {
    pub name: &'a str,
    pub scroll_horz: bool,
    pub scroll_horz_auto: bool,
    pub scroll_horz_speed: i32,
    pub scroll_vert: bool,
    pub scroll_vert_auto: bool,
    pub scroll_vert_speed: i32,
}

/// The picture set by a command, else the one of the map.
pub fn params(game: &Game) -> Params<'_> {
    let (info, map) = (&game.map.info, &game.map.data);
    if !info.parallax_name.is_empty() {
        Params {
            name: &info.parallax_name,
            scroll_horz: info.parallax_horz,
            scroll_horz_auto: info.parallax_horz_auto,
            scroll_horz_speed: info.parallax_horz_speed,
            scroll_vert: info.parallax_vert,
            scroll_vert_auto: info.parallax_vert_auto,
            scroll_vert_speed: info.parallax_vert_speed,
        }
    } else if map.parallax_flag {
        Params {
            name: &map.parallax_name,
            scroll_horz: map.parallax_loop_x,
            scroll_horz_auto: map.parallax_auto_loop_x,
            scroll_horz_speed: map.parallax_sx,
            scroll_vert: map.parallax_loop_y,
            scroll_vert_auto: map.parallax_auto_loop_y,
            scroll_vert_speed: map.parallax_sy,
        }
    } else {
        Params::default()
    }
}

/// `GetX` and `GetY` in pixels, for drawing.
pub fn position(game: &Game) -> (i32, i32) {
    let panorama = &game.map.panorama;
    (
        -panorama.pan_x / TILE_SIZE / 2,
        -panorama.pan_y / TILE_SIZE / 2,
    )
}

pub fn set_on_map_init(game: &mut Game) {
    game.map.parallax.on_map_init = true;
}

/// The map scene makes its sprites (constructor of `Spriteset_Map`).
pub fn create_spriteset(game: &mut Game) {
    game.map.parallax.shown = Some(String::new());
    parallax_updated(game);
}

/// `Spriteset_Map::ParallaxUpdated`: loads the picture if it is another one. The same picture
/// on the next map is not set up again.
fn parallax_updated(game: &mut Game) {
    let name = params(game).name;
    let Some(shown) = &game.map.parallax.shown else {
        return;
    };
    if name.is_empty() {
        game.map.parallax.shown = Some(String::new());
        initialize(game, 0, 0);
    } else if name != shown {
        let size = (!game.exit_flag).then(|| images::size(game, images::Kind::Panorama, name));
        game.map.parallax.shown = Some(name.to_owned());
        // A program that ends loads nothing any more
        if let Some((width, height)) = size {
            initialize(game, width, height);
        }
    }
}

fn initialize(game: &mut Game, width: i32, height: i32) {
    let parallax = &mut game.map.parallax;
    parallax.width = width;
    parallax.height = height;
    let (on_map_init, reset_x, reset_y) = (
        parallax.on_map_init,
        parallax.reset_x_on_next_init,
        parallax.reset_y_on_next_init,
    );

    if on_map_init {
        set_position_x(game, game.map.info.position_x);
        set_position_y(game, game.map.info.position_y);
    }
    if reset_x {
        reset_position_x(game);
    }
    if reset_y {
        reset_position_y(game);
    }
    if game.env.is_rpg2k() && !on_map_init {
        set_position_x(game, game.map.panorama.pan_x);
        set_position_y(game, game.map.panorama.pan_y);
    }
    game.map.parallax.on_map_init = false;
}

pub fn set_position_x(game: &mut Game, x: i32) {
    let width = game.map.parallax.width * TILE_SIZE * 2;
    if width != 0 {
        game.map.panorama.pan_x = x.wrapping_add(width) % width;
    }
}

pub fn set_position_y(game: &mut Game, y: i32) {
    let height = game.map.parallax.height * TILE_SIZE * 2;
    if height != 0 {
        game.map.panorama.pan_y = y.wrapping_add(height) % height;
    }
}

/// How far a picture that does not scroll by itself is for a position of the map.
fn proportional(game: &Game, tiles: i32, screen: i32, picture: i32, position: i32) -> Option<i32> {
    let mut screen = screen;
    if game.env.config.fake_resolution {
        screen = screen.min(tiles * TILE_SIZE);
    }
    let tiles_per_screen = (screen + TILE_SIZE - 1) / TILE_SIZE;
    if tiles > tiles_per_screen && picture > screen {
        let hidden = (tiles - tiles_per_screen) * TILE_SIZE;
        Some((2 * hidden.min(picture - screen)).wrapping_mul(position) / hidden)
    } else {
        None
    }
}

pub fn reset_position_x(game: &mut Game) {
    let params = params(game);
    if params.name.is_empty() || params.scroll_horz || game.map.loop_horizontal() {
        return;
    }
    let map = &game.map;
    let (tiles, position) = (map.tiles_x(), map.info.position_x);
    match proportional(
        game,
        tiles,
        game.env.screen_width,
        map.parallax.width,
        position,
    ) {
        None => game.map.panorama.pan_x = 0,
        Some(x) if game.env.is_rpg2k() => set_position_x(game, x),
        // RPG Maker 2003 does not take the rest of the width here
        Some(x) => game.map.panorama.pan_x = x,
    }
}

pub fn reset_position_y(game: &mut Game) {
    let params = params(game);
    if params.name.is_empty() || params.scroll_vert || game.map.loop_vertical() {
        return;
    }
    let map = &game.map;
    let (tiles, position) = (map.tiles_y(), map.info.position_y);
    match proportional(
        game,
        tiles,
        game.env.screen_height,
        map.parallax.height,
        position,
    ) {
        None => game.map.panorama.pan_y = 0,
        Some(y) => set_position_y(game, y),
    }
}

pub fn scroll_right(game: &mut Game, distance: i32) {
    let params = params(game);
    if distance == 0 || params.name.is_empty() {
        return;
    }
    if params.scroll_horz {
        set_position_x(game, game.map.panorama.pan_x.wrapping_add(distance));
    } else {
        reset_position_x(game);
    }
}

pub fn scroll_down(game: &mut Game, distance: i32) {
    let params = params(game);
    if distance == 0 || params.name.is_empty() {
        return;
    }
    if params.scroll_vert {
        set_position_y(game, game.map.panorama.pan_y.wrapping_add(distance));
    } else {
        reset_position_y(game);
    }
}

/// The picture moves by itself.
pub fn update(game: &mut Game) {
    fn amount(automatic: bool, speed: i32) -> i32 {
        // For numbers of more than 5 bits this is what processors do
        match speed {
            speed if !automatic || speed == 0 => 0,
            ..0 => 1i32.wrapping_shl(speed.wrapping_neg() as u32),
            _ => 1i32.wrapping_shl(speed as u32).wrapping_neg(),
        }
    }
    let params = params(game);
    if params.name.is_empty() {
        return;
    }
    let dx = amount(
        params.scroll_horz && params.scroll_horz_auto,
        params.scroll_horz_speed,
    );
    let dy = amount(
        params.scroll_vert && params.scroll_vert_auto,
        params.scroll_vert_speed,
    );
    if dx != 0 {
        set_position_x(game, game.map.panorama.pan_x.wrapping_add(dx));
    }
    if dy != 0 {
        set_position_y(game, game.map.panorama.pan_y.wrapping_add(dy));
    }
}

pub fn change_bg(game: &mut Game, params: &Params) {
    let map = &mut game.map;
    let info = &mut map.info;
    info.parallax_name = params.name.to_owned();
    info.parallax_horz = params.scroll_horz;
    info.parallax_horz_auto = params.scroll_horz_auto;
    info.parallax_horz_speed = params.scroll_horz_speed;
    info.parallax_vert = params.scroll_vert;
    info.parallax_vert_auto = params.scroll_vert_auto;
    info.parallax_vert_speed = params.scroll_vert_speed;

    map.parallax.reset_x_on_next_init = !map.loop_horizontal() && !params.scroll_horz;
    map.parallax.reset_y_on_next_init = !map.loop_vertical() && !params.scroll_vert;
    parallax_updated(game);
}

/// Back to the picture of the map.
pub fn clear_changed_bg(game: &mut Game) {
    change_bg(game, &Params::default());
}
