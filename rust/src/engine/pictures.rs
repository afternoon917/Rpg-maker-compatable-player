//! Pictures of event commands: `src/game_pictures.cpp`.

use super::env::Env;
use super::game::Game;
use crate::lcf::SavePicture;

#[derive(Default)]
pub struct Pictures {
    /// The index is the ID minus 1. It grows with the largest ID that was asked for.
    pub list: Vec<Picture>,
    pub frame_counter: i32,
}

pub struct Picture {
    pub data: SavePicture,
    pub needs_update: bool,
    pub origin: i32,
}

/// `Params`
#[derive(Clone, Debug)]
pub struct Params {
    pub position_x: i32,
    pub position_y: i32,
    pub top_trans: i32,
    pub bottom_trans: i32,
    pub red: i32,
    pub green: i32,
    pub blue: i32,
    pub saturation: i32,
    pub effect_mode: i32,
    pub effect_power: i32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub blend_mode: i32,
    pub origin: i32,
    pub magnify_width: i32,
    pub magnify_height: i32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            position_x: 0,
            position_y: 0,
            top_trans: 0,
            bottom_trans: 0,
            red: 100,
            green: 100,
            blue: 100,
            saturation: 100,
            effect_mode: 0,
            effect_power: 0,
            flip_x: false,
            flip_y: false,
            blend_mode: 0,
            origin: 0,
            magnify_width: 100,
            magnify_height: 100,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ShowParams {
    pub params: Params,
    pub name: String,
    pub spritesheet_cols: i32,
    pub spritesheet_rows: i32,
    pub spritesheet_frame: i32,
    pub spritesheet_speed: i32,
    pub map_layer: i32,
    pub battle_layer: i32,
    pub flags: i32,
    pub spritesheet_play_once: bool,
    pub use_transparent_color: bool,
    pub fixed_to_map: bool,
}

impl Default for ShowParams {
    fn default() -> Self {
        Self {
            params: Params::default(),
            name: String::new(),
            spritesheet_cols: 1,
            spritesheet_rows: 1,
            spritesheet_frame: 0,
            spritesheet_speed: 0,
            map_layer: 7,
            battle_layer: 0,
            flags: 1 | 32 | 64,
            spritesheet_play_once: false,
            use_transparent_color: false,
            fixed_to_map: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MoveParams {
    pub params: Params,
    /// Tenths of a second
    pub duration: i32,
}

impl Pictures {
    /// `GetSaveData`: filled up to the number of pictures of the engine.
    pub fn save_data(&self, env: &Env) -> Vec<SavePicture> {
        let default = if env.is_patch_maniac() { 0 } else { 100 };
        let size = self.list.len().max(default_number_of_pictures(env));
        (0..size)
            .map(|index| match self.list.get(index) {
                Some(picture) => todo!("Interpreter and pictures: Picture::OnSave"),
                None => SavePicture {
                    id: index as i32 + 1,
                    frames: if env.is_rpg2k3_e() {
                        self.frame_counter
                    } else {
                        0
                    },
                    // Then they are not written
                    maniac_current_magnify_height: default.into(),
                    maniac_finish_magnify_height: default,
                    ..Default::default()
                },
            })
            .collect()
    }

    pub fn set_save_data(&mut self, save: Vec<SavePicture>) {
        todo!("M4: game_pictures.cpp SetSaveData")
    }
}

/// `GetDefaultNumberOfPictures`
fn default_number_of_pictures(env: &Env) -> usize {
    if env.is_english() {
        1000
    } else if env.is_major_updated_version() {
        if env.is_patch_dynrpg() && env.is_rpg2k3() {
            2000
        } else {
            50
        }
    } else if env.is_rpg2k3_legacy() {
        40
    } else if env.is_rpg2k_legacy() {
        20
    } else {
        0
    }
}

pub fn show(game: &mut Game, id: i32, params: &ShowParams) -> bool {
    todo!("Interpreter and pictures")
}

pub fn move_(game: &mut Game, id: i32, params: &MoveParams) {
    todo!("Interpreter and pictures")
}

pub fn erase(game: &mut Game, id: i32) {
    todo!("Interpreter and pictures")
}

pub fn update(game: &mut Game, is_battle: bool) {
    game.pictures.frame_counter = game.pictures.frame_counter.wrapping_add(1);
    for picture in &mut game.pictures.list {
        todo!("Interpreter and pictures: Picture::Update")
    }
}

pub fn on_map_change(game: &mut Game) {
    for picture in &mut game.pictures.list {
        todo!("Interpreter and pictures: Picture::OnMapChange")
    }
}

pub fn on_map_scrolled(game: &mut Game, dx: i32, dy: i32) {
    for picture in &mut game.pictures.list {
        todo!("Interpreter and pictures: Picture::OnMapScrolled")
    }
}
