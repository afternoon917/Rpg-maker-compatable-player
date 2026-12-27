//! Commands of the Maniac patch for pictures: `src/game_interpreter.cpp`.

use std::rc::Rc;

use super::command::Command;
use super::shared::*;
use crate::engine::async_op::AsyncOp;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::maniac_pixels::{
    decode_string_to_int, pixels_to_variables, variables_to_pixels,
};
use crate::engine::output;
use crate::engine::pictures::{self, Params, ShowParams};
use crate::engine::variables::Op;
use crate::engine::view::cache;
use crate::engine::view::sprite::Sprite;
use crate::engine::windows::{self, WindowParams};
use crate::files::path;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::blend_mode::BlendMode;
use crate::gfx::png;
use crate::gfx::rect::Rect;
use crate::lcf::{
    SaveEasyRpgText, SaveEasyRpgTextFlags, SaveEasyRpgWindow, SaveEasyRpgWindowFlags, SavePicture,
};

/// `CommandManiacShowStringPicture`
pub fn command_maniac_show_string_picture(
    game: &mut Game,
    id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let modes = com.param(0);
    let value = |shift, index| value_or_variable_digit(game, modes, shift, com.param(index));
    let picture_id = value(0, 1);
    if picture_id <= 0 {
        game.error(format_args!(
            "ShowStringPic: Requested invalid picture id ({picture_id})"
        ));
        return true;
    }

    let magnify = value(2, 4);
    let transparency = value(3, 5);
    let effect_mode = com.param(10);
    let images = com.param(12);
    let flags = com.param(13);
    let mut effect_power = com.param(11);
    if effect_mode == SavePicture::EFFECT_MANIAC_FIXED_ANGLE {
        effect_power = value_or_variable_digit(game, flags, 6, effect_power);
        let divisor = value_or_variable_digit(game, flags, 7, com.param(21));
        effect_power = effect_power.wrapping_div(if divisor == 0 { 1 } else { divisor });
    }
    let params = Params {
        position_x: value(1, 2),
        position_y: value(1, 3),
        magnify_width: magnify,
        // The highest bit in use says that there is a height. With an effect there is none
        magnify_height: if com.param_count() > 23 && modes >= 0x1000_0000 && effect_mode == 0 {
            value_or_variable_digit(game, modes >> 1, 7, com.param(23))
        } else {
            magnify
        },
        top_trans: transparency,
        bottom_trans: transparency,
        red: com.param(6),
        green: com.param(7),
        blue: com.param(8),
        saturation: com.param(9),
        effect_mode,
        effect_power,
        blend_mode: match images & 0xF {
            1 => BlendMode::Multiply as i32,
            2 => BlendMode::Additive as i32,
            3 => BlendMode::Overlay as i32,
            _ => BlendMode::Default as i32,
        },
        flip_x: images & 16 != 0,
        flip_y: images & 32 != 0,
        origin: (modes >> 24) & 0xF,
    };
    let text_flags = com.param(14);
    let show = ShowParams {
        params,
        map_layer: com.param(15),
        battle_layer: com.param(16),
        flags: com.param(17),
        fixed_to_map: flags & 0xFF != 0,
        use_transparent_color: text_flags & 0xFF != 0,
        ..Default::default()
    };
    let has = |bit: u32| flags & (1 << bit) != 0;

    let (width, height) = (value(4, 18), value(4, 19));
    if width < 0 || height < 0 {
        output::warning(format_args!(
            "ShowStringPic: Invalid window dimension {width}x{height} (id={picture_id})"
        ));
        return true;
    }

    // The character between two parts is the mode of the second one: 1 for a text, 2 for the
    // number of a string variable and 3 for the one of a variable with that number
    let is_mode = |character: char| matches!(character, '\u{1}'..='\u{3}');
    let mut modes_of_parts = com.string.chars().filter(|character| is_mode(*character));
    let mut mode = || modes_of_parts.next().map_or(0, |mode| mode as i32 - 1);
    let mut parts = com.string.split(is_mode).skip(1);
    let (Some(text), Some(system), Some(font)) = (parts.next(), parts.next(), parts.next()) else {
        output::warning(format_args!(
            "ShowStringPic: Bad text arg (id={picture_id})"
        ));
        return true;
    };
    let strings = &game.strings;
    let text = match (mode(), com.param_count()) {
        (mode, 23..) => strings.get_with_mode(text, mode, com.param(22), &game.variables),
        _ => text,
    };
    let name = |name: &str, mode: i32, what: &str| {
        if mode <= 0 {
            return Some(name.to_owned());
        }
        let Some(number) = decode_string_to_int(name) else {
            output::warning(format_args!(
                "ShowStringPic: Bad {what} name arg (id={picture_id}, arg={name})"
            ));
            return None;
        };
        let name = strings.get_with_mode(name, mode, number, &game.variables);
        Some(name.to_owned())
    };
    let Some(system_name) = name(system, mode(), "system") else {
        return true;
    };
    let Some(font_name) = name(font, mode(), "font") else {
        return true;
    };

    let text = SaveEasyRpgText {
        text: text.to_owned(),
        position_x: 0,
        position_y: 0,
        font_name,
        font_size: value(5, 20),
        letter_spacing: (text_flags >> 8) & 0xFF,
        line_spacing: (text_flags >> 16) & 0xFF,
        flags: SaveEasyRpgTextFlags {
            draw_gradient: !has(13),
            draw_shadow: !has(14),
            bold: has(15),
            italic: false,
        },
    };
    let window = SaveEasyRpgWindow {
        id: picture_id,
        texts: vec![text],
        width,
        height,
        system_name,
        // 0 is none, 1 stretched and 2 tiled. In the data of the engine none is the last one
        message_stretch: match (flags >> 8) & 0xF {
            0 => 2,
            stretch => stretch - 1,
        },
        flags: SaveEasyRpgWindowFlags {
            draw_frame: !has(12),
            border_margin: !has(16),
        },
    };
    if windows::create(game, picture_id, WindowParams { show, window }) {
        game.interpreter_mut(id).async_op = Some(AsyncOp::Yield);
    }
    true
}

