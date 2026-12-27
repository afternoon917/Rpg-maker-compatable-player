//! The commands that only events of battles have: `src/game_interpreter_battle.cpp`.

use super::command::Command;
use super::shared::check_operator;
use super::{
    ExecutionType, SUBCOMMAND_SENTINEL, command_option_generic, on_event_hp_changed,
    push_common_event, skip_to_next_conditional,
};
use crate::engine::async_op::AsyncOp;
use crate::engine::battle::{self, BattleResult};
use crate::engine::battler::{BattlerId, Side};
use crate::engine::enemy::DEATH_FRAMES;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::output;
use crate::engine::scene::SceneKind;
use crate::engine::system::{self, Sfx};
use crate::lcf::{EventCommand, System};

/// `eOptionBranchBattleElse`
const OPTION_BRANCH_BATTLE_ELSE: u8 = 1;

/// `GetEnemy(idx)`: the index of an enemy of this battle, with the warning of a command
fn enemy_index(game: &Game, command: &str, index: i32) -> Option<usize> {
    let found = usize::try_from(index)
        .ok()
        .filter(|index| *index < game.battle.enemies.len());
    if found.is_none() {
        output::warning(format_args!("{command}: Invalid enemy ID {index}"));
    }
    found
}

/// An enemy that flees: it blinks away.
fn flee(game: &mut Game, index: usize) {
    if let Some(enemy) = game.battle.enemies.get_mut(index) {
        enemy.battle.hidden = true;
        enemy.death_timer = DEATH_FRAMES;
    }
}

fn exists(game: &Game, index: usize) -> bool {
    game.battler(BattlerId::Enemy(index)).exists(true)
}

/// `CommandCallCommonEvent`
pub fn command_call_common_event(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_rpg2k3_commands() {
        return true;
    }
    let event_id = com.param(0);
    match usize::try_from(event_id.wrapping_sub(1)) {
        Ok(index) if index < game.map.common_events.len() => {
            push_common_event(game, id, index, ExecutionType::Call);
        }
        _ => output::warning(format_args!(
            "CallCommonEvent: Can't call invalid common event {event_id}"
        )),
    }
    true
}

/// `CommandForceFlee`
pub fn command_force_flee(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_rpg2k3_commands() {
        return true;
    }
    // Does nothing when the battle does not allow escape
    if game.scenes.contains(SceneKind::Battle) && !game.battle.allow_escape {
        return true;
    }
    // "Ignore if the target is surrounded": the party does not flee in a pincer attack and the
    // enemies do not flee in a surround attack
    let ignore_surrounded = com.param(2) != 0;
    let condition = game.battle.condition;
    match com.param(0) {
        0 => {
            if !ignore_surrounded || condition != System::BATTLE_CONDITION_PINCERS {
                game.battle.interpreter_mut(id).force_flee_enabled = true;
            }
        }
        1 => {
            if !ignore_surrounded || condition != System::BATTLE_CONDITION_SURROUND {
                let mut has_escaped = false;
                for index in 0..game.battle.enemies.len() {
                    if exists(game, index) {
                        flee(game, index);
                        has_escaped = true;
                    }
                }
                if has_escaped {
                    system::se_play_system(game, Sfx::Escape);
                }
            }
        }
        // A single enemy never flees in a surround attack, the box is not read
        2 if condition != System::BATTLE_CONDITION_SURROUND => {
            if let Some(index) = enemy_index(game, "ForceFlee", com.param(1))
                && exists(game, index)
            {
                flee(game, index);
                system::se_play_system(game, Sfx::Escape);
            }
        }
        _ => {}
    }
    true
}

/// `CommandEnableCombo`
pub fn command_enable_combo(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if !game.env.is_rpg2k3_commands() {
        return true;
    }
    let actor_id = com.param(0);
    if !game.party.is_actor_in_party(actor_id) {
        return true;
    }
    let Some(actor) = game.actors.get_mut(actor_id) else {
        output::warning(format_args!("EnableCombo: Invalid actor ID {actor_id}"));
        return true;
    };
    actor.battle.combo_command_id = com.param(1);
    actor.battle.combo_times = com.param(2);
    true
}

