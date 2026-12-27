//! Values that `Control variables` can read: `src/game_interpreter_control_variables.cpp`.

use std::f64::consts::PI;

use chrono::{DateTime, Datelike, Local, Timelike, Utc};

use super::get_character;
use crate::engine::battler::{BattlerId, Weapon};
use crate::engine::game::{CharId, Game, InterpreterId};
use crate::engine::variables::Variables;
use crate::engine::{character, ineluki, output, party, system};

/// Between two numbers in any order.
pub fn random(game: &mut Game, first: i32, second: i32) -> i32 {
    game.rand.number(first.min(second), first.max(second))
}

pub fn item(game: &Game, op: i32, item_id: i32) -> i32 {
    match op {
        0 => game.party.item_count(item_id),
        1 => party::equipped_item_count(game, item_id),
        _ => {
            output::warning(format_args!("ControlVariables::Item: Unknown op {op}"));
            0
        }
    }
}

pub fn actor(game: &Game, op: i32, actor_id: i32) -> i32 {
    let env = &game.env;
    let maniac = env.is_patch_maniac();
    let Some(actor) = game.actors.get(actor_id) else {
        output::warning(format_args!(
            "ControlVariables::Actor: Bad actor_id {actor_id}"
        ));
        return 0;
    };
    match op {
        0 => actor.data.level,
        1 => actor.data.exp,
        2 => actor.data.current_hp,
        3 => actor.data.current_sp,
        4 => actor.max_hp(env),
        5 => actor.max_sp(env),
        6 => actor.atk(env),
        7 => actor.def(env),
        8 => actor.spi(env),
        9 => actor.agi(env),
        10..=14 => actor.equipment_id(env, op - 9),
        15 if maniac => actor.data.id,
        16 if maniac => actor.battle.atb_gauge(),
        17 if maniac => actor.next_exp(env, actor.level()),
        _ => {
            output::warning(format_args!("ControlVariables::Actor: Unknown op {op}"));
            0
        }
    }
}

/// `ControlVariables::Party`: of the actor at this place in the party, from 0
pub fn party(game: &Game, op: i32, party_index: i32) -> i32 {
    let actor_id = usize::try_from(party_index)
        .ok()
        .and_then(|index| game.party.actor_id(index))
        .filter(|id| game.actors.get(*id).is_some());
    let Some(actor_id) = actor_id else {
        output::warning(format_args!(
            "ControlVariables::Party: Bad party_idx {party_index}"
        ));
        return 0;
    };
    actor(game, op, actor_id)
}

pub fn event(game: &Game, id: InterpreterId, op: i32, event_id: i32) -> i32 {
    let Some(id) = get_character(game, id, event_id, "ControlVariables::Event") else {
        return 0;
    };
    let character = game.character(id);
    let of_party = character::CHAR_PLAYER..=character::CHAR_AIRSHIP;
    match (op, id) {
        // As in RPG Maker 2000. It goes by the number in the command.
        (0, _) if game.env.is_rpg2k() && !of_party.contains(&event_id) => 0,
        (0, _) => character.map_id,
        (1, _) => character.position_x,
        (2, _) => character.position_y,
        // As on the number block
        (3, _) => match character.facing {
            character::UP => 8,
            character::RIGHT => 6,
            character::DOWN => 2,
            _ => 4,
        },
        (4, _) => character::screen_x(game, id),
        (5, _) => character::screen_y(game, id, true),
        (6, _) if !game.env.is_patch_maniac() => 0,
        (6, CharId::Event(index)) => game.event(index).data.id,
        (6, _) => event_id,
        _ => {
            output::warning(format_args!("ControlVariables::Event: Unknown op {op}"));
            0
        }
    }
}

pub fn other(game: &mut Game, op: i32) -> i32 {
    let party = &game.party;
    let maniac = game.env.is_patch_maniac();
    match op {
        0 => party.data.gold,
        1 => party.timer_seconds(0),
        2 => party.data.party.len() as i32,
        3 => game.system.data.save_count,
        4 => party.data.battles,
        5 => party.data.victories,
        6 => party.data.defeats,
        7 => party.data.escapes,
        8 if game.env.is_patch_key_patch() => ineluki::midi_ticks(game),
        8 => system::bgm_ticks(game),
        9 => party.timer_seconds(1),
        10 if maniac => date_and_time(game).0,
        11 if maniac => date_and_time(game).1,
        12 if maniac => game.system.data.frame_count,
        // The last version before the patch was written anew
        13 if maniac => match game.env.config.patch_maniac {
            ..10 => 200_128,
            version => version,
        },
        _ => {
            output::warning(format_args!("ControlVariables::Other: Unknown op {op}"));
            0
        }
    }
}

/// `ControlVariables::Enemy`: of the enemy with this index in the troop
pub fn enemy(game: &Game, op: i32, enemy_index: i32) -> i32 {
    let found = usize::try_from(enemy_index)
        .ok()
        .filter(|index| *index < game.battle.enemies.len());
    let Some(index) = found else {
        output::warning(format_args!(
            "ControlVariables::Enemy: Bad enemy_idx {enemy_index}"
        ));
        return 0;
    };
    let env = &game.env;
    let maniac = env.is_patch_maniac();
    let enemy = game.battler(BattlerId::Enemy(index));
    match op {
        0 => enemy.hp(),
        1 => enemy.sp(),
        2 => enemy.max_hp(env),
        3 => enemy.max_sp(env),
        4 => enemy.atk(env, Weapon::All),
        5 => enemy.def(env, Weapon::All),
        6 => enemy.spi(env, Weapon::All),
        7 => enemy.agi(env, Weapon::All),
        8 if maniac => enemy.id(),
        9 if maniac => enemy.data().atb_gauge(),
        _ => {
            output::warning(format_args!("ControlVariables::Enemy: Unknown op {op}"));
            0
        }
    }
}

