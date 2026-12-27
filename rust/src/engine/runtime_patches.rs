//! Small patches of `RPG_RT.exe`: `src/game_runtime_patches.cpp`. Their settings are in
//! `setup/config.rs`; the patch that tells about encounters is `alert_encounter` in `map.rs`.

use std::f64::consts::PI;

use super::actors::Parameter;
use super::algo::to_int;
use super::enemy::Enemy;
use super::env::{Env, GameConfig};
use super::game::Game;
use super::keys::Key;
use super::scene::{self, SceneRequest};
use super::variables::Op;
use super::{battle, output, program};
use crate::lcf::SavePicture;

/// `OnResetGameObjects`.
///
/// The original also lets two buttons of a mouse stand for decision and cancel (`OnUpdate`),
/// which it can only do where a program has a mouse. The Android app has none.
pub fn on_reset_game_objects(game: &mut Game) {
    if game.env.config.patch_powermode != 0 {
        game.env.config.new_game = true;
        program::set_has_savegame(game);
    }
}

/// `OnLoadSavegame`
pub fn on_load_savegame(game: &mut Game) {
    program::set_has_savegame(game);
}

/// `OnVariableRangeChanged`: PowerMode2003 answers when a game writes to some variables.
#[inline]
pub fn on_variable_range_changed(game: &mut Game, first: i32, last: i32) {
    if game.env.config.patch_powermode != 0 {
        power_mode::on_variable_range_changed(game, first, last);
    }
}

/// The patch PowerMode2003: the first variables of a game give it the keyboard, the mouse,
/// a calculator and angles for pictures.
mod power_mode {
    use super::*;

    /// 1 if there is a savegame. 255 loads one and 254 ends the game.
    const CR0: i32 = 1;
    const MOUSE_X: i32 = 2;
    /// Gives the position of the mouse in this and the one before.
    const MOUSE_Y: i32 = 3;
    /// The code of a key, 0 for any
    const KEY: i32 = 4;
    const VALUE_1: i32 = 5;
    const VALUE_2: i32 = 6;
    /// What to calculate
    const CODE: i32 = 7;
    /// Above 10: the first variable with the angles of pictures
    const SPECIAL: i32 = 8;

    pub fn on_variable_range_changed(game: &mut Game, first: i32, last: i32) {
        let is_changed = |id: i32| (first..=last).contains(&id);
        if is_changed(CR0) {
            handle_commands(game);
        }
        if is_changed(MOUSE_Y) {
            handle_mouse(game);
        }
        if is_changed(KEY) {
            handle_keyboard(game);
        }
        if is_changed(CODE) {
            handle_float_computation(game);
        }
    }

    fn set(game: &mut Game, id: i32, value: i32) {
        game.variables.op(id, Op::Set, value);
    }

    fn handle_commands(game: &mut Game) {
        match game.variables.get(CR0) {
            255 if game.files.save.has_savegame() => {
                scene::set_requested_scene(game, SceneRequest::Load);
            }
            254 => game.exit_flag = true,
            _ => {}
        }
        program::set_has_savegame(game);
    }

    fn handle_mouse(game: &mut Game) {
        let (x, y) = game.input.mouse_position;
        set(game, MOUSE_X, x);
        set(game, MOUSE_Y, y);
        game.map.set_need_refresh_for_var_change(MOUSE_X);
    }

    fn handle_keyboard(game: &mut Game) {
        let pressed = &game.input.raw_pressed;
        let is_pressed = |key: Key| match key {
            Key::SHIFT => pressed.contains(Key::LSHIFT) || pressed.contains(Key::RSHIFT),
            Key::CTRL => pressed.contains(Key::LCTRL) || pressed.contains(Key::RCTRL),
            Key::ALT => pressed.contains(Key::LALT) || pressed.contains(Key::RALT),
            key => pressed.contains(key),
        };
        let code = game.variables.get(KEY);
        let answer = match code {
            0 => [Key::SHIFT, Key::CTRL, Key::ALT]
                .into_iter()
                .filter(|key| is_pressed(*key))
                .chain(pressed.iter())
                .find_map(virtual_key_of),
            1..=255 => {
                let key = key_of_virtual(code);
                if key.is_none() {
                    output::debug(format_args!("PowerMode2003: Unsupported keycode {code}"));
                }
                key.is_some_and(is_pressed).then_some(code)
            }
            _ => None,
        };
        set(game, KEY, answer.unwrap_or(0));
    }

