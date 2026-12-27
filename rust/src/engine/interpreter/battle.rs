//! The events of battles: `src/game_interpreter_battle.cpp`. The commands are in
//! `commands_battle`. The other functions of the interpreter work with
//! [`InterpreterId::Battle`](crate::engine::game::InterpreterId).

use super::{EventType, ExecutionType, Interpreter};
use crate::engine::battle;
use crate::engine::battler::BattlerId;
use crate::engine::command_list::CommandList;
use crate::engine::game::{Game, InterpreterId};
use crate::engine::{output, party};
use crate::lcf::{self, TroopPageCondition, TroopPageConditionFlags};

/// `Game_Interpreter_Battle`. The pages are those of `battle.troop_id`.
pub struct BattleInterpreter {
    pub interpreter: Interpreter,
    /// For each page whether it ran in this turn
    pub executed: Vec<bool>,
    /// What conditions of commands ask about the action that runs: index of the enemy or -1
    pub target_enemy_index: i32,
    pub targets_single_enemy: bool,
    pub current_actor_id: i32,
    /// `Force flee` for the party: every escape succeeds.
    pub force_flee_enabled: bool,
}

impl Default for BattleInterpreter {
    fn default() -> Self {
        Self::new(0)
    }
}

impl BattleInterpreter {
    pub fn new(page_count: usize) -> Self {
        Self {
            interpreter: Interpreter::new(true),
            executed: vec![false; page_count],
            target_enemy_index: -1,
            targets_single_enemy: false,
            current_actor_id: 0,
            force_flee_enabled: false,
        }
    }

    /// `ResetPagesExecuted`
    pub fn reset_pages_executed(&mut self) {
        self.executed.fill(false);
    }
}

/// `AreConditionsMet`: `source` has acted, `None` before and after a turn of all.
pub fn are_conditions_met(
    game: &Game,
    condition: &TroopPageCondition,
    source: Option<BattlerId>,
) -> bool {
    let flags = &condition.flags;
    // Pages without trigger are never run
    if !has_any_flag(flags) {
        return false;
    }
    if flags.switch_a && !game.switches.get(condition.switch_a_id) {
        return false;
    }
    if flags.switch_b && !game.switches.get(condition.switch_b_id) {
        return false;
    }
    if flags.variable && game.variables.get(condition.variable_id) < condition.variable_value {
        return false;
    }
    if flags.turn && !battle::check_turns(battle::turn(game), condition.turn_b, condition.turn_a) {
        return false;
    }
    let is_2k3 = game.env.is_rpg2k3_commands();

    if is_2k3 && flags.turn_enemy {
        let Some(enemy) = enemy_of_condition(game, condition.turn_enemy_id) else {
            return false;
        };
        if source.is_some_and(|source| source != enemy) {
            return false;
        }
        let turn = game.battler_data(enemy).battle_turn;
        if !battle::check_turns(turn, condition.turn_enemy_b, condition.turn_enemy_a) {
            return false;
        }
    }
    if is_2k3 && flags.turn_actor {
        let Some(actor) = actor_of_condition(game, condition.turn_actor_id) else {
            return false;
        };
        if source.is_some_and(|source| source != actor) {
            return false;
        }
        let turn = game.battler_data(actor).battle_turn;
        if !battle::check_turns(turn, condition.turn_actor_b, condition.turn_actor_a) {
            return false;
        }
    }
    if is_2k3 && flags.fatigue {
        let fatigue = party::fatigue(game);
        if fatigue < condition.fatigue_min || fatigue > condition.fatigue_max {
            return false;
        }
    }
    if flags.enemy_hp {
        let Some(enemy) = enemy_of_condition(game, condition.enemy_id) else {
            return false;
        };
        let range = condition.enemy_hp_min..=condition.enemy_hp_max;
        if !range.contains(&hp_percent(game, enemy)) {
            return false;
        }
    }
    if flags.actor_hp {
        let Some(actor) = actor_of_condition(game, condition.actor_id) else {
            return false;
        };
        let range = condition.actor_hp_min..=condition.actor_hp_max;
        if !range.contains(&hp_percent(game, actor)) {
            return false;
        }
    }
    if is_2k3 && flags.command_actor {
        if source.is_none() {
            return false;
        }
        let Some(actor) = actor_of_condition(game, condition.command_actor_id) else {
            return false;
        };
        if source != Some(actor) {
            return false;
        }
        if condition.command_id != game.battler_data(actor).last_battle_action {
            return false;
        }
    }
    true
}

