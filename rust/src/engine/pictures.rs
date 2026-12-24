//! Pictures of event commands: `src/game_pictures.cpp`.

use std::collections::BTreeMap;

use super::env::{Env, FPS};
use super::game::Game;
use super::map::TILE_SIZE;
use super::view::View;
use super::view::cache;
use super::view::list::Id;
use super::view::sprite_picture::SpritePicture;
use crate::lcf::SavePicture;

/// The original keeps every picture up to the largest ID that a command has named, and a
/// patch that is missing makes this ID 50001. Here only the pictures that were shown or moved
/// are stored. The others are empty and differ only in `frames`, which can be calculated.
#[derive(Default)]
pub struct Pictures {
    used: BTreeMap<i32, Picture>,
    /// The last ID and `updates` for each time the list of the original has grown
    growth: Vec<(i32, i32)>,
    pub frame_counter: i32,
    /// How often an empty picture has counted its `frames`
    updates: i32,
}

pub struct Picture {
    pub data: SavePicture,
    /// False for one that was moved but never shown: it stays as it is.
    needs_update: bool,
    /// Not 0 while the position still belongs to another point than the center
    origin: i32,
    /// Size of a frame of the image, `None` if the sprite has no image
    image_size: Option<(i32, i32)>,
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
    /// `GetPictureCount`
    pub fn count(&self) -> i32 {
        self.growth.last().map_or(0, |(last_id, _)| *last_id)
    }

    /// `GetPicturePtr`, but also `None` for an empty picture.
    pub fn get(&self, id: i32) -> Option<&Picture> {
        self.used.get(&id)
    }

    /// `GetPicture`: makes all pictures up to this one.
    fn get_mut(&mut self, id: i32) -> &mut Picture {
        if id > self.count() {
            self.growth.push((id, self.updates));
        }
        let frames = self.empty_frames(id);
        self.used.entry(id).or_insert_with(|| {
            Picture::from_save(SavePicture {
                id,
                frames,
                ..Default::default()
            })
        })
    }

    /// `frames` of an empty picture of the list.
    fn empty_frames(&self, id: i32) -> i32 {
        let step = self.growth.partition_point(|(last_id, _)| *last_id < id);
        let since = self.growth.get(step).map_or(0, |(_, since)| *since);
        self.updates.wrapping_sub(since)
    }

    /// `GetSaveData`: filled up to the number of pictures of the engine.
    pub fn save_data(&self, env: &Env) -> Vec<SavePicture> {
        let count = self.count();
        (1..=count.max(default_number_of_pictures(env)))
            .map(|id| {
                if let Some(picture) = self.used.get(&id) {
                    // M6 adds the pixels of a changed picture (`OnSave`)
                    return picture.data.clone();
                }
                let frames = match id <= count {
                    true => self.empty_frames(id),
                    false if env.is_rpg2k3_e() => self.frame_counter,
                    false => 0,
                };
                SavePicture {
                    id,
                    frames,
                    ..Default::default()
                }
            })
            .collect()
    }

    pub fn set_save_data(&mut self, mut save: Vec<SavePicture>) {
        let frame_counter = save.last().map_or(0, |last| last.frames);
        // Empty pictures at the end are not made
        let is_used = |data: &SavePicture| !is_empty(data, frame_counter);
        save.truncate(save.iter().rposition(is_used).map_or(0, |last| last + 1));
        *self = Self {
            growth: vec![(save.len() as i32, 0)],
            frame_counter,
            updates: 0,
            used: (1..)
                .zip(save)
                .map(|(id, data)| (id, Picture::from_save(data)))
                .collect(),
        };
    }
}

/// `IsEmpty`
fn is_empty(data: &SavePicture, frames: i32) -> bool {
    let empty = SavePicture {
        id: data.id,
        frames,
        ..Default::default()
    };
    *data == empty
}

