//! Pictures of event commands: `src/game_pictures.cpp`.

use std::collections::BTreeMap;
use std::rc::Rc;

use flate2::{Decompress, FlushDecompress, Status};

use super::env::{Env, FPS};
use super::game::Game;
use super::map::TILE_SIZE;
use super::output;
use super::runtime_patches;
use super::variables::Variables;
use super::view::View;
use super::view::cache;
use super::view::list::Id;
use super::view::sprite::Sprite;
use super::view::sprite_picture::SpritePicture;
use super::windows::Windows;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::blend_mode::BlendMode;
use crate::gfx::deflate;
use crate::gfx::image::MAX_PIXELS;
use crate::gfx::opacity::Opacity;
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
    /// Text pictures that were made, for the IDs of their images
    window_number: u64,
}

pub struct Picture {
    pub data: SavePicture,
    /// False for one that was moved but never shown: it stays as it is.
    needs_update: bool,
    /// Not 0 while the position still belongs to another point than the center
    origin: i32,
    /// Size of the image, `None` if the sprite has none
    image_size: Option<(i32, i32)>,
    /// That of the sprite
    has_sheets: bool,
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

    /// Whether the limits allow a picture with this ID.
    pub fn is_possible(&self, id: i32) -> bool {
        id <= MAX_PICTURES && (self.used.len() < MAX_USED_PICTURES || self.used.contains_key(&id))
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

    /// `GetSaveData`: filled up to the number of pictures of the engine. The view has the
    /// images that commands have changed.
    pub fn save_data(&self, env: &Env, view: &View) -> Vec<SavePicture> {
        let count = self.count();
        (1..=count.max(default_number_of_pictures(env)))
            .map(|id| {
                if let Some(picture) = self.used.get(&id) {
                    let sprite = view.pictures.get(&id);
                    return picture.save_data(sprite);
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
            window_number: self.window_number,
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
            has_sheets: false,
        }
    }

    /// `Exists`. False for the empty name that a game such as Yume 2kki can have.
    pub fn exists(&self) -> bool {
        !self.data.name.is_empty() || !self.is_normal_picture()
    }

    /// Of a file
    pub fn is_normal_picture(&self) -> bool {
        self.data.easyrpg_type == SavePicture::EASYRPG_TYPE_DEFAULT
    }

    /// It shows the window with the same ID, see `engine::windows`.
    pub fn is_window_attached(&self) -> bool {
        self.data.easyrpg_type == SavePicture::EASYRPG_TYPE_WINDOW
    }

    /// `Edit picture` has changed its pixels, which are in no file.
    pub fn is_canvas(&self) -> bool {
        self.data.easyrpg_type == SavePicture::EASYRPG_TYPE_CANVAS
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

    /// `GetFrameWidth` and `GetFrameHeight`, `None` without an image. An image can get another
    /// sheet: it stays when a picture without a name is shown.
    fn frame_size(&self) -> Option<(i32, i32)> {
        let (width, height) = self.image_size?;
        let has_sheet = self.has_sheets && self.sheet_frames() > 1;
        // Both numbers can be negative, but not 0
        let (columns, rows) = match has_sheet {
            true => (self.data.spritesheet_cols, self.data.spritesheet_rows),
            false => (1, 1),
        };
        Some((width.wrapping_div(columns), height.wrapping_div(rows)))
    }

    /// `OnSave`: with the pixels of a changed picture
    fn save_data(&self, sprite: Option<&SpritePicture>) -> SavePicture {
        let mut data = self.data.clone();
        // A canvas without an image crashes the original
        let image = sprite.and_then(|sprite| sprite.sprite.bitmap());
        if let Some(bitmap) = image.filter(|_| self.is_canvas()) {
            data.maniac_image_data = write_canvas(bitmap);
            data.current_bot_trans = size_as_number(bitmap.width(), bitmap.height());
        }
        data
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
    fn erase(&mut self, windows: &mut Windows) {
        self.data.name.clear();
        if self.is_window_attached() {
            windows.erase(self.data.id);
        }
        self.data.easyrpg_type = SavePicture::EASYRPG_TYPE_DEFAULT;
        self.image_size = None;
    }

    /// `ApplyOrigin`: moves the position from the point that the Maniac patch has chosen to
    /// the center.
    fn apply_origin(&mut self, is_move: bool) {
        let Some((width, height)) = self.frame_size().filter(|_| self.origin != 0) else {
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

    /// `angles` is what a patch needs for rotations, and `variables` what it reads.
    fn update(
        &mut self,
        env: &Env,
        windows: &mut Windows,
        is_battle: bool,
        angles: Option<i32>,
        variables: &Variables,
    ) {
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
            SavePicture::EFFECT_ROTATION => {
                let is_changed = angles.is_some_and(|first| {
                    runtime_patches::apply_picture_rotation(data, first, |id| variables.get(id))
                });
                if !is_changed {
                    data.current_rotation += data.current_effect_power;
                }
            }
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
                    self.erase(windows);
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

/// The image of a canvas in a saved game: its pixels as they are here, compressed
fn write_canvas(bitmap: &Bitmap) -> Vec<u8> {
    let pixels: Vec<u8> = match Bitmap::new(bitmap.width(), bitmap.height(), true) {
        Some(mut image) => {
            // An image without an alpha channel gets one
            let (rect, opaque) = (bitmap.rect(), Opacity::OPAQUE);
            image.mode_blit(0, 0, bitmap, &rect, opaque, BlendMode::Default);
            { image.pixels().iter() }
                .flat_map(|pixel| pixel.to_le_bytes())
                .collect()
        }
        None => Vec::new(),
    };
    deflate::zlib(&pixels)
}

/// The Maniac patch has the size of a canvas in the 8 bytes of `current_bot_trans`, which has no
/// other use in its engine.
fn size_as_number(width: i32, height: i32) -> f64 {
    f64::from_bits(u64::from(width as u32) | u64::from(height as u32) << 32)
}

/// Reads the image that [`write_canvas`] has written. `None` if it is damaged, with a warning.
fn read_canvas(data: &SavePicture) -> Option<Bitmap> {
    let size = data.current_bot_trans.to_bits();
    let (width, height) = (size as u32, (size >> 32) as u32);
    let length = width.wrapping_mul(height).wrapping_mul(4) as usize;
    // A small file can stand for any number of bytes
    if length as u64 > 4 * MAX_PIXELS {
        output::warning(format_args!(
            "LoadCanvas (Pic {}): The image is too large",
            data.id
        ));
        return None;
    }
    // The original decompresses all of it before it compares the length
    let pixels = match decompress(&data.maniac_image_data, length) {
        Ok(pixels) => pixels,
        Err(error) => {
            output::warning(format_args!(
                "LoadCanvas (Pic {}}}: inflate failed (err={error})",
                data.id
            ));
            return None;
        }
    };
    if pixels.len() != length {
        output::warning(format_args!(
            "LoadCanvas (Pic {}): Wrong buffer size",
            data.id
        ));
        return None;
    }
    // The original stops with an error if there is no such image
    let mut bitmap = Bitmap::new(width as i32, height as i32, true)?;
    let bytes = pixels.as_chunks::<4>().0;
    for (pixel, bytes) in bitmap.pixels_mut().iter_mut().zip(bytes) {
        *pixel = u32::from_le_bytes(*bytes);
    }
    Some(bitmap)
}

/// `inflate`, and not much more than `length` bytes. The error is the number of zlib.
fn decompress(bytes: &[u8], length: usize) -> Result<Vec<u8>, i32> {
    const CHUNK: usize = 16384;
    const NEEDS_DICTIONARY: i32 = 2;
    const DATA_ERROR: i32 = -3;
    const BUFFER_ERROR: i32 = -5;
    let mut state = Decompress::new(true);
    let mut result = Vec::new();
    let mut chunk = [0; CHUNK];
    while result.len() <= length {
        let (read, written) = (state.total_in(), state.total_out());
        let input = &bytes[(read as usize).min(bytes.len())..];
        let status = state.decompress(input, &mut chunk, FlushDecompress::None);
        let new = (state.total_out() - written) as usize;
        match status {
            Err(error) if error.needs_dictionary().is_some() => return Err(NEEDS_DICTIONARY),
            Err(_) => return Err(DATA_ERROR),
            Ok(Status::StreamEnd) => {
                result.extend(&chunk[..new]);
                return Ok(result);
            }
            Ok(_) if new == 0 && state.total_in() == read => return Err(BUFFER_ERROR),
            Ok(_) => result.extend(&chunk[..new]),
        }
    }
    Ok(result)
}

/// The original makes every picture up to the ID and runs out of memory for huge IDs. So many
/// need 3.5 GB there. The 2003 test game shows a picture with the ID 3000000.
const MAX_PICTURES: i32 = 10_000_000;

/// Limit of this port for those that were shown or moved
const MAX_USED_PICTURES: usize = 1 << 18;

/// Limit of this port: a saved game has all pictures up to the highest ID, and each of them needs
/// 280 bytes of memory until the file is written.
pub const MAX_SAVED_PICTURES: i32 = 3_500_000;

/// `Show`. False if there is no image for it.
pub fn show(game: &mut Game, id: i32, params: &ShowParams) -> bool {
    if !game.pictures.is_possible(id) {
        return false;
    }
    let is_shown = game.pictures.get_mut(id).show(params);
    if is_shown {
        request_picture_sprite(game, id);
    } else {
        remove_image(&mut game.view, id);
    }
    is_shown
}

pub fn move_(game: &mut Game, id: i32, params: &MoveParams) {
    if !game.pictures.is_possible(id) {
        return;
    }
    game.pictures.get_mut(id).move_(&game.env, params);
}

/// `Erase` for all pictures from `first` to `last`
pub fn erase_range(game: &mut Game, first: i32, last: i32) {
    if first <= last {
        for (id, picture) in game.pictures.used.range_mut(first..=last) {
            picture.erase(&mut game.windows);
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
    let Some(picture) = game.pictures.get(id) else {
        return;
    };
    if picture.data.name.is_empty() {
        // The last image stays
        if game.env.is_patch_maniac() {
            load_canvas(game, id);
        }
        return;
    }
    if game.exit_flag {
        // A program that ends loads nothing any more
        return;
    }
    let data = &picture.data;
    let bitmap = cache::picture(game, &data.name, data.use_transparent_color);
    set_image(game, id, bitmap);
    on_picture_show(game, id);
}

/// `CreateSprite` and `SetBitmap`
fn set_image(game: &mut Game, id: i32, bitmap: Rc<Bitmap>) {
    let Game { view, env, .. } = game;
    if let Some(picture) = game.pictures.used.get_mut(&id) {
        picture.image_size = Some((bitmap.width(), bitmap.height()));
        let sprite = view.pictures.entry(id).or_insert_with(|| {
            view.list.add(Id::Picture(id));
            SpritePicture::new(id, env)
        });
        picture.has_sheets = sprite.has_sheets;
        sprite.set_bitmap(Some(bitmap));
    }
}

/// `OnPictureShow` and `ApplyOrigin`
fn on_picture_show(game: &mut Game, id: i32) {
    let is_battle = game.is_battle_running();
    let sprite = game.view.pictures.get_mut(&id);
    if let (Some(sprite), Some(picture)) = (sprite, game.pictures.used.get_mut(&id)) {
        sprite.on_picture_show(&game.env, &picture.data, is_battle);
        picture.apply_origin(false);
    }
}

/// `LoadCanvas`: the image of a changed picture from a saved game
fn load_canvas(game: &mut Game, id: i32) {
    let Some(picture) = game.pictures.used.get_mut(&id) else {
        return;
    };
    if picture.data.maniac_image_data.is_empty() {
        return;
    }
    if let Some(bitmap) = read_canvas(&picture.data) {
        picture.data.maniac_image_data = Vec::new();
        picture.data.easyrpg_type = SavePicture::EASYRPG_TYPE_CANVAS;
        // Sic: without `OnPictureShow`
        set_image(game, id, Rc::new(bitmap));
    }
}

/// `AttachWindow`: the picture gets an image for a window of this size.
pub fn attach_window(game: &mut Game, id: i32, width: i32, height: i32) {
    if id <= 0 {
        return;
    }
    let pictures = &mut game.pictures;
    pictures.window_number += 1;
    // The address of the window in the original
    let name = format!(
        "Window:addr={},w={width},h={height}",
        pictures.window_number
    );
    let data = &mut pictures.get_mut(id).data;
    data.easyrpg_type = SavePicture::EASYRPG_TYPE_WINDOW;
    let Some(mut bitmap) = Bitmap::new(width, height, data.use_transparent_color) else {
        game.error(format_args!("Couldn't create {width}x{height} image."));
        return;
    };
    bitmap.set_id(name);
    set_image(game, id, Rc::new(bitmap));
    on_picture_show(game, id);
}

/// For `Edit picture`: the sprite of the picture gets an image that can be changed, with what it
/// shows now.
pub fn make_canvas(game: &mut Game, id: i32, sprite: &mut Sprite) {
    let Some(picture) = game.pictures.used.get_mut(&id) else {
        return;
    };
    if picture.is_window_attached() {
        // The sprite has drawn the window more than once into it
        if let (Some(window), Some(bitmap)) = (game.windows.get(id), sprite.bitmap_mut()) {
            bitmap.clear();
            window.draw(bitmap);
        }
    } else if picture.is_normal_picture()
        && let Some(bitmap) = sprite.bitmap()
        && let Some(mut copy) = Bitmap::from_part(bitmap, &bitmap.rect(), true)
    {
        // The image is also in the cache
        copy.set_id(format!("Canvas://{}", bitmap.id()));
        let rect = sprite.src_rect;
        sprite.set_bitmap(Some(Rc::new(copy)));
        sprite.src_rect = rect;
    }
    picture.data.name.clear();
    picture.data.easyrpg_type = SavePicture::EASYRPG_TYPE_CANVAS;
}

/// `MovePicture`: the picture gets another ID. What was there is erased. An ID below 1 stands
/// for an empty picture.
pub fn move_picture(game: &mut Game, from: i32, to: i32) {
    if from == to || from.max(to) > MAX_PICTURES {
        return;
    }
    if to > 0 {
        game.pictures.get_mut(to);
        erase_range(game, to, to);
    }
    swap_picture(game, from, to);
}

/// `SwapPicture`
pub fn swap_picture(game: &mut Game, id1: i32, id2: i32) {
    let last = id1.max(id2);
    let is_possible = [id1, id2].iter().all(|id| game.pictures.is_possible(*id));
    if id1 == id2 || last <= 0 || !is_possible {
        return;
    }
    game.pictures.get_mut(last);
    let is_battle = game.is_battle_running();
    let Game {
        pictures,
        windows,
        view,
        env,
        ..
    } = game;
    // One that nobody sees for an ID below 1
    let mut take = |id: i32| {
        if id > 0 {
            pictures.get_mut(id);
        }
        pictures.used.remove(&id).unwrap_or_else(|| {
            Picture::from_save(SavePicture {
                id,
                ..Default::default()
            })
        })
    };
    let (mut first, mut second) = (take(id1), take(id2));
    if first.is_window_attached() || second.is_window_attached() {
        windows.swap_window(id1, id2);
    }
    std::mem::swap(&mut first.data.id, &mut second.data.id);

    let sprites = [id1, id2].map(|id| view.pictures.remove(&id));
    let moved = [(id2, &second), (id1, &first)];
    for (sprite, (id, picture)) in sprites.into_iter().zip(moved) {
        if let (Some(mut sprite), 1..) = (sprite, id) {
            // Sic: with the layer of the picture that is at the new place until now
            sprite.set_picture_id(id, env, &picture.data, is_battle);
            view.pictures.insert(id, sprite);
        }
    }
    view.list.change_ids(|id| match id {
        Id::Picture(id) if id == id1 => Id::Picture(id2),
        Id::Picture(id) if id == id2 => Id::Picture(id1),
        other => other,
    });
    for (id, picture) in [(id1, second), (id2, first)] {
        if id > 0 {
            pictures.used.insert(id, picture);
        }
    }
}

pub fn update(game: &mut Game, is_battle: bool) {
    let angles = runtime_patches::picture_angles(game);
    let pictures = &mut game.pictures;
    pictures.frame_counter = pictures.frame_counter.wrapping_add(1);
    // Empty pictures belong to the map
    if !is_battle && game.env.is_rpg2k3e_commands() {
        pictures.updates = pictures.updates.wrapping_add(1);
    }
    for (id, picture) in &mut pictures.used {
        let had_image = picture.image_size.is_some();
        let windows = &mut game.windows;
        picture.update(&game.env, windows, is_battle, angles, &game.variables);
        if had_image && picture.image_size.is_none() {
            remove_image(&mut game.view, *id);
        }
    }
}

pub fn on_map_change(game: &mut Game) {
    for (id, picture) in &mut game.pictures.used {
        if picture.data.flags.erase_on_map_change {
            picture.erase(&mut game.windows);
            remove_image(&mut game.view, *id);
        }
    }
}

pub fn on_battle_end(game: &mut Game) {
    for (id, picture) in &mut game.pictures.used {
        if picture.data.flags.erase_on_battle_end {
            picture.erase(&mut game.windows);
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

#[cfg(test)]
mod tests {
    use super::super::{save, testing};
    use super::*;

    /// 4 GB of pixels in a file of 4 MB, but only the first bytes of it
    #[test]
    fn canvas_that_is_too_large() {
        let size = |width: u32, height: u32| u64::from(width) | u64::from(height) << 32;
        let message = |size| {
            let data = SavePicture {
                id: 5,
                current_bot_trans: f64::from_bits(size),
                maniac_image_data: vec![0x78, 0x9C, 0x63],
                ..Default::default()
            };
            output::take_messages();
            assert!(read_canvas(&data).is_none());
            output::take_messages().remove(0).text
        };
        assert!(message(size(32768, 32767)).ends_with("is too large"));
        assert!(!message(size(320, 240)).ends_with("is too large"));
    }

    /// All pictures up to this ID would need 3 GB of memory for the saved game.
    #[test]
    fn too_many_pictures_to_save() {
        let mut game = testing::game_with(testing::database(), testing::map_with(vec![]));
        move_(&mut game, 1000, &MoveParams::default());
        assert!(save::make_file(&mut game, 1).is_ok());
        move_(&mut game, MAX_PICTURES, &MoveParams::default());
        assert!(save::make_file(&mut game, 1).is_err());
    }

    #[test]
    fn too_many_pictures_at_once() {
        let mut game = testing::game_with(testing::database(), testing::map_with(vec![]));
        for id in 1..MAX_USED_PICTURES as i32 + 10 {
            move_(&mut game, id, &MoveParams::default());
        }
        assert_eq!(game.pictures.used.len(), MAX_USED_PICTURES);
        swap_picture(&mut game, 1, MAX_PICTURES);
        assert_eq!(game.pictures.count(), MAX_USED_PICTURES as i32);
    }
}