/// `GetEnemy(idx)` of the party of the enemies, with the warning of a page condition
fn enemy_of_condition(game: &Game, index: i32) -> Option<BattlerId> {
    let found = usize::try_from(index)
        .ok()
        .filter(|index| *index < game.battle.enemies.len());
    if found.is_none() {
        output::warning(format_args!("AreConditionsMet: Invalid enemy ID {index}"));
    }
    found.map(BattlerId::Enemy)
}

fn actor_of_condition(game: &Game, actor_id: i32) -> Option<BattlerId> {
    if game.actors.get(actor_id).is_none() {
        output::warning(format_args!(
            "AreConditionsMet: Invalid actor ID {actor_id}"
        ));
        return None;
    }
    Some(BattlerId::Actor(actor_id))
}

fn hp_percent(game: &Game, id: BattlerId) -> i32 {
    let (hp, max_hp) = match id {
        BattlerId::Actor(id) => match game.actors.get(id) {
            Some(actor) => (actor.hp(), actor.max_hp(&game.env)),
            None => return 0,
        },
        BattlerId::Enemy(_) => {
            let enemy = game.battler(id);
            (enemy.hp(), enemy.max_hp(&game.env))
        }
    };
    // Only damaged data has a maximum of 0, where the original ends
    hp.wrapping_mul(100).checked_div(max_hp).unwrap_or(0)
}

/// Whether a page has any trigger
fn has_any_flag(flags: &TroopPageConditionFlags) -> bool {
    [
        flags.switch_a,
        flags.switch_b,
        flags.variable,
        flags.turn,
        flags.fatigue,
        flags.enemy_hp,
        flags.actor_hp,
        flags.turn_enemy,
        flags.turn_actor,
        flags.command_actor,
    ]
    .contains(&true)
}

/// Whether a condition has one of the flags that a page must have for [`schedule_next_page`]
pub type RequiredCondition = fn(&TroopPageCondition) -> bool;

/// `ScheduleNextPage`: starts the next page whose conditions are met. Returns its ID, 0 if there
/// is none. Without `required` any trigger is enough.
pub fn schedule_next_page(
    game: &mut Game,
    required: Option<RequiredCondition>,
    source: Option<BattlerId>,
) -> i32 {
    if game.battle.interpreter.interpreter.is_running() {
        return 0;
    }
    let db = game.env.db.clone();
    let Some(troop) = lcf::element(&db.troops, game.battle.troop_id) else {
        return 0;
    };
    for (index, page) in troop.pages.iter().enumerate() {
        if game.battle.interpreter.executed.get(index) == Some(&true)
            || required.is_some_and(|required| !required(&page.condition))
            || !are_conditions_met(game, &page.condition, source)
        {
            continue;
        }
        game.battle.interpreter.interpreter.clear();
        super::push(
            game,
            InterpreterId::Battle,
            (ExecutionType::Action, EventType::BattleEvent),
            CommandList::new(page.event_commands.clone()),
            0,
            0,
        );
        let executed = &mut game.battle.interpreter.executed;
        if executed.len() <= index {
            executed.resize(index + 1, false);
        }
        executed[index] = true;
        return index as i32 + 1;
    }
    0
}

