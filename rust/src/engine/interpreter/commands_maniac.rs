//! Commands of the Maniac patch for values, saved games, input and the map:
//! `src/game_interpreter.cpp`.

use super::command::Command;
use super::shared::*;
use super::{EventType, ExecutionType, current_event_id, dispatch, push};
use crate::engine::async_op::AsyncOp;
use crate::engine::command_list::CommandList;
use crate::engine::game::{CharId, Game, InterpreterId};
use crate::engine::interpreter;
use crate::engine::keys::Key;
use crate::engine::map_data::{BLOCK_F_INDEX, chip_id_to_index};
use crate::engine::pictures::{self, Params, ShowParams};
use crate::engine::runtime_patches::key_of_virtual;
use crate::engine::scene::SceneKind;
use crate::engine::variables::{Op, Variables};
use crate::engine::vehicle::VehicleType;
use crate::engine::view::spriteset_map;
use crate::engine::{global_save, maniac_patch, maniac_pixels, map, map_tiles, output, strings};
use crate::files::savegame_name;
use crate::gfx::rect::Rect;
use crate::lcf::{self, EventCommand, Save, SaveEventExecFrame};

/// `Game_Variables::Set`. Most of these commands refresh the events once at their end.
fn set(game: &mut Game, id: i32, value: i32) {
    game.variables.op(id, Op::Set, value);
}

/// `Game_Strings::Asg`
fn set_string(game: &mut Game, id: i32, text: &str) {
    // There is a warning already if all strings together are too long
    let _ = strings::assign(game, id.into(), text);
}
/// The most parameters that a `Call command` can take from variables. The original has no limit
/// and asks for as much memory as the command says.
const MAX_CALL_PARAMETERS: i32 = 1 << 20;

/// `CommandManiacGetGameInfo`
pub fn command_maniac_get_game_info(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let digit = |shift, index| value_or_variable_digit(game, com.param(0), shift, com.param(index));
    let area = |game: &Game| {
        [3, 4, 5, 6].map(|index| {
            let shift = index as u32 - 3;
            value_or_variable_digit(game, com.param(0), shift, com.param(index))
        })
    };
    let var = com.param(2);
    let pair = match com.param(1) {
        0 => Some((game.map.tiles_x(), game.map.tiles_y())),
        1 => {
            let area = area(game);
            if area[2] <= 0 || area[3] <= 0 {
                return true;
            }
            tiles_to_variables(game, area, com.param(2), com.param(7));
            None
        }
        2 => Some((game.env.screen_width, game.env.screen_height)),
        3 => {
            // What is on the screen, so that of the last frame
            let [x, y, width, height] = area(game);
            let area = Rect::new(x, y, width, height);
            let ignore_alpha = com.param(2) & 1 != 0;
            let Some(screen) = game.view.screen().cloned() else {
                return true;
            };
            if !maniac_pixels::pixels_to_variables(game, &screen, area, com.param(7), ignore_alpha)
            {
                return true;
            }
            None
        }
        4 => {
            let peek = digit(2, 4);
            call_to_variables(game, id, peek, var);
            None
        }
        5 => {
            let chipset = map::chipset(game).map_or(0, |chipset| chipset.id);
            set(game, var, chipset);
            None
        }
        6 | 7 => {
            let is_other = com.param(4) == 1;
            let is_dynamic = com.param(6) == 1;
            let image = match com.param(1) {
                6 if is_other => {
                    let data = &game.system.data;
                    Some((data.face_name.clone(), data.face_id))
                }
                6 => actor_image(game, digit(0, 5), true, is_dynamic),
                _ => {
                    let which = digit(0, 5);
                    // Sic: an actor only counts if there is an event with this ID
                    interpreter::get_character(game, id, which, "GetGameInfo").and_then(
                        |character| match is_other {
                            true => Some(character_image(game, character, is_dynamic)),
                            false => actor_image(game, which, false, is_dynamic),
                        },
                    )
                }
            };
            let Some((name, index)) = image else {
                return true;
            };
            set_string(game, var, &name);
            set(game, com.param(3), index);
            None
        }
        8 => Some((game.map.info.position_x >> 4, game.map.info.position_y >> 4)),
        9 => Some((game.screen.shake_offset_x(), game.screen.shake_offset_y())),
        10 => {
            let music = game.system.data.current_music.clone();
            set_string(game, var, &music.name);
            let values = [music.fadein, music.volume, music.tempo, music.balance];
            for (offset, value) in (0..).zip(values) {
                set(game, com.param(3).wrapping_add(offset), value);
            }
            None
        }
        _ => None,
    };
    if let Some((first, second)) = pair {
        set(game, var, first);
        set(game, var.wrapping_add(1), second);
    }
    game.map.set_need_refresh(true);
    true
}