    /// Numbers with a fraction become two variables, or one a million times as large. Those
    /// that do not fit become the smallest number, as on a PC. An original for ARM takes the
    /// nearest one instead.
    fn handle_float_computation(game: &mut Game) {
        // `Var_t` to `float` and back
        let input = game.variables.get(VALUE_1) as f32;
        let angle = f64::from(input) * PI / 180.0;
        let million = |value: f64| to_int(value * 1_000_000.0);
        // This order is the one of the known versions of the patch and not the one of its
        // documentation.
        match game.variables.get(CODE) {
            1 => {
                set(game, VALUE_2, million(angle.sin()));
                set(game, VALUE_1, million(angle.cos()));
            }
            2 => set(game, VALUE_2, million(angle.tan())),
            code @ (3 | 4) => {
                let result = match code {
                    3 => input.sqrt(),
                    _ => input / game.variables.get(VALUE_2) as f32,
                };
                let whole = result.trunc();
                // `std::modf`
                let fraction = match result.is_infinite() {
                    true => 0.0,
                    false => result - whole,
                };
                set(game, VALUE_1, to_int(whole.into()));
                set(game, VALUE_2, to_int((fraction * 1_000_000.0).into()));
            }
            _ => {}
        }
        game.map.set_need_refresh_for_var_change(VALUE_1);
        game.map.set_need_refresh_for_var_change(VALUE_2);
    }

    /// The first variable with an angle, for [`super::apply_picture_rotation`]
    pub fn first_angle(game: &Game) -> Option<i32> {
        (game.env.config.patch_powermode != 0).then(|| game.variables.get(SPECIAL))
    }
}

/// What `ApplyPictureRotation` has to know: the value of the variable for angles. `None`
/// without the patch PowerMode2003.
pub fn picture_angles(game: &Game) -> Option<i32> {
    power_mode::first_angle(game)
}

/// `ApplyPictureRotation`: turns a picture that rotates. False if it goes on as without the
/// patch. `variable` reads one.
pub fn apply_picture_rotation(
    picture: &mut SavePicture,
    first_angle: i32,
    variable: impl Fn(i32) -> i32,
) -> bool {
    if first_angle <= 10 {
        // The other transparency means the other direction. Sic: only its lowest byte counts
        let is_counter_clockwise = picture.finish_bot_trans as i8 >= 50;
        if is_counter_clockwise {
            picture.current_rotation -= picture.current_effect_power;
        }
        return is_counter_clockwise;
    }
    let is_changed = picture.id <= 50;
    if is_changed {
        let id = first_angle.wrapping_add(picture.id).wrapping_sub(1);
        picture.current_rotation = variable(id).into();
    }
    is_changed
}