/// The date as YYMMDD and the time as HHMMSS, where the player is
fn date_and_time(game: &Game) -> (i32, i32) {
    fn numbers(now: impl Datelike + Timelike) -> (i32, i32) {
        let date = now.year() % 100 * 10_000 + (now.month() * 100 + now.day()) as i32;
        let time = now.hour() * 10_000 + now.minute() * 100 + now.second();
        (date, time as i32)
    }
    match game.start.fixed_time {
        Some(time) => DateTime::<Utc>::from_timestamp(time, 0).map_or((0, 0), numbers),
        None => numbers(Local::now()),
    }
}

/// A number of the C++ type `double` as an `int`. Without the fraction, and as on x86, where all
/// that is too large and no number is the smallest `int`; the game was made on such a computer.
pub fn to_int(value: f64) -> i32 {
    if value > -2_147_483_649.0 && value < 2_147_483_648.0 {
        value as i32
    } else {
        i32::MIN
    }
}

pub fn pow(base: i32, exponent: i32) -> i32 {
    to_int(f64::from(base).powf(f64::from(exponent)))
}

/// `value` can be negative, then the result is it too.
pub fn sqrt(value: i32, factor: i32) -> i32 {
    let result = to_int(f64::from(value.wrapping_abs()).sqrt() * f64::from(factor));
    if value < 0 {
        result.wrapping_neg()
    } else {
        result
    }
}

/// `value / divisor` in degrees, as radians. It loses digits in a `float` on the way.
fn angle(value: i32, divisor: i32) -> f64 {
    let mut degrees = value as f32;
    if divisor != 0 {
        degrees /= divisor as f32;
    }
    f64::from(degrees) * PI / 180.0
}

pub fn sin(value: i32, divisor: i32, factor: i32) -> i32 {
    to_int(angle(value, divisor).sin() * f64::from(factor))
}

pub fn cos(value: i32, divisor: i32, factor: i32) -> i32 {
    to_int(angle(value, divisor).cos() * f64::from(factor))
}

pub fn atan2(y: i32, x: i32, factor: i32) -> i32 {
    to_int(f64::from(y).atan2(f64::from(x)) * 180.0 / PI * f64::from(factor))
}

/// `ControlVariables::Binary`: the operations of the command, as they are for variables, but
/// what is shifted to the left does not become negative.
pub fn binary(op: i32, a: i32, b: i32) -> i32 {
    match op {
        1 => a.saturating_add(b),
        2 => a.saturating_sub(b),
        3 => a.saturating_mul(b),
        4 if b == 0 => a,
        4 => a.saturating_div(b),
        5 if b == 0 => 0,
        5 => a.wrapping_rem(b),
        6 => a | b,
        7 => a & b,
        8 => a ^ b,
        // Only the lowest five bits of the second number count, as the processors do it
        9 => (a as u32).wrapping_shl(b as u32).min(i32::MAX as u32) as i32,
        10 => (a as u32).wrapping_shr(b as u32).min(i32::MAX as u32) as i32,
        _ => {
            output::warning(format_args!("ControlVariables::Binary: Unknown op {op}"));
            0
        }
    }
}

/// `max` can be below `min`.
pub fn clamp(value: i32, min: i32, max: i32) -> i32 {
    if value < min { min } else { value.min(max) }
}

pub fn muldiv(a: i32, b: i32, divisor: i32) -> i32 {
    let divisor = if divisor == 0 { 1 } else { divisor };
    (i64::from(a) * i64::from(b) / i64::from(divisor)) as i32
}

pub fn divmul(a: i32, divisor: i32, factor: i32) -> i32 {
    let divisor = if divisor == 0 { 1 } else { divisor };
    to_int(f64::from(a) / f64::from(divisor) * f64::from(factor))
}

/// 1 or 0
pub fn between(value: i32, one: i32, other: i32) -> i32 {
    (one.min(other)..=one.max(other)).contains(&value).into()
}

pub fn lerp(from: i32, to: i32, part: i32, whole: i32) -> i32 {
    if whole == 0 {
        return from;
    }
    let difference = i64::from(to) - i64::from(from);
    let change = difference * i64::from(part) / i64::from(whole);
    from.wrapping_add(change as i32)
}

/// `length` variables from `first` on. Those behind the last variable are 0; the original reads
/// all of them, here it is enough for its messages about them.
fn array(variables: &Variables, first: i32, length: i32) -> impl Iterator<Item = i32> {
    const MORE: i64 = Variables::MAX_WARNINGS as i64 + 1;
    let known = variables.size_with_limit() as i64 - i64::from(first) + 1;
    let length = i64::from(length).min(known.clamp(0, Variables::MAX_ID.into()) + MORE);
    (0..length as i32).map(move |index| variables.get(first.wrapping_add(index)))
}

pub fn array_sum(game: &Game, first: i32, length: i32) -> i32 {
    let sum: i64 = array(&game.variables, first, length).map(i64::from).sum();
    sum.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

pub fn array_min(game: &Game, first: i32, length: i32) -> i32 {
    array(&game.variables, first, length).min().unwrap_or(0)
}

pub fn array_max(game: &Game, first: i32, length: i32) -> i32 {
    array(&game.variables, first, length).max().unwrap_or(0)
}