/// `GetTilesIdAt`: the numbers of the tiles row by row, as the editor counts them, 0 outside of the
/// map. A game can ask for any number of them; those without a variable are left out.
fn tiles_to_variables(game: &mut Game, area: [i32; 4], layer: i32, first_variable: i32) {
    let [x, y, width, height] = area;
    let count = i64::from(width) * i64::from(height);
    for offset in 0..count.min(Variables::MAX_ID.into()) as i32 {
        let x = x.wrapping_add(offset % width);
        let y = y.wrapping_add(offset / width);
        let data = &game.map.data;
        let tile = game.map.tile_index(x, y).map_or(0, |index| match layer {
            1.. => chip_id_to_index(data.upper_layer[index].into()) - BLOCK_F_INDEX,
            _ => chip_id_to_index(data.lower_layer[index].into()),
        });
        set(game, first_variable.wrapping_add(offset), tile);
    }
}

/// The state of a call on the stack: `peek` is 0 for the event that runs, 1 for the one that has
/// called it.
fn call_to_variables(game: &mut Game, id: InterpreterId, peek: i32, var: i32) {
    let last = var.wrapping_add(4);
    game.variables.op_range(var, last, Op::Set, 0);
    let stack = &game.interpreter(id).stack;
    let Some(frame) = usize::try_from(peek)
        .ok()
        .and_then(|peek| stack.iter().rev().nth(peek))
    else {
        return;
    };
    let frame = &frame.data;
    let values = [
        event_type(frame),
        frame.maniac_event_id,
        frame.maniac_event_page_id,
        execution_type(frame),
        frame.current_command.wrapping_add(1),
    ];
    for (offset, value) in (0..).zip(values) {
        set(game, var.wrapping_add(offset), value);
    }
}

/// `ManiacEventType`: 0 none, 1 map event, 2 common event, 3 battle event
fn event_type(frame: &SaveEventExecFrame) -> i32 {
    let info = frame.maniac_event_info;
    let mut bits = [0x10, 0x20, 0x40].into_iter();
    bits.position(|bit| info & bit != 0)
        .map_or(0, |index| index as i32 + 1)
}

/// `ManiacExecutionType`, 0 for "action"
fn execution_type(frame: &SaveEventExecFrame) -> i32 {
    const BATTLE_PARALLEL: i32 = 7;
    match frame.maniac_event_info & 0xF {
        kind @ ..=BATTLE_PARALLEL => kind,
        _ => 0,
    }
}

/// Name and index of the face or the sprite of an actor
fn actor_image(game: &Game, id: i32, is_face: bool, is_dynamic: bool) -> Option<(String, i32)> {
    let env = &game.env;
    let Some(actor) = game.actors.get(id) else {
        output::warning(format_args!("GetGameInfo: Invalid actor ID {id}"));
        return None;
    };
    let db = lcf::element(&env.db.actors, id);
    let (name, index) = match (is_dynamic, is_face) {
        (true, true) => actor.face(env),
        (true, false) => (actor.sprite_name(env), actor.sprite_index(env)),
        (false, true) => db.map_or(("", 0), |db| (&db.face_name, db.face_index)),
        (false, false) => db.map_or(("", 0), |db| (&db.character_name, db.character_index)),
    };
    Some((name.to_owned(), index))
}