/// `VirtualKeys`: the codes that Windows has for keys. Those for the buttons of a mouse only
/// exist where a program has one.
const VIRTUAL_KEYS: [(i32, Key); 89] = {
    use Key::*;
    [
        (0x08, BACKSPACE),
        (0x09, TAB),
        (0x0D, RETURN),
        (0x10, SHIFT),
        (0x11, CTRL),
        (0x12, ALT),
        (0x13, PAUSE),
        (0x14, CAPS_LOCK),
        (0x1B, ESCAPE),
        (0x20, SPACE),
        (0x21, PGUP),
        (0x22, PGDN),
        (0x23, ENDS),
        (0x24, HOME),
        (0x25, LEFT),
        (0x26, UP),
        (0x27, RIGHT),
        (0x28, DOWN),
        (0x2D, INSERT),
        (0x2E, DEL),
        (0x30, N0),
        (0x31, N1),
        (0x32, N2),
        (0x33, N3),
        (0x34, N4),
        (0x35, N5),
        (0x36, N6),
        (0x37, N7),
        (0x38, N8),
        (0x39, N9),
        (0x41, A),
        (0x42, B),
        (0x43, C),
        (0x44, D),
        (0x45, E),
        (0x46, F),
        (0x47, G),
        (0x48, H),
        (0x49, I),
        (0x4A, J),
        (0x4B, K),
        (0x4C, L),
        (0x4D, M),
        (0x4E, N),
        (0x4F, O),
        (0x50, P),
        (0x51, Q),
        (0x52, R),
        (0x53, S),
        (0x54, T),
        (0x55, U),
        (0x56, V),
        (0x57, W),
        (0x58, X),
        (0x59, Y),
        (0x5A, Z),
        (0x60, KP0),
        (0x61, KP1),
        (0x62, KP2),
        (0x63, KP3),
        (0x64, KP4),
        (0x65, KP5),
        (0x66, KP6),
        (0x67, KP7),
        (0x68, KP8),
        (0x69, KP9),
        (0x6A, KP_MULTIPLY),
        (0x6B, KP_ADD),
        (0x6D, KP_SUBTRACT),
        (0x6E, KP_PERIOD),
        (0x6F, KP_DIVIDE),
        (0x70, F1),
        (0x71, F2),
        (0x72, F3),
        (0x73, F4),
        (0x74, F5),
        (0x75, F6),
        (0x76, F7),
        (0x77, F8),
        (0x78, F9),
        (0x79, F10),
        (0x7A, F11),
        (0x7B, F12),
        (0x90, NUM_LOCK),
        (0x91, SCROLL_LOCK),
        (0xA0, LSHIFT),
        (0xA1, RSHIFT),
        (0xA2, LCTRL),
        (0xA3, RCTRL),
    ]
};

/// `VirtualKeyToInputKey`
pub fn key_of_virtual(code: i32) -> Option<Key> {
    let entry = VIRTUAL_KEYS.iter().find(|entry| entry.0 == code);
    entry.map(|entry| entry.1)
}

/// `InputKeyToVirtualKey`
pub fn virtual_key_of(key: Key) -> Option<i32> {
    let entry = VIRTUAL_KEYS.iter().find(|entry| entry.1 == key);
    entry.map(|entry| entry.0)
}

/// What the patch MonSca multiplies the parameters of an enemy with, in thousandths. `None`
/// leaves a value as it is.
///
/// The original asks the variables whenever it wants a parameter. Here [`update_scaling`]
/// does it after everything in a battle that can change them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scaling([Option<i32>; Parameter::ALL.len()]);

impl Scaling {
    /// For the enemy with this ID in its troop
    pub fn new(game: &Game, member_id: i32) -> Self {
        let config = &game.env.config;
        if !scales_parameters(config) {
            return Self::default();
        }
        Self(parameter_variables(config).map(|id| factor(game, id, member_id)))
    }

    /// `ModifyMaxHp` and so on
    pub fn apply(&self, parameter: Parameter, value: i32) -> i32 {
        scale(value, self.0[parameter as usize])
    }
}

/// The settings with a variable for each [`Parameter`]
fn parameter_variables(config: &GameConfig) -> [i32; Parameter::ALL.len()] {
    [
        config.patch_monsca_maxhp,
        config.patch_monsca_maxsp,
        config.patch_monsca_atk,
        config.patch_monsca_def,
        config.patch_monsca_spi,
        config.patch_monsca_agi,
    ]
}

fn scales_parameters(config: &GameConfig) -> bool {
    parameter_variables(config).iter().any(|id| *id > 0)
}