/// `CommandChangeMonsterHP`
pub fn command_change_monster_hp(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let Some(index) = enemy_index(game, "ChangeMonsterHP", com.param(0)) else {
        return true;
    };
    let id = BattlerId::Enemy(index);
    let lose = com.param(1) > 0;
    let lethal = com.param(4) > 0;
    let hp = game.battler(id).hp();
    if game.battler(id).is_dead() {
        return true;
    }
    let mut change = match com.param(2) {
        0 => com.param(3),
        1 => game.variables.get(com.param(3)),
        2 => com.param(3).wrapping_mul(hp) / 100,
        _ => 0,
    };
    if lose {
        change = change.wrapping_neg();
    }
    let (mut enemy, env) = game.battler_mut(id);
    enemy.change_hp(env, change, lethal);
    battle::run_state_hooks(game, id);
    // The number that is shown is the one of the command, not what was possible
    on_event_hp_changed(game, id, change);

    if game.battler(id).is_dead() {
        system::se_play_system(game, Sfx::EnemyKill);
        if let Some(enemy) = game.battle.enemies.get_mut(index) {
            enemy.death_timer = DEATH_FRAMES;
        }
    }
    true
}

/// `CommandChangeMonsterMP`
pub fn command_change_monster_mp(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    let Some(index) = enemy_index(game, "ChangeMonsterMP", com.param(0)) else {
        return true;
    };
    let id = BattlerId::Enemy(index);
    let sp = game.battler(id).sp();
    let mut change = match com.param(2) {
        0 => com.param(3),
        1 => game.variables.get(com.param(3)),
        _ => 0,
    };
    if com.param(1) > 0 {
        change = change.wrapping_neg();
    }
    let (mut enemy, env) = game.battler_mut(id);
    enemy.set_sp(env, sp.wrapping_add(change));
    true
}

/// `CommandChangeMonsterCondition`
pub fn command_change_monster_condition(
    game: &mut Game,
    _id: InterpreterId,
    com: &Command,
) -> bool {
    let Some(index) = enemy_index(game, "ChangeMonsterCondition", com.param(0)) else {
        return true;
    };
    let state_id = com.param(2);
    let id = BattlerId::Enemy(index);
    let (mut enemy, env) = game.battler_mut(id);
    if com.param(1) > 0 {
        // As in RPG_RT, a monster that was dead disappears at once without its animation
        enemy.remove_state(env, state_id, false);
    } else {
        enemy.add_state(env, state_id, true);
        battle::run_state_hooks(game, id);
    }
    true
}

/// `CommandShowHiddenMonster`
pub fn command_show_hidden_monster(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    if let Some(index) = enemy_index(game, "ShowHiddenMonster", com.param(0))
        && let Some(enemy) = game.battle.enemies.get_mut(index)
    {
        enemy.battle.hidden = false;
    }
    true
}

/// `CommandChangeBattleBG`
pub fn command_change_battle_bg(game: &mut Game, _id: InterpreterId, com: &Command) -> bool {
    com.string.clone_into(&mut game.battle.background_name);
    true
}

/// `CommandShowBattleAnimation`
pub fn command_show_battle_animation(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    let animation_id = com.param(0);
    let target = com.param(1);
    let waits = com.param(2) != 0;
    let allies = game.env.is_rpg2k3() && com.param_count() > 3 && com.param(3) != 0;

    let targets = if target < 0 {
        let side = if allies { Side::Allies } else { Side::Enemies };
        let mut targets = battle::battlers(game, side);
        // All that exist, and the heroes that are dead
        targets.retain(|&id| {
            let battler = game.battler(id);
            battler.exists(true) || (side == Side::Allies && battler.is_dead())
        });
        Some(targets)
    } else if allies {
        // The target is the ID of a hero (RPG Maker 2003 lists the heroes of the database),
        // the animation is only shown when the hero is in the party
        (game.party.is_actor_in_party(target)).then(|| vec![BattlerId::Actor(target)])
    } else {
        usize::try_from(target)
            .ok()
            .filter(|index| *index < game.battle.enemies.len())
            .map(|index| vec![BattlerId::Enemy(index)])
    };
    let frames = targets.map_or(0, |targets| {
        battle::show_battle_animation(game, animation_id, targets, false, -1, false)
    });
    if waits {
        game.interpreter_mut(id).state.wait_time = frames;
    }
    true
}

/// `CommandTerminateBattle`
pub fn command_terminate_battle(game: &mut Game, id: InterpreterId, _com: &Command) -> bool {
    game.interpreter_mut(id).async_op = Some(AsyncOp::TerminateBattle {
        result: BattleResult::Abort as i32,
    });
    false
}