/// Takes the sprite of a picture out of the view, with its state of now, for `action`. `None`
/// if the picture has no sprite.
fn with_sprite<T>(
    game: &mut Game,
    picture_id: i32,
    action: impl FnOnce(&mut Game, &mut Sprite) -> T,
) -> Option<T> {
    let mut picture = game.view.pictures.remove(&picture_id)?;
    picture.refresh_state(game);
    let result = action(game, &mut picture.sprite);
    game.view.pictures.insert(picture_id, picture);
    Some(result)
}

/// An area of what the sprite shows of its image
fn area_of(sprite: &Sprite, x: i32, y: i32, width: i32, height: i32) -> Rect {
    let (x, y) = (
        sprite.src_rect.x.wrapping_add(x),
        sprite.src_rect.y.wrapping_add(y),
    );
    Rect::new(x, y, width, height)
}

fn exists(game: &Game, picture_id: i32) -> bool {
    { game.pictures.get(picture_id) }.is_some_and(|picture| picture.exists())
}

/// `CommandManiacGetPictureInfo`
pub fn command_maniac_get_picture_info(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let picture_id = value_or_variable_digit(game, com.param(0), 0, com.param(3));
    if picture_id <= 0 {
        output::warning(format_args!(
            "ManiacGetPictureInfo: Invalid picture ID {picture_id}"
        ));
        return true;
    }
    let is_there = exists(game, picture_id);
    let has_sprite = game.view.pictures.contains_key(&picture_id);
    if is_there && !has_sprite {
        output::debug(format_args!(
            "ManiacGetPictureInfo: Picture {picture_id} has no sprite"
        ));
    }
    if com.param(1) == 3 {
        if is_there {
            with_sprite(game, picture_id, |game, sprite| {
                get_pixels(game, sprite, com);
            });
        }
        return true;
    }
    let mut info = [0; 4];
    if is_there && has_sprite {
        let size = |_: &mut Game, sprite: &mut Sprite| (sprite.width(), sprite.height());
        let size = with_sprite(game, picture_id, size).unwrap_or_default();
        info = picture_info(game, picture_id, size, com);
    }
    let variables = [4, 5, 6, 7].map(|index| com.param(index));
    for (variable, value) in variables.into_iter().zip(info) {
        game.variables.op(variable, Op::Set, value);
    }
    for variable in variables {
        game.map.set_need_refresh_for_var_change(variable);
    }
    true
}