/// Asks the variables, the switch and the levels again.
pub fn update_scaling(game: &mut Game) {
    if !scales_parameters(&game.env.config) {
        return;
    }
    for index in 0..game.battle.enemies.len() {
        let scaling = Scaling::new(game, game.battle.enemies[index].member.id);
        game.battle.enemies[index].scaling = scaling;
    }
}

/// `GetVariableId`
fn variable_of_enemy(game: &Game, id: i32, member_id: i32) -> i32 {
    match game.env.config.patch_monsca_plus > 0 {
        true => id.wrapping_add(member_id),
        false => id,
    }
}

/// The part of `ApplyScaling` that does not depend on the value. `id` is the variable in the
/// settings.
fn factor(game: &Game, id: i32, member_id: i32) -> Option<i32> {
    if id <= 0 {
        return None;
    }
    let factor = game.variables.get(variable_of_enemy(game, id, member_id));
    if factor == 0 {
        return None;
    }
    let switch_id = game.env.config.patch_monsca_levelscaling;
    let is_by_level = switch_id > 0 && game.switches.get(switch_id);
    Some(match is_by_level {
        true => factor.wrapping_mul(battle::average_level(game)),
        false => factor,
    })
}

fn scale(value: i32, factor: Option<i32>) -> i32 {
    factor.map_or(value, |factor| value.wrapping_mul(factor) / 1000)
}

/// `ModifyExpGained`
pub fn exp_gained(game: &Game, enemy: &Enemy, value: i32) -> i32 {
    let id = game.env.config.patch_monsca_exp;
    scale(value, factor(game, id, enemy.member.id))
}

/// `ModifyMoneyGained`
pub fn money_gained(game: &Game, enemy: &Enemy, value: i32) -> i32 {
    let id = game.env.config.patch_monsca_gold;
    scale(value, factor(game, id, enemy.member.id))
}

/// `ModifyItemGained`: another item
pub fn item_gained(game: &Game, enemy: &Enemy, item_id: i32) -> i32 {
    let id = game.env.config.patch_monsca_item;
    if id <= 0 {
        return item_id;
    }
    let id = variable_of_enemy(game, id, enemy.member.id);
    item_id.wrapping_add(game.variables.get(id))
}

/// `ModifyItemDropRate`
pub fn item_drop_rate(game: &Game, enemy: &Enemy, rate: i32) -> i32 {
    let id = game.env.config.patch_monsca_droprate;
    scale(rate, factor(game, id, enemy.member.id))
}

/// `EXPlus::ModifyExpGain`: percents that an actor gets more. `index` is its place in the party.
pub fn exp_gain(game: &Game, index: i32, exp: i32) -> i32 {
    let id = game.env.config.patch_explus_var;
    if id <= 0 {
        return exp;
    }
    let bonus = game.variables.get(id.wrapping_add(index));
    exp.wrapping_mul(bonus.wrapping_add(100)) / 100
}

/// `EXPlus::StoreActorPosition`: from 1, 0 if the actor is not in the party. Sic: nothing hears
/// of the change of the variable.
pub fn store_actor_position(game: &mut Game, actor_id: i32) {
    let id = game.env.config.patch_explusplus_var;
    if id > 0 {
        let index = game.party.actor_ids().position(|id| id == actor_id);
        let position = index.map_or(0, |index| index as i32 + 1);
        game.variables.op(id, Op::Set, position);
    }
}

/// `GuardRevamp::OverrideDamageAdjustment`: what is left of the damage for somebody who
/// defends. `None` for the rule without the patch.
pub fn guarded_damage(env: &Env, damage: i32, has_strong_defense: bool) -> Option<i32> {
    let (normal, strong) = (
        env.config.patch_guardrevamp_normal,
        env.config.patch_guardrevamp_strong,
    );
    // Sic: a negative number works if the other one is positive
    if normal <= 0 && strong <= 0 {
        return None;
    }
    match if has_strong_defense { strong } else { normal } {
        0 => None,
        percent => Some(damage.wrapping_mul(percent) / 100),
    }
}

#[cfg(test)]
mod tests;