/// `GetDefaultNumberOfPictures`
fn default_number_of_pictures(env: &Env) -> i32 {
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

impl Picture {
    fn from_save(data: SavePicture) -> Self {
        Self {
            needs_update: !is_empty(&data, data.frames),
            data,
            origin: 0,
            image_size: None,
        }
    }

    pub fn is_on_map(&self) -> bool {
        self.data.map_layer > 0
    }

    pub fn is_on_battle(&self) -> bool {
        self.data.battle_layer > 0
    }

    /// `NumSpriteSheetFrames`
    pub fn sheet_frames(&self) -> i32 {
        let data = &self.data;
        data.spritesheet_cols.wrapping_mul(data.spritesheet_rows)
    }

    /// False if the frame of the sheet does not exist, then no image is loaded.
    fn show(&mut self, params: &ShowParams) -> bool {
        self.needs_update = true;
        let data = &mut self.data;
        data.name.clone_from(&params.name);
        data.use_transparent_color = params.use_transparent_color;
        data.fixed_to_map = params.fixed_to_map;
        set_non_effect_params(data, &params.params, true);

        data.effect_mode = params.params.effect_mode;
        data.finish_effect_power = match data.effect_mode {
            // The parameter has any number then
            SavePicture::EFFECT_NONE => 0,
            _ => params.params.effect_power,
        };
        sync_current_to_finish(data);
        data.current_effect_power = data.finish_effect_power.into();
        data.start_x = data.current_x;
        data.start_y = data.current_y;
        data.current_rotation = match data.effect_mode {
            SavePicture::EFFECT_MANIAC_FIXED_ANGLE => data.finish_effect_power.into(),
            _ => 0.0,
        };
        data.current_waver = 0;
        data.time_left = 0;

        // RPG Maker 2003 1.12
        data.frames = 0;
        data.spritesheet_rows = params.spritesheet_rows;
        data.spritesheet_cols = params.spritesheet_cols;
        data.spritesheet_play_once = params.spritesheet_play_once;
        data.spritesheet_frame = params.spritesheet_frame;
        data.spritesheet_speed = params.spritesheet_speed;
        data.map_layer = params.map_layer;
        data.battle_layer = params.battle_layer;
        if data.map_layer == 0 && data.battle_layer == 0 {
            data.map_layer = SavePicture::MAP_LAYER_WEATHER;
        }
        let flag = |bit: i32| params.flags & bit != 0;
        data.flags.erase_on_map_change = flag(1);
        data.flags.erase_on_battle_end = flag(2);
        data.flags.affected_by_tint = flag(16);
        data.flags.affected_by_flash = flag(32);
        data.flags.affected_by_shake = flag(64);

        set_extensions(data, &params.params);
        data.easyrpg_type = SavePicture::EASYRPG_TYPE_DEFAULT;
        self.origin = params.params.origin;

        let frames = self.sheet_frames();
        let has_frame = frames <= 0
            || self.data.spritesheet_speed != 0
            || (0..frames).contains(&self.data.spritesheet_frame);
        if !has_frame {
            self.image_size = None;
        }
        has_frame
    }

    fn move_(&mut self, env: &Env, params: &MoveParams) {
        let ignore_position = env.is_legacy() && self.data.fixed_to_map;
        let (time, params) = (params.duration, &params.params);
        set_non_effect_params(&mut self.data, params, !ignore_position);
        self.data.time_left = match time {
            // Frames, from the Maniac patch
            ..0 => time.saturating_neg(),
            _ => time.wrapping_mul(FPS) / 10,
        };
        self.origin = params.origin;
        self.apply_origin(true);

        // `effect_mode` with the final power tells what happened since the picture was shown:
        //   none, 0: it never had an effect    none, other: it was rotating and shall stop
        //   wave, 0: it was wavering and shall stop
        let data = &mut self.data;
        let started_with_no_effect =
            data.effect_mode == SavePicture::EFFECT_NONE && data.finish_effect_power == 0;
        if env.is_rpg2k() && started_with_no_effect {
            // RPG Maker 2000 cannot give an effect to a picture that was shown without one
            return;
        }

        const NONE: i32 = SavePicture::EFFECT_NONE;
        match (data.effect_mode, params.effect_mode) {
            (NONE, NONE) => {}
            (old, new) if old == new => data.finish_effect_power = params.effect_power,
            (SavePicture::EFFECT_ROTATION, NONE) => data.effect_mode = NONE,
            (SavePicture::EFFECT_WAVE, NONE) => data.finish_effect_power = 0,
            (_, new) => {
                data.effect_mode = new;
                data.current_effect_power = params.effect_power.into();
                data.finish_effect_power = params.effect_power;
            }
        }
        set_extensions(data, params);
    }

    /// The rest of the state stays and goes on.
    fn erase(&mut self) {
        self.data.name.clear();
        self.data.easyrpg_type = SavePicture::EASYRPG_TYPE_DEFAULT;
        self.image_size = None;
    }

    /// `ApplyOrigin`: moves the position from the point that the Maniac patch has chosen to
    /// the center.
    fn apply_origin(&mut self, is_move: bool) {
        let Some((width, height)) = self.image_size.filter(|_| self.origin != 0) else {
            return;
        };
        let (width, height) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
        let (x, y) = match self.origin {
            1 => (width, height),
            2 => (width, -height),
            3 => (-width, height),
            4 => (-width, -height),
            5 => (0.0, height),
            6 => (0.0, -height),
            7 => (width, 0.0),
            8 => (-width, 0.0),
            _ => (0.0, 0.0),
        };
        let data = &mut self.data;
        if !is_move {
            data.current_x = (data.current_x + x).floor();
            data.current_y = (data.current_y + y).floor();
            (data.start_x, data.start_y) = (data.current_x, data.current_y);
            (data.finish_x, data.finish_y) = (data.current_x, data.current_y);
        } else {
            data.finish_x = (data.finish_x + x).floor();
            data.finish_y = (data.finish_y + y).floor();
        }
        self.origin = 0;
    }

    fn update(&mut self, env: &Env, is_battle: bool) {
        let is_visible = match is_battle {
            true => self.is_on_battle(),
            false => self.is_on_map(),
        };
        if !is_visible {
            return;
        }
        let data = &mut self.data;
        if env.is_rpg2k3e_commands() {
            data.frames = data.frames.wrapping_add(1);
        }
        if !self.needs_update {
            return;
        }

        if data.time_left > 0 {
            data.time_left -= 1;
        }
        let left = f64::from(data.time_left) + 1.0;
        let interpolate = |current: &mut f64, finish: f64| {
            *current += (finish - *current) / left;
        };
        if data.time_left <= 0 {
            sync_current_to_finish(data);
        } else {
            interpolate(&mut data.current_x, data.finish_x);
            interpolate(&mut data.current_y, data.finish_y);
            for (current, finish) in [
                (&mut data.current_red, data.finish_red),
                (&mut data.current_green, data.finish_green),
                (&mut data.current_blue, data.finish_blue),
                (&mut data.current_sat, data.finish_sat),
                (&mut data.current_magnify, data.finish_magnify),
                (
                    &mut data.maniac_current_magnify_height,
                    data.maniac_finish_magnify_height,
                ),
                (&mut data.current_top_trans, data.finish_top_trans),
                (&mut data.current_bot_trans, data.finish_bot_trans),
            ] {
                interpolate(current, finish.into());
            }
        }

        // A move that ends the rotation lets the picture finish its turn. In RPG_RT only with
        // a positive power.
        if data.effect_mode == SavePicture::EFFECT_NONE && data.current_effect_power > 0.0 {
            // Frames for one turn. The original divides by 0 if the power is below 1
            let turn = 256i32
                .checked_div(data.current_effect_power as i32)
                .unwrap_or(i32::MAX);
            if turn < data.time_left || data.current_rotation > 0.0 {
                data.current_rotation %= 256.0;
                data.current_rotation += data.current_effect_power;
                if turn >= data.time_left && data.current_rotation >= 256.0 {
                    data.current_rotation = 0.0;
                }
            }
        }
        if data.effect_mode != SavePicture::EFFECT_NONE {
            interpolate(
                &mut data.current_effect_power,
                data.finish_effect_power.into(),
            );
        }
        match data.effect_mode {
            // M6: the PowerMode2003 patch can set the angle here
            SavePicture::EFFECT_ROTATION => data.current_rotation += data.current_effect_power,
            SavePicture::EFFECT_WAVE => data.current_waver = data.current_waver.wrapping_add(8),
            SavePicture::EFFECT_MANIAC_FIXED_ANGLE => {
                data.current_rotation = data.current_effect_power;
            }
            _ => {}
        }

        // RPG Maker 2003 1.12: animated sheets
        if env.is_rpg2k3e_commands()
            && data.spritesheet_speed > 0
            && data.frames > data.spritesheet_speed
        {
            data.frames = 1;
            data.spritesheet_frame = data.spritesheet_frame.wrapping_add(1);
            if data.spritesheet_frame >= data.spritesheet_rows.wrapping_mul(data.spritesheet_cols) {
                data.spritesheet_frame = 0;
                if data.spritesheet_play_once && !data.name.is_empty() {
                    self.erase();
                }
            }
        }
    }

    /// A picture that belongs to the map moves with it. As in RPG_RT its position changes.
    fn on_map_scrolled(&mut self, dx: f64, dy: f64) {
        let data = &mut self.data;
        for x in [&mut data.finish_x, &mut data.current_x, &mut data.start_x] {
            *x -= dx;
        }
        for y in [&mut data.finish_y, &mut data.current_y, &mut data.start_y] {
            *y -= dy;
        }
    }
}

fn set_non_effect_params(data: &mut SavePicture, params: &Params, set_position: bool) {
    if set_position {
        data.finish_x = params.position_x.into();
        data.finish_y = params.position_y.into();
    }
    data.finish_magnify = params.magnify_width;
    data.maniac_finish_magnify_height = params.magnify_height;
    data.finish_top_trans = params.top_trans;
    data.finish_bot_trans = params.bottom_trans;
    data.finish_red = params.red;
    data.finish_green = params.green;
    data.finish_blue = params.blue;
    data.finish_sat = params.saturation;
}

fn set_extensions(data: &mut SavePicture, params: &Params) {
    data.easyrpg_flip = 0;
    if params.flip_x {
        data.easyrpg_flip |= SavePicture::EASYRPG_FLIP_X;
    }
    if params.flip_y {
        data.easyrpg_flip |= SavePicture::EASYRPG_FLIP_Y;
    }
    data.easyrpg_blend_mode = params.blend_mode;
}

/// `SyncCurrentToFinish` without the effect
fn sync_current_to_finish(data: &mut SavePicture) {
    data.current_x = data.finish_x;
    data.current_y = data.finish_y;
    data.current_red = data.finish_red.into();
    data.current_green = data.finish_green.into();
    data.current_blue = data.finish_blue.into();
    data.current_sat = data.finish_sat.into();
    data.current_magnify = data.finish_magnify.into();
    data.maniac_current_magnify_height = data.maniac_finish_magnify_height.into();
    data.current_top_trans = data.finish_top_trans.into();
    data.current_bot_trans = data.finish_bot_trans.into();
}

/// The original makes every picture up to the ID and runs out of memory for huge IDs. So many
/// need 3.5 GB there. The 2003 test game shows a picture with the ID 3000000.
const MAX_PICTURES: i32 = 10_000_000;

pub fn show(game: &mut Game, id: i32, params: &ShowParams) {
    if id > MAX_PICTURES {
        return;
    }
    if game.pictures.get_mut(id).show(params) {
        request_picture_sprite(game, id);
    } else {
        remove_image(&mut game.view, id);
    }
}

pub fn move_(game: &mut Game, id: i32, params: &MoveParams) {
    if id > MAX_PICTURES {
        return;
    }
    game.pictures.get_mut(id).move_(&game.env, params);
}

/// `Erase` for all pictures from `first` to `last`
pub fn erase_range(game: &mut Game, first: i32, last: i32) {
    if first <= last {
        for (id, picture) in game.pictures.used.range_mut(first..=last) {
            picture.erase();
            remove_image(&mut game.view, *id);
        }
    }
}

/// The sprite stays, with its place in the order of the drawing.
fn remove_image(view: &mut View, id: i32) {
    if let Some(sprite) = view.pictures.get_mut(&id) {
        sprite.set_bitmap(None);
    }
}

/// `InitGraphics`, at the start of a map scene
pub fn init_graphics(game: &mut Game) {
    let ids: Vec<i32> = game.pictures.used.keys().copied().collect();
    for id in ids {
        request_picture_sprite(game, id);
    }
}

/// `RequestPictureSprite` and `OnPictureSpriteReady`. The files are always there at once, so
/// nothing has to wait.
fn request_picture_sprite(game: &mut Game, id: i32) {
    // Without a name the last image stays. M6: `LoadCanvas`
    let Some(picture) = game.pictures.get(id).filter(|p| !p.data.name.is_empty()) else {
        return;
    };
    if game.exit_flag {
        // A program that ends loads nothing any more
        return;
    }
    let data = &picture.data;
    let bitmap = cache::picture(game, &data.name, data.use_transparent_color);
    let has_sheet = game.env.is_rpg2k3e_commands() && picture.sheet_frames() > 1;
    let (columns, rows) = match has_sheet {
        true => (data.spritesheet_cols, data.spritesheet_rows),
        false => (1, 1),
    };
    // Both numbers can be negative, but not 0
    let (width, height) = (bitmap.width(), bitmap.height());
    let size = (width.wrapping_div(columns), height.wrapping_div(rows));

    let is_battle = game.is_battle_running();
    let Game { view, env, .. } = game;
    let sprite = view.pictures.entry(id).or_insert_with(|| {
        view.list.add(Id::Picture(id));
        SpritePicture::new(id)
    });
    sprite.set_bitmap(Some(bitmap));
    if let Some(picture) = game.pictures.used.get_mut(&id) {
        sprite.on_picture_show(env, &picture.data, is_battle);
        picture.image_size = Some(size);
        picture.apply_origin(false);
    }
}

pub fn update(game: &mut Game, is_battle: bool) {
    let pictures = &mut game.pictures;
    pictures.frame_counter = pictures.frame_counter.wrapping_add(1);
    // Empty pictures belong to the map
    if !is_battle && game.env.is_rpg2k3e_commands() {
        pictures.updates = pictures.updates.wrapping_add(1);
    }
    for (id, picture) in &mut pictures.used {
        let had_image = picture.image_size.is_some();
        picture.update(&game.env, is_battle);
        if had_image && picture.image_size.is_none() {
            remove_image(&mut game.view, *id);
        }
    }
}

pub fn on_map_change(game: &mut Game) {
    for (id, picture) in &mut game.pictures.used {
        if picture.data.flags.erase_on_map_change {
            picture.erase();
            remove_image(&mut game.view, *id);
        }
    }
}

pub fn on_battle_end(game: &mut Game) {
    for (id, picture) in &mut game.pictures.used {
        if picture.data.flags.erase_on_battle_end {
            picture.erase();
            remove_image(&mut game.view, *id);
        }
    }
}

/// Both values are in 16ths of a pixel.
pub fn on_map_scrolled(game: &mut Game, dx: i32, dy: i32) {
    let pixels = |distance: i32| f64::from(distance) / f64::from(TILE_SIZE);
    for picture in game.pictures.used.values_mut() {
        if picture.data.fixed_to_map && picture.is_on_map() {
            picture.on_map_scrolled(pixels(dx), pixels(dy));
        }
    }
}