/// The kind of information 3: pixels go into variables.
fn get_pixels(game: &mut Game, sprite: &mut Sprite, com: &Command) {
    let value = |shift, index| value_or_variable_digit(game, com.param(0), shift, com.param(index));
    let area = area_of(sprite, value(1, 4), value(2, 5), value(3, 6), value(4, 7));
    let first_variable = value(5, 8);
    let has_effects = com.param(2) & 1 != 0;
    let ignore_alpha = com.param(2) & 2 != 0;
    let bitmap = match has_effects && sprite.has_prepared_effects() {
        true => sprite.refresh_bitmap(game),
        false => sprite.bitmap().cloned(),
    };
    // A sprite without an image crashes the original
    let Some(bitmap) = bitmap else {
        return;
    };
    if pixels_to_variables(game, &bitmap, area, first_variable, ignore_alpha) {
        game.map.set_need_refresh(true);
    }
}

/// Position and size, or the four sides
fn picture_info(game: &Game, picture_id: i32, size: (i32, i32), com: &Command) -> [i32; 4] {
    let Some(picture) = game.pictures.get(picture_id) else {
        return [0; 4];
    };
    let data = &picture.data;
    let round = |value: f64| value.round_ties_even() as i32;
    let zoom = |size: i32, percent: f64| round(f64::from(size) * percent / 100.0);
    let (width, height) = size;
    let (mut x, mut y, mut width, mut height) = match com.param(1) {
        0 => (round(data.current_x), round(data.current_y), width, height),
        1 => (
            round(data.current_x),
            round(data.current_y),
            zoom(width, data.current_magnify),
            zoom(height, data.maniac_current_magnify_height),
        ),
        2 => (
            round(data.finish_x),
            round(data.finish_y),
            zoom(width, data.finish_magnify.into()),
            zoom(height, data.maniac_finish_magnify_height.into()),
        ),
        info_type => {
            output::warning(format_args!(
                "ManiacGetPictureInfo: Unknown info type {info_type}"
            ));
            (0, 0, width, height)
        }
    };
    match com.param(2) {
        // The center
        0 => {}
        // The corner
        origin @ (1 | 2) => {
            x = x.wrapping_sub(width / 2);
            y = y.wrapping_sub(height / 2);
            // Left, top, right and bottom
            if origin == 2 {
                width = width.wrapping_add(x);
                height = height.wrapping_add(y);
            }
        }
        origin => output::warning(format_args!(
            "ManiacGetPictureInfo: Unknown origin {origin}"
        )),
    }
    [x, y, width, height]
}

/// `CommandManiacChangePictureId`
pub fn command_maniac_change_picture_id(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    // No game has so many pictures, and the original needs memory for all of them
    const MAX_SIZE: i32 = 100_000;
    if !game.env.is_patch_maniac() {
        return true;
    }
    let from = value_or_variable_bitfield(game, com, 1, 0, 2);
    let size = value_or_variable_bitfield(game, com, 1, 1, 3);
    let mut to = value_or_variable_bitfield(game, com, 1, 2, 4);
    let ignore_error = com.param(5) != 0;
    if size <= 0 {
        return true;
    }
    let is_valid = |name: &str, end: &str, id: i32| {
        if id <= 0 {
            let message =
                format_args!("Maniac ChangePictureId {name} ({end}): Invalid Picture ID {id}");
            match ignore_error {
                true => output::debug(message),
                false => output::warning(message),
            }
        }
        id > 0
    };
    let name = match com.param(0) {
        0 => "Move",
        1 => "Swap",
        2 => "Slide",
        operation => {
            output::warning(format_args!(
                "Maniac ChangePictureId: Unknown operation {operation}"
            ));
            return true;
        }
    };
    if name == "Slide" {
        to = to.wrapping_add(from);
    }
    for number in 0..size.min(MAX_SIZE) {
        // From the end if a picture would come to the place of one that has not moved yet
        let number = if to > from { size - 1 - number } else { number };
        let (from, to) = (from.wrapping_add(number), to.wrapping_add(number));
        if !is_valid(name, "Source", from) && name == "Swap" {
            continue;
        }
        is_valid(name, "Dest", to);
        match name {
            "Swap" => pictures::swap_picture(game, from, to),
            _ => pictures::move_picture(game, from, to),
        }
    }
    true
}