/// `IsWaitingForWaitCommand` of the interpreter
pub fn is_waiting_for_wait_command(game: &Game) -> bool {
    let state = &game.battle.interpreter.interpreter.state;
    state.wait_time > 0 || state.wait_key_enter
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::enemy::Enemy;
    use crate::engine::testing;
    use crate::lcf::{Actor, EventCommand, Troop, TroopPage};

    /// A battle of RPG Maker 2000 against the troop with these pages. There the loop of the
    /// interpreter does not ask whether the battle is won.
    fn battle_with(ldb_id: i32, pages: Vec<TroopPage>) -> Game {
        let mut database = testing::database_of(ldb_id);
        database.actors = vec![Actor {
            id: 1,
            ..Default::default()
        }];
        database.troops = vec![Troop {
            id: 1,
            pages,
            ..Default::default()
        }];
        let mut game = testing::game_with(database, testing::map_with(Vec::new()));
        game.env.is_battle_running = true;
        game.battle.troop_id = 1;
        game.battle.interpreter = BattleInterpreter::new(3);
        game
    }

    fn page(condition: TroopPageCondition, commands: Vec<EventCommand>) -> TroopPage {
        TroopPage {
            id: 1,
            condition,
            event_commands: commands,
        }
    }

    fn switch_page(switch_id: i32, commands: Vec<EventCommand>) -> TroopPage {
        let mut condition = TroopPageCondition {
            switch_a_id: switch_id,
            ..Default::default()
        };
        condition.flags.switch_a = true;
        page(condition, commands)
    }

    fn enemy(hp: i32) -> Enemy {
        Enemy {
            battle: Default::default(),
            enemy_id: 1,
            member: Default::default(),
            scaling: Default::default(),
            states: Vec::new(),
            hp,
            sp: 0,
            blink_timer: 0,
            death_timer: 0,
            explode_timer: 0,
            is_dummy: false,
        }
    }

    #[test]
    fn pages_without_a_trigger_never_run() {
        let game = battle_with(2003, Vec::new());
        assert!(!are_conditions_met(&game, &Default::default(), None));
    }

    #[test]
    fn switches_variables_and_the_command_of_an_actor() {
        let mut game = battle_with(2003, Vec::new());
        let mut condition = TroopPageCondition {
            switch_a_id: 2,
            variable_id: 3,
            variable_value: 5,
            ..Default::default()
        };
        condition.flags.switch_a = true;
        condition.flags.variable = true;
        assert!(!are_conditions_met(&game, &condition, None));
        game.switches.set(2, true);
        game.variables.op(3, crate::engine::variables::Op::Set, 5);
        assert!(are_conditions_met(&game, &condition, None));

        condition.flags.command_actor = true;
        condition.command_actor_id = 1;
        condition.command_id = 4;
        let actor = BattlerId::Actor(1);
        game.battler_data_mut(actor).last_battle_action = 4;
        assert!(!are_conditions_met(&game, &condition, None));
        assert!(are_conditions_met(&game, &condition, Some(actor)));
        let other = Some(BattlerId::Enemy(0));
        assert!(!are_conditions_met(&game, &condition, other));
        condition.command_actor_id = 7;
        assert!(!are_conditions_met(&game, &condition, Some(actor)));
    }

    #[test]
    fn conditions_of_2003_are_ignored_by_2000() {
        let game = battle_with(2000, Vec::new());
        let mut condition = TroopPageCondition::default();
        condition.flags.command_actor = true;
        assert!(are_conditions_met(&game, &condition, None));
    }

    #[test]
    fn a_page_runs_once_and_only_when_nothing_runs() {
        let pages = vec![
            switch_page(1, vec![testing::count(1)]),
            switch_page(2, vec![testing::count(2)]),
        ];
        let mut game = battle_with(2000, pages);
        assert_eq!(schedule_next_page(&mut game, None, None), 0);
        game.switches.set(1, true);
        game.switches.set(2, true);
        assert_eq!(schedule_next_page(&mut game, None, None), 1);
        assert_eq!(schedule_next_page(&mut game, None, None), 0);
        super::super::update(&mut game, InterpreterId::Battle, true);
        assert_eq!(game.variables.get(1), 1);
        let turn: RequiredCondition = |condition| condition.flags.turn;
        assert_eq!(schedule_next_page(&mut game, Some(turn), None), 0);
        assert_eq!(schedule_next_page(&mut game, None, None), 2);
        super::super::update(&mut game, InterpreterId::Battle, true);
        assert_eq!(game.variables.get(2), 1);
        assert_eq!(schedule_next_page(&mut game, None, None), 0);
    }

    #[test]
    fn turns_and_hit_points() {
        let mut game = battle_with(2003, Vec::new());
        // The database has no enemies, one that is not there has 10 HP
        game.battle.enemies = vec![enemy(4)];
        let mut condition = TroopPageCondition {
            turn_a: 2,
            turn_b: 1,
            enemy_hp_max: 40,
            ..Default::default()
        };
        condition.flags.turn = true;
        condition.flags.enemy_hp = true;
        game.party.data.turns = 3;
        assert!(are_conditions_met(&game, &condition, None));
        game.party.data.turns = 2;
        assert!(!are_conditions_met(&game, &condition, None));
    }

    #[test]
    fn a_won_battle_of_2003_ends_the_event_behind_a_command() {
        // The troop has no enemies, so the battle is won
        let commands = vec![testing::count(1), testing::count(1)];
        let mut game = battle_with(2003, vec![switch_page(1, commands)]);
        game.switches.set(1, true);
        assert_eq!(schedule_next_page(&mut game, None, None), 1);
        super::super::update(&mut game, InterpreterId::Battle, true);
        assert_eq!(game.variables.get(1), 1);
        assert_eq!(game.battle.interpreter.interpreter.index(), 0);
    }
}