/// `CommandConditionalBranchBattle`
pub fn command_conditional_branch_battle(
    game: &mut Game,
    id: InterpreterId,
    com: &Command,
) -> bool {
    let result = match com.param(0) {
        // Switch
        0 => game.switches.get(com.param(1)) == (com.param(2) == 0),
        // Variable
        1 => {
            let value = game.variables.get(com.param(1));
            let other = match com.param(2) {
                0 => com.param(3),
                _ => game.variables.get(com.param(3)),
            };
            check_operator(value, other, com.param(4))
        }
        // Hero can act
        2 => match game.actors.get(com.param(1)) {
            Some(actor) => actor.can_act(&game.env),
            None => {
                output::warning(format_args!(
                    "ConditionalBranchBattle: Invalid actor ID {}",
                    com.param(1)
                ));
                false
            }
        },
        // Monster can act
        3 => enemy_index(game, "ConditionalBranchBattle", com.param(1))
            .is_some_and(|index| game.battler(BattlerId::Enemy(index)).can_act(&game.env)),
        // Monster is the current target
        4 => {
            let interpreter = game.battle.interpreter(id);
            game.env.is_rpg2k3_commands()
                && interpreter.targets_single_enemy
                && interpreter.target_enemy_index == com.param(1)
        }
        // Hero uses the ... command
        5 => {
            let actor_id = game.battle.interpreter(id).current_actor_id;
            game.env.is_rpg2k3_commands()
                && actor_id == com.param(1)
                && (game.actors.get(actor_id))
                    .is_some_and(|actor| actor.battle.last_battle_action == com.param(2))
        }
        _ => false,
    };

    let mut option = SUBCOMMAND_SENTINEL;
    if !result {
        option = OPTION_BRANCH_BATTLE_ELSE;
        let next = [EventCommand::ELSE_BRANCH_B, EventCommand::END_BRANCH_B];
        skip_to_next_conditional(game, id, &next, com.indent);
    }
    let indent = com.reread(game, id).indent;
    let interpreter = game.interpreter_mut(id);
    interpreter.set_subcommand_index(indent, option);
    true
}

/// `CommandElseBranchBattle`
pub fn command_else_branch_battle(game: &mut Game, id: InterpreterId, com: &Command) -> bool {
    command_option_generic(
        game,
        id,
        com.indent,
        OPTION_BRANCH_BATTLE_ELSE.into(),
        &[EventCommand::END_BRANCH_B],
    )
}

