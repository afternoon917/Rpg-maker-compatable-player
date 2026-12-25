//! Values that `Control variables` can read: `src/game_interpreter_control_variables.cpp`.

use super::get_character;
use crate::engine::battler::{BattlerId, Weapon};
use crate::engine::game::{CharId, Game, InterpreterId};
use crate::engine::{character, output, party, system};
use crate::lcf::EventCommand;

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

pub fn actor(game: &mut Game, op: i32, actor_id: i32) -> i32 {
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
        // Time gauge and experience for the next level: M6
        16 | 17 if maniac => {
            game.command_missing(EventCommand::CONTROL_VARS);
            0
        }
        _ => {
            output::warning(format_args!("ControlVariables::Actor: Unknown op {op}"));
            0
        }
    }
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
        // M6: the KeyPatch has its own
        8 => system::bgm_ticks(game),
        9 => party.timer_seconds(1),
        // Date and time: M6
        10 | 11 if maniac => {
            game.command_missing(EventCommand::CONTROL_VARS);
            0
        }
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