/// `CommandManiacEditPicture`
pub fn command_maniac_edit_picture(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let value = |shift, index| value_or_variable_digit(game, com.param(0), shift, com.param(index));
    let picture_id = value(0, 1);
    if picture_id <= 0 {
        output::warning(format_args!(
            "ManiacEditPicture: Invalid picture ID {picture_id}"
        ));
        return true;
    }
    if !exists(game, picture_id) {
        output::debug(format_args!(
            "ManiacEditPicture: Picture {picture_id} does not exist"
        ));
        return true;
    }
    let (x, y, width, height) = (value(1, 2), value(2, 3), value(3, 4), value(4, 5));
    let first_variable = value(5, 6);
    // Without a flag the area is empty before the pixels are drawn on it
    let replaces_all = com.param(7) & 1 != 0;
    let skips_transparent = com.param(7) & 2 != 0;
    let clear = !replaces_all && !skips_transparent;

    let result = with_sprite(game, picture_id, |game, sprite| {
        pictures::make_canvas(game, picture_id, sprite);
        let area = area_of(sprite, x, y, width, height);
        // A sprite without an image crashes the original
        if let Some(bitmap) = sprite.bitmap_mut()
            && variables_to_pixels(game, bitmap, area, first_variable, clear, replaces_all)
        {
            sprite.dirty = true;
        }
    });
    if result.is_none() {
        output::debug(format_args!(
            "ManiacEditPicture: Picture {picture_id} has no sprite"
        ));
    }
    true
}

/// `CommandManiacWritePicture`
pub fn command_maniac_write_picture(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let mut name = command_string_or_variable_bitfield(game, com, 0, 1, 3).to_owned();
    if name.is_empty() {
        output::warning(format_args!("ManiacSaveImage: Filename is empty"));
        return true;
    }
    let target = com.param(1);
    let image = match target {
        0 => {
            let screen = game.view.screen();
            screen.and_then(|screen| {
                let rect = screen.rect();
                Some((Rc::new(Bitmap::from_part(screen, &rect, false)?), rect))
            })
        }
        1 => {
            let picture_id = value_or_variable_bitfield(game, com, 0, 0, 2);
            match image_of_picture(game, picture_id, com.param(4)) {
                Ok(image) => image,
                Err(()) => return true,
            }
        }
        _ => {
            output::warning(format_args!(
                "ManiacSaveImage: Unsupported target type {target}"
            ));
            return true;
        }
    };
    let Some((bitmap, rect)) = image else {
        output::debug(format_args!(
            "ManiacSaveImage: Nothing to save (Target {target})"
        ));
        return true;
    };

    if !name.to_lowercase().ends_with(".png") {
        name += ".png";
    }
    let file = png::write_part(&bitmap, &rect);
    let bytes = file.as_deref().unwrap_or_default();
    if game.files.save.write_below(&name, bytes).is_err() {
        output::warning(format_args!(
            "ManiacSaveImage: Failed to open file for writing: {name}"
        ));
        return true;
    }
    if file.is_none() {
        // An image without a size; the file stays empty
        output::warning(format_args!("ImagePNG::WritePNG: error writing PNG file"));
    }
    // Not only the images that can have changed
    let canonical = path::canonical(&name);
    let folder = canonical.split('/').next().unwrap_or_default();
    game.images.invalidate(folder);
    true
}

/// What `Write picture` puts into a file for a picture. The error is that there is no picture,
/// and it was said already.
fn image_of_picture(
    game: &mut Game,
    picture_id: i32,
    flags: i32,
) -> Result<Option<(Rc<Bitmap>, Rect)>, ()> {
    let has_effects = flags & 1 != 0;
    let is_opaque = flags & 2 != 0;
    if picture_id <= 0 {
        output::warning(format_args!(
            "ManiacWriteImage: Invalid picture ID {picture_id}"
        ));
        return Err(());
    }
    if !exists(game, picture_id) {
        output::debug(format_args!(
            "ManiacWriteImage: Picture {picture_id} does not exist"
        ));
        return Err(());
    }
    let image = with_sprite(game, picture_id, |game, sprite| {
        let picture = game.pictures.get(picture_id)?;
        // Only an image of a file can get another transparency
        let bitmap = match picture.is_normal_picture() {
            true => cache::picture(game, &picture.data.name, !is_opaque),
            false => sprite.bitmap()?.clone(),
        };
        let bitmap = match has_effects && sprite.has_prepared_effects() {
            true => sprite.refresh_bitmap(game)?,
            false => bitmap,
        };
        Some((bitmap, sprite.src_rect))
    });
    if image.is_none() {
        output::debug(format_args!(
            "ManiacWriteImage: Picture {picture_id} has no sprite"
        ));
    }
    image.ok_or(())
}