/// `CommandEndBranchBattle`
pub fn command_end_branch_battle(_game: &mut Game, _id: InterpreterId, _com: &Command) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::command_list::CommandList;
    use crate::engine::enemy::Enemy;
    use crate::engine::interpreter::{EventType, push};
    use crate::engine::testing;
    use crate::lcf::Actor;

    const ID: InterpreterId = InterpreterId::Battle;

    fn battle() -> Game {
        let mut database = testing::database_of(2003);
        database.actors = vec![Actor {
            id: 1,
            ..Default::default()
        }];
        database.commonevents = vec![testing::common_event(1, 0, 0, vec![testing::count(1)])];
        let mut game = testing::game_with(database, testing::map_with(Vec::new()));
        game.env.is_battle_running = true;
        game.party.data.party = vec![1];
        game
    }

    fn start(game: &mut Game, commands: Vec<EventCommand>) {
        let source = (ExecutionType::Action, EventType::BattleEvent);
        push(game, ID, source, CommandList::new(commands), 0, 0);
    }

    fn run(game: &mut Game, function: super::super::dispatch::Handler, p: &[i32]) {
        let command = testing::command(0, p);
        function(game, ID, &Command::new(&command, p.len()));
    }

    fn enemy() -> Enemy {
        Enemy {
            battle: Default::default(),
            enemy_id: 1,
            member: Default::default(),
            scaling: Default::default(),
            states: Vec::new(),
            hp: 10,
            sp: 0,
            blink_timer: 0,
            death_timer: 0,
            explode_timer: 0,
            is_dummy: false,
        }
    }

    #[test]
    fn values_of_the_battle_are_changed() {
        let mut game = battle();
        game.battle.enemies = vec![enemy()];
        game.battle.enemies[0].battle.hidden = true;
        run(&mut game, command_show_hidden_monster, &[0]);
        assert!(!game.battle.enemies[0].battle.hidden);
        // Unknown enemies only warn
        run(&mut game, command_show_hidden_monster, &[1]);
        run(&mut game, command_change_monster_hp, &[-1, 0, 0, 5, 0]);

        run(&mut game, command_enable_combo, &[1, 3, 4]);
        let actor = game.actors.get(1).unwrap();
        assert_eq!(actor.battle.combo_command_id, 3);
        assert_eq!(actor.battle.combo_times, 4);

        let name = testing::text_command(0, 0, "Cave", &[]);
        command_change_battle_bg(&mut game, ID, &Command::new(&name, 0));
        assert_eq!(game.battle.background_name, "Cave");
    }

    #[test]
    fn the_party_does_not_flee_when_it_is_surrounded_and_that_counts() {
        let mut game = battle();
        game.battle.condition = System::BATTLE_CONDITION_PINCERS;
        run(&mut game, command_force_flee, &[0, 0, 1]);
        assert!(!game.battle.interpreter.force_flee_enabled);
        run(&mut game, command_force_flee, &[0, 0, 0]);
        assert!(game.battle.interpreter.force_flee_enabled);
    }

    #[test]
    fn a_branch_of_a_battle_runs_one_of_its_two_parts() {
        for (target, expected) in [(2, (1, 0)), (3, (0, 1))] {
            let mut game = battle();
            game.battle.interpreter.targets_single_enemy = true;
            game.battle.interpreter.target_enemy_index = target;
            let branch = |code, parameters: &[i32]| testing::command(code, parameters);
            start(
                &mut game,
                vec![
                    branch(EventCommand::CONDITIONAL_BRANCH_B, &[4, 2, 0, 0, 0]),
                    testing::count_in(1, 1),
                    branch(EventCommand::ELSE_BRANCH_B, &[]),
                    testing::count_in(1, 2),
                    branch(EventCommand::END_BRANCH_B, &[]),
                ],
            );
            // Without the loop of the interpreter, which asks whether the battle is won
            while game.battle.interpreter.interpreter.index() < 5 {
                let interpreter = &game.battle.interpreter.interpreter;
                let index = interpreter.index();
                let commands = interpreter.frame().unwrap().commands.clone();
                let command = &commands[index as usize];
                let handler = super::super::dispatch::handler(command.code, ID, false);
                let (handler, count) = handler.unwrap();
                assert!(handler(&mut game, ID, &Command::new(command, count)));
                let interpreter = &mut game.battle.interpreter.interpreter;
                if interpreter.index() == index {
                    interpreter.go_behind_command();
                }
            }
            assert_eq!((game.variables.get(1), game.variables.get(2)), expected);
        }
    }

    #[test]
    fn a_common_event_is_called() {
        let mut game = battle();
        start(&mut game, vec![testing::wait(0)]);
        run(&mut game, command_call_common_event, &[2]);
        assert_eq!(game.battle.interpreter.interpreter.stack.len(), 1);
        run(&mut game, command_call_common_event, &[1]);
        assert_eq!(game.battle.interpreter.interpreter.stack.len(), 2);
    }

    #[test]
    fn terminating_stops_and_asks_the_scene() {
        let mut game = battle();
        let command = testing::command(EventCommand::TERMINATE_BATTLE, &[]);
        assert!(!command_terminate_battle(
            &mut game,
            ID,
            &Command::new(&command, 0)
        ));
        let op = game.battle.interpreter.interpreter.async_op.clone();
        assert_eq!(op, Some(AsyncOp::TerminateBattle { result: 3 }));
    }

    #[test]
    fn monsters_are_hurt_and_flee() {
        let mut game = battle();
        game.battle.enemies = vec![enemy(), enemy()];
        run(&mut game, command_change_monster_hp, &[0, 1, 2, 50, 0]);
        assert_eq!(game.battle.enemies[0].hp, 5);
        run(&mut game, command_change_monster_hp, &[0, 1, 0, 50, 1]);
        assert_eq!(game.battle.enemies[0].death_timer, DEATH_FRAMES);
        run(&mut game, command_force_flee, &[1, 0, 0]);
        assert!(game.battle.enemies[1].battle.hidden);
        assert!(!game.battle.enemies[0].battle.hidden);
    }
}