/// Name and index of the sprite of a character. As with the patch, the player is the wrong way
/// round.
fn character_image(game: &Game, id: CharId, is_dynamic: bool) -> (String, i32) {
    let system = &game.env.db.system;
    let character = game.character(id);
    let current = (character.sprite_name.as_str(), character.sprite_id);
    let (name, index) = match (id, is_dynamic) {
        (CharId::Player, true) => ("", 0),
        (CharId::Player, false) | (_, true) => current,
        (CharId::Vehicle(which), false) => match which {
            VehicleType::Boat => (system.boat_name.as_str(), system.boat_index),
            VehicleType::Ship => (system.ship_name.as_str(), system.ship_index),
            VehicleType::Airship => (system.airship_name.as_str(), system.airship_index),
        },
        (CharId::Event(index), false) => {
            let page = game.map.events[index].active_page();
            page.map_or(("", 0), |page| {
                (page.data.character_name.as_str(), page.data.character_index)
            })
        }
    };
    (name.to_owned(), index)
}

/// `Scene_Save::GetSaveFilename`
fn savegame(game: &Game, slot: i32) -> String {
    let name = savegame_name(slot);
    game.files.save.find(&name).unwrap_or(name)
}

/// `CommandManiacGetSaveInfo`
pub fn command_maniac_get_save_info(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let number = value_or_variable(game, com.param(0), com.param(1));
    for index in 2..=5 {
        set(game, com.param(index), 0);
    }
    if number <= 0 {
        output::debug(format_args!(
            "ManiacGetSaveInfo: Invalid save number {number}"
        ));
        return true;
    }
    let bytes = game.files.save.open(&savegame(game, number));
    let Ok(bytes) = bytes.and_then(|file| file.into_bytes()) else {
        output::debug(format_args!("ManiacGetSaveInfo: Save not found {number}"));
        return true;
    };
    let Ok(save) = Save::read(&bytes, game.env.encoding) else {
        output::debug(format_args!("ManiacGetSaveInfo: Save corrupted {number}"));
        // The patch does so
        set(game, com.param(2), 8991230);
        return true;
    };

    let title = save.title;
    let (date, time) = date_and_time(lcf::to_unix_time(title.timestamp));
    let values = [date, time, title.hero_level, title.hero_hp];
    for (index, value) in (2..).zip(values) {
        set(game, com.param(index), value);
    }
    game.map.set_need_refresh(true);

    let faces = [
        (title.face1_name, title.face1_id),
        (title.face2_name, title.face2_id),
        (title.face3_name, title.face3_id),
        (title.face4_name, title.face4_id),
    ];
    for (index, (name, face)) in (8..).zip(faces) {
        let picture = value_or_variable(game, com.param(7), com.param(index));
        if picture <= 0 {
            continue;
        }
        if name.is_empty() {
            pictures::erase_range(game, picture, picture);
            continue;
        }
        let params = ShowParams {
            // Not visible until a command moves it
            params: Params {
                top_trans: 100,
                ..Default::default()
            },
            name: format!("../FaceSet/{}", name.replace('\\', "/")),
            spritesheet_cols: 4,
            spritesheet_rows: 4,
            spritesheet_frame: face,
            spritesheet_speed: 0,
            map_layer: 7,
            battle_layer: 7,
            use_transparent_color: true,
            ..Default::default()
        };
        pictures::show(game, picture, &params);
    }
    true
}

