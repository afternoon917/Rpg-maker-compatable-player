//! Commands of the Maniac patch for battles, and the common events that it calls for things that
//! happen in a battle: `src/game_interpreter_battle.cpp`.

use std::rc::Rc;

use super::command::Command;
use super::shared::value_or_variable;
use super::{EventType, ExecutionType, push, push_common_event, update};
use crate::engine::battle;
use crate::engine::battler::{self, BattlerId, MAX_ATB_GAUGE, Side};
use crate::engine::command_list::CommandList;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::output;
use crate::engine::variables::Op;
use crate::lcf::EventCommand;

/// `ManiacBattleHookType`: what an event wants to know. The number is the index in
/// [`Battle::maniac_hooks`](crate::engine::battle::Battle::maniac_hooks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    /// The gauge before and by how much it grows
    AtbIncrement = 0,
    /// Place, kind and value of a number that is shown. The event shows it instead.
    DamagePop = 1,
    /// Kind of the action, its ID, the kind of the target and its index
    Targetting = 2,
    /// The new state
    SetState = 3,
    /// Place, kind and change of a value
    StatChange = 4,
}

/// An event of a hook can cause the same hook again. Each one that has not ended needs a place on the
/// stack of the program, which is full at some time in the original. Here it is up to 10 KB, and a
/// thread of Android has 1 MB.
const MAX_DEPTH: u32 = 64;

/// `InitBattle`: battles of 2003 begin without hooks. In 2000 those of the last battle stay.
pub fn reset_hooks(game: &mut Game) {
    if game.env.is_patch_maniac() {
        game.battle.maniac_hooks = Default::default();
    }
}

/// `Game_Battle::ManiacBattleHook`: runs the common event for `hook` until it has to wait. True
/// if there is one. `battler` and `values` are in the variables from the one of the hook on,
/// 0 stands for those that are missing.
pub fn run_hook(game: &mut Game, hook: Hook, battler: BattlerId, values: &[i32]) -> bool {
    if !game.env.is_patch_maniac() || !game.is_battle_running() {
        return false;
    }
    let (common_event_id, first_variable) = game.battle.maniac_hooks[hook as usize];
    if common_event_id <= 0 {
        return false;
    }
    let index = common_event_id as usize - 1;
    if index >= game.map.common_events.len() {
        output::warning(format_args!(
            "CommandManiacControlBattle: Can't call invalid common event {common_event_id}"
        ));
        return false;
    }
    if game.battle.hook_depth >= MAX_DEPTH {
        game.error(format_args!(
            "CommandManiacControlBattle: too many hooks inside of each other (common event {common_event_id})."
        ));
        return false;
    }
    const ID: InterpreterId = InterpreterId::BattleHook;
    push_common_event(game, ID, index, ExecutionType::ManiacHook);

    // Commands above the event set the variables: another hook can come before they are read
    let place = [
        i32::from(battler.is_enemy()),
        battler::party_index(game, battler),
    ];
    let values = place.iter().chain(values).chain(&[0; 4]).take(6);
    let commands = (0..).zip(values).map(|(index, value)| EventCommand {
        code: EventCommand::CONTROL_VARS,
        parameters: vec![0, first_variable.wrapping_add(index), 0, 0, 0, *value, 0],
        ..Default::default()
    });
    let commands = CommandList::new(commands.collect());
    let source = (ExecutionType::ManiacHook, EventType::None);
    push(game, ID, source, commands, 0, 0);
    game.battle.hook_depth += 1;
    update(game, ID, true);
    game.battle.hook_depth -= 1;
    true
}

/// `ProcessManiacSubEvents`: goes on with the event of a hook. While there is one the battle
/// stands still.
pub fn process_sub_events(game: &mut Game) -> bool {
    if !game.env.is_patch_maniac() || !game.battle.hook_interpreter.interpreter.is_running() {
        return false;
    }
    update(game, InterpreterId::BattleHook, true);
    true
}

/// `MissingTargetWarning`
fn missing_target(command: &str, kind: &str, id: i32) {
    output::warning(format_args!("{command}: Invalid {kind} ID: {id}"));
}

/// Whom the last two commands are for
enum Target {
    /// `None` after a warning, or for an actor with an ID below 1
    One(Option<BattlerId>),
    All(Vec<BattlerId>),
}

fn target(game: &Game, command: &str, kind: i32, id: i32) -> Target {
    let index = usize::try_from(id).ok();
    let (name, found) = match kind {
        0 if id <= 0 => return Target::One(None),
        0 => ("actor", game.actors.get(id).map(|_| id)),
        1 => {
            let actor_id = index.and_then(|index| game.party.actor_id(index));
            let exists = |id: &i32| game.actors.get(*id).is_some();
            ("party member", actor_id.filter(exists))
        }
        3 => {
            let index = index.filter(|index| *index < game.battle.enemies.len());
            if index.is_none() {
                missing_target(command, "enemy", id);
            }
            return Target::One(index.map(BattlerId::Enemy));
        }
        2 => return Target::All(battle::battlers(game, Side::Allies)),
        4 => return Target::All(battle::battlers(game, Side::Enemies)),
        _ => return Target::One(None),
    };
    if found.is_none() {
        missing_target(command, name, id);
    }
    Target::One(found.map(BattlerId::Actor))
}

/// `CommandManiacControlBattle`: the common event for a [`Hook`], 0 for none
pub fn command_maniac_control_battle(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let common_event_id = value_or_variable(game, com.param(1), com.param(2));
    let hook = usize::try_from(com.param(0)).ok();
    if let Some(hook) = hook.and_then(|hook| game.battle.maniac_hooks.get_mut(hook)) {
        *hook = (common_event_id, com.param(3));
    }
    true
}

/// `CommandManiacControlAtbGauge`
pub fn command_maniac_control_atb_gauge(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let target_id = value_or_variable(game, com.param(1), com.param(2));
    // 0 is no enemy here, the first one cannot be meant.
    if com.param(0) == 3 && target_id <= 0 {
        return true;
    }
    let name = "CommandManiacControlAtbGauge";
    let targets = match target(game, name, com.param(0), target_id) {
        Target::One(one) => one.into_iter().collect(),
        Target::All(all) => all,
    };
    let value = value_or_variable(game, com.param(5), com.param(6));
    let value = match com.param(4) {
        0 => value,
        // Percent
        1 => (f64::from(value) / 100.0 * f64::from(MAX_ATB_GAUGE)) as i32,
        _ => 0,
    };
    for id in targets {
        let battler = game.battler_data_mut(id);
        match com.param(3) {
            0 => battler.set_atb_gauge(value),
            1 => battler.increment_atb_gauge(value),
            2 => battler.increment_atb_gauge(value.wrapping_neg()),
            _ => {}
        }
    }
    true
}

/// `CommandManiacChangeBattleCommandEx`: whether the actors have the command `Row`, and what the
/// party can choose at the start of a turn
pub fn command_maniac_change_battle_command_ex(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let flags = com.param(1);
    // Fight, Auto and Escape are there if their bit is not set, Win and Lose if it is.
    let options = (0..5).filter(|option| (flags & (1 << option) != 0) == (*option > 2));

    let db = Rc::make_mut(&mut game.env.db);
    db.battlecommands.easyrpg_disable_row_feature = com.param(0) != 0;
    db.system.easyrpg_battle_options = options.collect();
    game.battle.options_changed = true;
    true
}

/// `CommandManiacGetBattleInfo`
pub fn command_maniac_get_battle_info(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_patch_maniac() {
        return true;
    }
    let target_id = value_or_variable(game, com.param(2), com.param(3));
    let name = "CommandManiacGetBattleInfo";
    let values = match target(game, name, com.param(0), target_id) {
        Target::One(None) => return true,
        Target::One(Some(id)) => info(game, id, com.param(1)),
        Target::All(battlers) => {
            let counts = |id: &BattlerId| {
                let battler = game.battler(*id);
                match com.param(1) {
                    0 => true,
                    1 => !battler.is_dead(),
                    2 => battler.can_act(&game.env),
                    _ => false,
                }
            };
            vec![battlers.iter().filter(|id| counts(id)).count() as i32]
        }
    };
    for (index, value) in (0..).zip(values) {
        let variable = com.param(4).wrapping_add(index);
        game.variables.op(variable, Op::Set, value);
    }
    true
}

/// `executeOperationSingle`: the values of one battler
fn info(game: &Game, id: BattlerId, kind: i32) -> Vec<i32> {
    let env = &game.env;
    let (battler, data) = (game.battler(id), game.battler_data(id));
    match kind {
        0 => vec![
            data.atk_modifier,
            data.def_modifier,
            data.spi_modifier,
            data.agi_modifier,
        ],
        // Their number, and since how many turns each is there
        1 => {
            let count = env.db.states.len();
            let states = battler.states().iter().map(|turns| i32::from(*turns));
            let states = states.chain(std::iter::repeat(0)).take(count);
            [count as i32].into_iter().chain(states).collect()
        }
        2 => {
            let attributes = &env.db.attributes;
            let shifts = (attributes.iter())
                .map(|attribute| battler.attribute_rate_shift(attribute.id).wrapping_add(1));
            ([attributes.len() as i32].into_iter().chain(shifts)).collect()
        }
        3 => vec![
            data.position.0,
            data.position.1,
            battler.can_act(env).into(),
            data.defending.into(),
            data.charged.into(),
            (!battler.is_hidden()).into(),
        ],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::commands_party::command_change_condition;
    use super::*;
    use crate::engine::scene_battle::testing::battle_database;
    use crate::engine::testing::{self, command, common_event, count, map_with};
    use crate::lcf::CommonEvent;

    /// The stack of the original gets full.
    #[test]
    fn hooks_without_end() {
        let state = |remove| command(EventCommand::CHANGE_CONDITION, &[1, 1, remove, 3]);
        let mut database = battle_database(0);
        let commands = vec![state(1), count(50), state(0), count(51)];
        let trigger = CommonEvent::TRIGGER_CALL;
        database.commonevents = vec![common_event(1, trigger, 0, commands)];
        let mut game = testing::game_with(database, map_with(vec![]));
        game.env.config.patch_maniac = 1;
        battle::init(&mut game, 1);
        game.battle.maniac_hooks[Hook::SetState as usize] = (1, 100);
        let add = state(0);
        command_change_condition(&mut game, InterpreterId::Battle, &Command::new(&add, 0));
        assert_eq!(game.variables.get(50), MAX_DEPTH as i32);
        assert!(game.report.error.is_some());
        assert_eq!(game.battle.hook_depth, 0);
    }
}