/// The numbers that `%y%m%d` and `%H%M%S` make of seconds since 1970
fn date_and_time(seconds: i64) -> (i32, i32) {
    let (days, second) = (seconds.div_euclid(86400), seconds.rem_euclid(86400));
    // From days since 1970 to the calendar, in eras of 400 years that begin in March
    let days = days + 719_468;
    let (era, day_of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = match month_from_march {
        0..=9 => month_from_march + 3,
        _ => month_from_march - 9,
    };
    let year = era * 400 + year_of_era + i64::from(month <= 2);
    let date = year.rem_euclid(100) * 10_000 + month * 100 + day;
    let time = second / 3600 * 10_000 + second / 60 % 60 * 100 + second % 60;
    (date as i32, time as i32)
}

/// `CommandManiacSave`. The game is saved between two frames, when everything is in order.
pub fn command_maniac_save(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let slot = value_or_variable(game, com.param(0), com.param(1));
    if slot <= 0 {
        output::debug(format_args!("ManiacSave: Invalid save slot {slot}"));
        return true;
    }
    let result_var = if com.param(2) != 0 { com.param(3) } else { -1 };
    game.interpreter_mut(id).async_op = Some(AsyncOp::Save { slot, result_var });
    true
}

/// `CommandManiacLoad`
pub fn command_maniac_load(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let slot = value_or_variable(game, com.param(0), com.param(1));
    if slot <= 0 {
        output::debug(format_args!("ManiacLoad: Invalid save slot {slot}"));
        return true;
    }
    let bytes = game.files.save.open(&savegame(game, slot));
    let bytes = bytes.and_then(|file| file.into_bytes());
    if !bytes.is_ok_and(|bytes| Save::read(&bytes, game.env.encoding).is_ok()) {
        output::debug(format_args!("ManiacLoad: Save not found {slot}"));
        return true;
    }
    game.interpreter_mut(id).async_op = Some(AsyncOp::Load { slot });
    true
}

/// `CommandManiacEndLoadProcess`
pub fn command_maniac_end_load_process(
    _game: &mut Game,
    _id: InterpreterId,
    _com: &Command,
) -> bool {
    true
}

/// `CommandManiacGetMousePosition`
pub fn command_maniac_get_mouse_position(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let (x, y) = game.input.mouse_position;
    set(game, com.param(0), x);
    set(game, com.param(1), y);
    game.map.set_need_refresh(true);
    true
}

/// `CommandManiacSetMousePosition`
pub fn command_maniac_set_mouse_position(
    game: &mut Game,
    _id: InterpreterId,
    _com: &Command,
) -> bool {
    if game.env.is_patch_maniac() {
        output::warning(format_args!(
            "Maniac Patch: Command SetMousePosition not supported"
        ));
    }
    true
}

/// `CommandManiacControlVarArray`
pub fn command_maniac_control_var_array(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    // The second array is only a number for some of the operations.
    let [first, length, other] = [0, 1, 2]
        .map(|at| value_or_variable_digit(game, com.param(1), at, com.param(2 + at as usize)));
    if first < 1 || length <= 0 {
        return true;
    }
    let last = first.wrapping_add(length - 1);
    let last_other = other.wrapping_add(length - 1);
    let Game {
        variables, rand, ..
    } = game;
    let mut change = |op| variables.op_array(first, last, op, other);
    match com.param(0) {
        // Copies from the left to the right, all others from the right to the left
        0 => variables.op_array(other, last_other, Op::Set, first),
        1 => variables.swap_array(first, last, other),
        2 => variables.sort_range(first, last, true),
        3 => variables.sort_range(first, last, false),
        4 => variables.shuffle_range(first, last, rand),
        5 => variables.enumerate_range(first, last, other),
        6 => change(Op::Add),
        7 => change(Op::Sub),
        8 => change(Op::Mult),
        9 => change(Op::Div),
        10 => change(Op::Mod),
        11 => change(Op::BitOr),
        12 => change(Op::BitAnd),
        13 => change(Op::BitXor),
        14 => change(Op::ShiftLeft),
        15 => change(Op::ShiftRight),
        16 => variables.deref_array(other, last_other, first),
        17 => variables.sort_sync_range(first, last, other, true),
        18 => variables.sort_sync_range(first, last, other, false),
        19 => variables.shuffle_sync_range(first, last, other, rand),
        20 => variables.op_range(first, last, Op::Set, other),
        21 => variables.reverse_range(first, last),
        22 => change(Op::Set),
        operation => output::warning(format_args!(
            "ManiacControlVarArray: Unknown operation {operation}"
        )),
    }
    game.map.set_need_refresh(true);
    true
}

/// `CommandManiacKeyInputProcEx`
pub fn command_maniac_key_input_proc_ex(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let first_variable = com.param(1);
    match com.param(0) {
        // 1 is for a game pad too, which the original leaves out
        0 | 1 => {
            for (offset, is_pressed) in (0..).zip(key_range(game)) {
                set(game, first_variable.wrapping_add(offset), is_pressed.into());
            }
        }
        2 => {
            let code = value_or_variable(game, com.param(2), com.param(3));
            let key = key_of_virtual(code);
            if key.is_none() {
                output::debug(format_args!(
                    "Maniac KeyInputProcEx: Unsupported keycode {code}"
                ));
            }
            let is_pressed = key.is_some_and(|key| game.input.raw_pressed.contains(key));
            set(game, first_variable, is_pressed.into());
        }
        _ => output::warning(format_args!("Maniac KeyInputProcEx: Joypad not supported")),
    }
    game.map.set_need_refresh(true);
    true
}

/// `ManiacPatch::GetKeyRange`. The last five are the buttons of a mouse, which are never pressed.
#[rustfmt::skip]
fn key_range(game: &Game) -> [bool; 50] {
    use Key::*;
    const KEYS: [&[Key]; 45] = [
        &[A], &[B], &[C], &[D], &[E], &[F], &[G], &[H], &[I], &[J], &[K], &[L], &[M],
        &[N], &[O], &[P], &[Q], &[R], &[S], &[T], &[U], &[V], &[W], &[X], &[Y], &[Z],
        &[N0], &[N1], &[N2], &[N3], &[N4], &[N5], &[N6], &[N7], &[N8], &[N9],
        &[LEFT], &[UP], &[RIGHT], &[DOWN], &[RETURN],
        &[SHIFT, LSHIFT, RSHIFT], &[CTRL, LCTRL, RCTRL], &[ALT, LALT, RALT], &[SPACE],
    ];
    let mut pressed = [false; 50];
    for (pressed, keys) in pressed.iter_mut().zip(KEYS) {
        *pressed = keys.iter().any(|key| game.input.raw_pressed.contains(*key));
    }
    pressed
}

/// `CommandManiacRewriteMap`
pub fn command_maniac_rewrite_map(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() || !game.scenes.contains(SceneKind::Map) {
        return true;
    }
    let [tile, x_start, y_start, width, height] = [3, 4, 5, 6, 7].map(|index| {
        let shift = index as u32 - 3;
        value_or_variable_digit(game, com.param(0), shift, com.param(index))
    });
    let is_from_variables = com.param(1) != 0;
    let is_upper = com.param(2) != 0;
    let is_joined = com.param(8) == 0;

    // Only what is on the map, however large the area is
    let on_map =
        |start: i32, length: i32, size: i32| start.max(0)..start.saturating_add(length).min(size);
    for y in on_map(y_start, height, game.map.tiles_y()) {
        for x in on_map(x_start, width, game.map.tiles_x()) {
            let index = if is_from_variables {
                let offset = (y - y_start).wrapping_mul(width).wrapping_add(x - x_start);
                game.variables.get(tile.wrapping_add(offset))
            } else {
                tile
            };
            let data = &mut game.map.data;
            match is_upper {
                true => map_tiles::replace_upper(data, x, y, index),
                false => map_tiles::replace_lower(data, x, y, index, is_joined),
            }
        }
    }
    spriteset_map::on_tiles_changed(game, is_upper.into());
    true
}

/// `CommandManiacControlGlobalSave`
pub fn command_maniac_control_global_save(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let operation = com.param(0);
    match operation {
        0 => global_save::load(game),
        1 => global_save::close(game),
        2 | 3 => {
            global_save::save(game, operation == 3);
        }
        4 | 5 => {
            // If it was closed, it is read again
            global_save::load(game);
            let [here, global, length] = [3, 4, 5].map(|index| {
                let shift = index as u32 - 3;
                value_or_variable_digit(game, com.param(1), shift, com.param(index))
            });
            // More than all that exist would not change anything
            let length = length.min(Variables::MAX_ID);
            let is_load = operation == 4;
            for offset in 0..length {
                let (here, global) = (here.wrapping_add(offset), global.wrapping_add(offset));
                copy_global(game, com.param(2), is_load, here, global);
            }
            if is_load {
                game.map.set_need_refresh(true);
            }
        }
        _ => {}
    }
    true
}

/// One switch or variable from or to the values of all saved games
fn copy_global(game: &mut Game, kind: i32, is_load: bool, here: i32, global: i32) {
    let save = &mut game.global_save;
    match (kind, is_load) {
        (0, true) => {
            game.switches.set(here, save.switches.get(global));
        }
        (0, false) => {
            save.switches.set(global, game.switches.get(here));
        }
        (1, true) => {
            let value = save.variables.get(global);
            game.variables.op(here, Op::Set, value);
        }
        (1, false) => {
            let value = game.variables.get(here);
            save.variables.op(global, Op::Set, value);
        }
        _ => {}
    }
}

/// `CommandManiacSetGameOption`
pub fn command_maniac_set_game_option(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let value = |game: &Game, index| value_or_variable(game, com.param(0), com.param(index));
    let option = com.param(1);
    match option {
        0 => {
            let runs = value(game, 2) != 0;
            game.player_settings.video.pause_when_focus_lost = !runs;
        }
        1 => {
            let fps = value(game, 2);
            let options = &mut game.system.options;
            if fps > 0 {
                options.set_target_fps(fps);
            }
            options.fast_forward_text = com.param(3) & 16 != 0;
            match com.param(3) & 3 {
                1 => game.env.debug_flag = false,
                2 => game.env.debug_flag = true,
                _ => {}
            }
        }
        2 => {
            let limit = value(game, 2);
            output::debug(format_args!(
                "Maniac SetGameOption: Picture Limit set to {limit}"
            ));
        }
        3 => game
            .system
            .options
            .set_drawn_percentage(match com.param(2) {
                1 => 20,
                2 => 33,
                3 => 50,
                _ => 100,
            }),
        4 => game.system.options.message_mouse = value(game, 2) == 0,
        5 => {
            let origin = com.param(2);
            output::warning(format_args!(
                "Maniac SetGameOption: Reposition Battle UI (position: {origin}) not implemented."
            ));
            game.system.data.maniac_battle_origin = origin;
        }
        6 => output::warning(format_args!(
            "Maniac SetGameOption: Battle Animation limit not implemented."
        )),
        7 => {
            let (width, height) = (value(game, 2), value(game, 3));
            output::warning(format_args!(
                "Maniac SetGameOption: Custom WinFaceSize ({width}x{height}) not implemented."
            ));
            game.system.data.maniac_message_face_width = width;
            game.system.data.maniac_message_face_height = height;
        }
        _ => output::warning(format_args!(
            "Maniac SetGameOption: Unknown Operation {option}"
        )),
    }
    true
}

/// The part of `ResolveEventCommand` for a `Call command`: writes `resolved_command`. False if
/// it does not know how to read the parameters; the text and the rest are written all the same.
pub(super) fn resolve(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let modes = com.param(0);
    let code = value_or_variable_digit(game, modes, 0, com.param(1));
    let string = command_string_or_variable_bitfield(game, com, 0, 3, 4).to_owned();
    let resolved = &mut game.interpreter_mut(id).resolved_command;
    (resolved.code, resolved.string) = (code, string);
    // So that loops and branches find what belongs to them
    resolved.indent = com.indent;

    let parameters = match (modes >> 4) & 0xF {
        // In variables from here on
        mode @ (0 | 1) => {
            let first = value_or_variable(game, mode, com.param(2));
            let length = value_or_variable_digit(game, modes, 2, com.param(3));
            let ids = (0..length.min(MAX_CALL_PARAMETERS)).map(|at| first.wrapping_add(at));
            ids.map(|id| game.variables.get(id)).collect()
        }
        // In the command. The kinds of four values each are in one more parameter
        3 => {
            let length = com.param(3).min(MAX_CALL_PARAMETERS);
            let values = (0..length).map(|at| {
                let kinds = usize::try_from(com.param(2).wrapping_add(at / 4));
                let kinds = kinds.unwrap_or(usize::MAX);
                value_or_variable_bitfield(game, com, kinds, at as u32 % 4, 5 + at as usize)
            });
            values.collect()
        }
        4 => {
            // Also those that were added: the original has one value then, not none
            let codes: Vec<i32> = (5..com.param_count()).map(|at| com.param(at)).collect();
            maniac_patch::parse_expressions(game, id, &codes)
        }
        mode => {
            output::warning(format_args!(
                "Call Command: Unsupported Processing Mode: {mode}"
            ));
            return false;
        }
    };
    game.interpreter_mut(id).resolved_command.parameters = parameters;
    true
}

/// `CommandManiacCallCommand`
pub fn command_maniac_call_command(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let mut command = match resolve(game, id, com) {
        true => game.interpreter(id).resolved_command.clone(),
        // It runs itself again, until there are too many events on the stack
        false => com.to_event_command(),
    };
    match command.code {
        // What changes the place in the event has to run in it
        EventCommand::JUMP_TO_LABEL
        | EventCommand::LOOP
        | EventCommand::BREAK_LOOP
        | EventCommand::END_LOOP
        | EventCommand::END_EVENT_PROCESSING
        | EventCommand::ERASE_EVENT
        | EventCommand::CONDITIONAL_BRANCH
        | EventCommand::CONDITIONAL_BRANCH_B
        | EventCommand::SHOW_CHOICE
        | EventCommand::ENEMY_ENCOUNTER
        | EventCommand::OPEN_SHOP
        | EventCommand::SHOW_INN => {
            let handler = dispatch::handler(command.code, id, game.env.is_rpg2k());
            handler.is_none_or(|(handler, min_parameters)| {
                handler(game, id, &Command::resolved(&command, min_parameters))
            })
        }
        _ => {
            command.indent = 0;
            let commands = CommandList::new(vec![command]);
            let event_id = current_event_id(game, id);
            let source = (ExecutionType::Eval, EventType::None);
            push(game, id, source, commands, event_id, 0);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_and_time_of_a_saved_game() {
        assert_eq!(date_and_time(0), (700_101, 0));
        assert_eq!(date_and_time(951_827_696), (229, 123_456));
        // The day 0 of the file, 1899-12-30
        assert_eq!(date_and_time(-25569 * 86400 + 1), (991_230, 1));
        date_and_time(i64::MAX);
        date_and_time(i64::MIN);
    }

    #[test]
    fn keys_of_windows() {
        let expected = [
            (0, None),
            (0x08, Some(Key::BACKSPACE)),
            (0x14, Some(Key::CAPS_LOCK)),
            (0x28, Some(Key::DOWN)),
            (0x2C, None),
            (0x5A, Some(Key::Z)),
            (0x6B, Some(Key::KP_ADD)),
            (0x6C, None),
            (0x7B, Some(Key::F12)),
            (0xA4, None),
            (i32::MIN, None),
        ];
        for (code, key) in expected {
            assert_eq!(key_of_virtual(code), key, "{code:x}");
        }
        assert_eq!((0..256).filter_map(key_of_virtual).count(), 89);
    }
}
