//! Battles of RPG Maker 2003: `src/scene_battle_rpg2k3.cpp`. Here is what happens in each frame:
//! the update, the gauges, who can act, and where everybody stands. `actions` has the choices of
//! the player and what else goes on, `ui` the windows, and `action` the steps of an action that
//! runs.

mod action;
mod actions;
#[cfg(test)]
mod tests;
mod ui;

use super::algorithm::{Algorithm, Target};
use super::async_op::AsyncOp;
use super::battle::{self, BattleResult};
use super::battler::{self, BattlerData, BattlerId, Side, Weapon};
use super::font::system_color;
use super::game::{Game, InterpreterId};
use super::input::Button;
use super::interpreter::battle::{
    RequiredCondition, is_waiting_for_wait_command, schedule_next_page,
};
use super::scene::{self, Continuation, SceneKind, SceneRequest};
use super::scene_battle::{self, Base, BattleArgs, State};
use super::scene_state::Scene;
use super::system;
use super::view::window::Window;
use super::view::window_actorsp::WindowActorSp;
use super::view::{sprite_actor, sprite_enemy, sprite_weapon, spriteset_battle};
use super::{auto_battle, enemy_ai, interpreter, message, party};
use crate::lcf::{self, BattleCommands, SaveActor, SaveSystem, State as BattlerState, System};
use action::{ActionState, Cba};

pub struct SceneBattle2k3 {
    pub base: Base,
    pub sp_window: WindowActorSp,
    /// The party begins. Not the one of `base`, which stays and lets every escape succeed: so
    /// it is in the original.
    first_strike: bool,
    /// Frames that the scene still waits, and how many of them no button shortens
    battle_action_wait: i32,
    battle_action_min_wait: i32,
    scene_action_substate: i32,
    battle_action_state: ActionState,
    battle_end_timer: i32,
    /// The action that runs. It is out of here while a step of it runs.
    pending_battle_action: Option<Algorithm>,
    running_away: bool,
    resume_from_debug_scene: bool,
    auto_battle: bool,
    cba: Cba,
    /// `atb_order`: the actors that can choose, in the order in which their gauges became full
    atb_order: Vec<i32>,
}

/// `SceneActionReturn`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneAction {
    WaitTillNextFrame,
    ContinueThisFrame,
}

/// `EventTriggerType`: which conditions start an event now
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EventTrigger {
    BeforeBattleAction,
    AfterBattleAction,
    All,
}

impl SceneBattle2k3 {
    /// `Start`. `None` if there is no such troop: then the battle is over at once.
    pub fn start(game: &mut Game, args: BattleArgs) -> Option<Self> {
        let algorithms = scene_battle::start(game, &args)?;
        let (base, sp_window) = ui::create(game, &args, algorithms);
        let mut this = Self {
            base,
            sp_window,
            first_strike: args.first_strike,
            battle_action_wait: 0,
            battle_action_min_wait: 0,
            scene_action_substate: 0,
            battle_action_state: ActionState::default(),
            battle_end_timer: 0,
            pending_battle_action: None,
            running_away: false,
            resume_from_debug_scene: false,
            auto_battle: false,
            cba: Cba::default(),
            atb_order: Vec::new(),
        };
        this.reset_windows(true);
        this.set_state(game, State::Start);

        this.init_battle_condition(game);
        for index in 0..game.battle.enemies.len() {
            sprite_enemy::add(game, index);
        }
        for actor_id in party_actors(game) {
            sprite_actor::add(game, actor_id);
            sprite_weapon::add(game, actor_id);
        }

        // `Start2`: images need no time here
        init_enemies(game);
        init_actors(game);
        this.init_atb_gauges(game);
        reset_all_battler_z(game);
        Some(this)
    }

    fn set_state(&mut self, _game: &mut Game, state: State) {
        self.base.previous_state = self.base.state;
        self.base.state = state;
        match state {
            State::SelectActor => self.auto_battle = false,
            State::AutoBattle => self.auto_battle = true,
            _ => {}
        }
        self.scene_action_substate = 0;
    }

    /// `ReturnToMainBattleState`
    fn return_to_main_battle_state(&mut self, game: &mut Game) {
        let state = if self.auto_battle {
            State::AutoBattle
        } else {
            State::SelectActor
        };
        self.set_state(game, state);
    }

    /// `InitBattleCondition`: what the places of the database or a single battler do not allow
    /// becomes something else.
    fn init_battle_condition(&mut self, game: &mut Game) {
        let is_manual = game.env.db.battlecommands.placement == BattleCommands::PLACEMENT_MANUAL;
        let mut condition = game.battle.condition;
        if condition == System::BATTLE_CONDITION_PINCERS
            && (is_manual || battle::visible_enemy_count(game) <= 1)
        {
            condition = System::BATTLE_CONDITION_BACK;
        }
        let actors = party_actors(game).into_iter().map(BattlerId::Actor);
        let visible_actors = actors.filter(|actor| !game.battler(*actor).is_hidden());
        if condition == System::BATTLE_CONDITION_SURROUND
            && (is_manual || visible_actors.count() <= 1)
        {
            condition = System::BATTLE_CONDITION_INITIATIVE;
        }
        game.battle.condition = condition;
        if let System::BATTLE_CONDITION_BACK | System::BATTLE_CONDITION_PINCERS = condition {
            self.first_strike = false;
        }
    }

    /// `InitAtbGauges`
    fn init_atb_gauges(&self, game: &mut Game) {
        const FULL: i32 = battler::MAX_ATB_GAUGE;
        for enemy in battle::battlers(game, Side::Enemies) {
            self.init_atb_gauge(game, enemy, 0, FULL);
        }
        for actor in battle::battlers(game, Side::Allies) {
            self.init_atb_gauge(game, actor, FULL, 0);
        }
    }

    /// `InitAtbGauge`: `preempt` if the party begins, `ambush` if the enemies do.
    fn init_atb_gauge(&self, game: &mut Game, id: BattlerId, preempt: i32, ambush: i32) {
        let battler = game.battler(id);
        if battler.is_hidden() || !battler.can_act_or_recoverable(&game.env) {
            return;
        }
        let gauge = match game.battle.condition {
            System::BATTLE_CONDITION_INITIATIVE | System::BATTLE_CONDITION_SURROUND => preempt,
            System::BATTLE_CONDITION_BACK | System::BATTLE_CONDITION_PINCERS => ambush,
            System::BATTLE_CONDITION_NONE
                if self.first_strike || battler.has_preemptive_attack(&game.env, Weapon::All) =>
            {
                preempt
            }
            System::BATTLE_CONDITION_NONE => battler::MAX_ATB_GAUGE / 2,
            _ => return,
        };
        game.battler_data_mut(id).set_atb_gauge(gauge);
    }

    /// `UpdateReadyActors`
    fn update_ready_actors(&mut self, game: &Game) {
        for actor_id in party_actors(game) {
            let position = self.atb_order.iter().position(|id| *id == actor_id);
            match (is_ready_to_act(game, actor_id), position) {
                (true, None) => self.atb_order.push(actor_id),
                (false, Some(position)) => {
                    self.atb_order.remove(position);
                }
                _ => {}
            }
        }
    }

    /// `GetNextReadyActor`: its place in the party, -1 for nobody and also if it has left
    fn next_ready_actor(&self, game: &Game) -> i32 {
        let actor_id = self.atb_order.first();
        actor_id.map_or(-1, |id| battler::party_index(game, BattlerId::Actor(*id)))
    }

    /// `IsAtbAccumulating`: whether the gauges become fuller
    fn is_atb_accumulating(&self, game: &Game) -> bool {
        if battle::is_battle_animation_waiting(game) {
            return false;
        }
        match self.base.state {
            State::SelectEnemyTarget
            | State::SelectAllyTarget
            | State::SelectItem
            | State::SelectSkill
            | State::SelectCommand => is_atb_active(game),
            State::AutoBattle | State::SelectActor => true,
            _ => false,
        }
    }

    /// `CreateEnemyActions`: enemies whose gauges are full choose what they do.
    fn create_enemy_actions(&mut self, game: &mut Game) {
        for index in 0..game.battle.enemies.len() {
            let id = BattlerId::Enemy(index);
            if !can_choose(game.battler_data(id)) {
                continue;
            }
            if !enemy_ai::set_state_restricted_action(game, index) {
                let number = game.battle.enemies[index].db(&game.env).easyrpg_enemyai;
                let ai = scene_battle::enemy_ai_of(number, self.base.default_enemy_ai);
                enemy_ai::set_enemy_ai_action(game, index, ai);
            }
            self.action_selected(game, id);
        }
    }

    /// `CreateActorAutoActions`: actors for whom the player does not choose
    fn create_actor_auto_actions(&mut self, game: &mut Game) {
        let (State::SelectActor | State::AutoBattle | State::Battle) = self.base.state else {
            return;
        };
        for actor_id in party_actors(game) {
            let id = BattlerId::Actor(actor_id);
            // An actor before this one has changed the state.
            if !is_ready_to_act(game, actor_id)
                || !can_choose(game.battler_data(id))
                || (is_controllable(game, actor_id) && self.base.state != State::AutoBattle)
            {
                continue;
            }

            let side = match game.battler(id).significant_restriction(&game.env) {
                BattlerState::RESTRICTION_ATTACK_ALLY => Some(Side::Allies),
                BattlerState::RESTRICTION_ATTACK_ENEMY => Some(Side::Enemies),
                _ => None,
            };
            let target = side.and_then(|side| battle::random_active_battler(game, side));
            if let Some(target) = target {
                let algorithm = Algorithm::normal(game, id, Target::One(target));
                game.battler_data_mut(id).set_algorithm(algorithm);
            } else {
                let actor = lcf::element(&game.env.db.actors, actor_id);
                let number = actor.map_or(-1, |actor| actor.easyrpg_actorai);
                let ai = scene_battle::auto_battle_of(number, self.base.default_auto_battle);
                auto_battle::set_auto_battle_action(game, actor_id, ai);
            }
            game.battler_data_mut(id).last_battle_action = -1;
            self.action_selected(game, id);
        }
    }

    /// `ActionSelectedCallback`: the battler acts as soon as the others before it have done it.
    fn action_selected(&mut self, game: &mut Game, id: BattlerId) {
        game.battler_data_mut(id).set_atb_gauge(0);
        if self.base.active_actor.map(BattlerId::Actor) == Some(id) {
            self.set_active_actor(game, self.next_ready_actor(game));
        }
        self.base.action_selected(game, id);
        if !id.is_enemy() {
            self.return_to_main_battle_state(game);
        }
    }

    /// `UpdateAtb`
    fn update_atb(&mut self, game: &mut Game) {
        if is_event_running(game) || message::is_message_active(game) {
            return;
        }
        if self.is_atb_accumulating(game) {
            battle::update_atb_gauges(game);
        }
        self.create_enemy_actions(game);
        self.create_actor_auto_actions(game);
    }

    /// Whether the battle is won or lost and only its end goes on
    fn is_ending(&self) -> bool {
        matches!(self.base.state, State::Victory | State::Defeat)
    }

    /// `UpdateBattleState`: false if nothing goes on in this frame.
    fn update_battle_state(&mut self, game: &mut Game) -> bool {
        // The frame in which that scene was called goes on.
        if std::mem::take(&mut self.resume_from_debug_scene) {
            return true;
        }
        scene_battle::update_screen(game);
        scene_battle::update_battlers(game);
        self.base.update_ui(game);
        if self.is_ending() {
            return true;
        }

        if !battle::is_battle_animation_waiting(game) && !self.update_events(game) {
            return false;
        }
        if !self.update_timers(game) {
            return false;
        }
        if game.input.is_triggered(Button::DebugMenu) && scene_battle::call_debug(game) {
            self.resume_from_debug_scene = true;
            return false;
        }
        self.check_battle_end_conditions(game);
        self.update_atb(game);
        true
    }

    /// `UpdateEvents`: false if an event has ended the battle.
    fn update_events(&mut self, game: &mut Game) -> bool {
        interpreter::update(game, InterpreterId::Battle, true);
        self.base.status_window.refresh(game);
        if game.battle.interpreter.force_flee_enabled && self.base.state != State::Escape {
            self.set_state(game, State::Escape);
        }

        let request = game.scenes.take_requested_scene(SceneKind::Battle);
        if let Some(request @ (SceneRequest::Gameover | SceneRequest::Settings)) = request {
            scene::push(game, request);
        }
        match game.battle.interpreter.interpreter.async_op.clone() {
            Some(AsyncOp::TerminateBattle { result }) => {
                let result = match result {
                    0 => BattleResult::Victory,
                    1 => BattleResult::Escape,
                    2 => BattleResult::Defeat,
                    _ => BattleResult::Abort,
                };
                self.base.end_battle(game, result);
                false
            }
            Some(op) => !scene::check_scene_exit(game, &op),
            None => true,
        }
    }

    /// `UpdateTimers`: false if one of them has just come to its end, which ends the battle.
    fn update_timers(&mut self, game: &mut Game) -> bool {
        let before = [0, 1].map(|which| game.party.timer_seconds(which));
        party::update_timers(game);
        let after = [0, 1].map(|which| game.party.timer_seconds(which));
        let has_ended = |which: usize| before[which] > 0 && after[which] == 0;
        if has_ended(0) || has_ended(1) {
            self.base.end_battle(game, BattleResult::Abort);
            return false;
        }
        true
    }

    /// `NextTurn`: each action is a turn.
    fn next_turn(&self, game: &mut Game, id: BattlerId) {
        let turns = &mut game.party.data.turns;
        *turns = turns.wrapping_add(1);
        let data = game.battler_data_mut(id);
        data.battle_turn = data.battle_turn.wrapping_add(1);
        game.battle.interpreter.reset_pages_executed();
    }

    /// `CheckBattleEndConditions`. Takes a random number if there still is an enemy.
    fn check_battle_end_conditions(&mut self, game: &mut Game) -> bool {
        if self.base.state == State::Defeat || battle::check_lose(game) {
            if self.base.state != State::Defeat {
                self.set_state(game, State::Defeat);
            }
            return true;
        }
        if self.base.state == State::Victory || battle::check_win(game) {
            if self.base.state != State::Victory {
                self.set_state(game, State::Victory);
            }
            return true;
        }
        false
    }

    /// `CheckBattleEndAndScheduleEvents`: true if no event runs and the battle goes on. `source`
    /// is the one who acts.
    fn check_battle_end_and_schedule_events(
        &mut self,
        game: &mut Game,
        trigger: EventTrigger,
        source: Option<BattlerId>,
    ) -> bool {
        if is_event_running(game) {
            return false;
        }
        if trigger == EventTrigger::AfterBattleAction
            && (message::is_message_active(game) || is_waiting_for_wait_command(game))
        {
            return true;
        }
        if self.check_battle_end_conditions(game) {
            return false;
        }
        let required: Option<RequiredCondition> = match trigger {
            EventTrigger::BeforeBattleAction => Some(|condition| {
                let flags = &condition.flags;
                flags.turn || flags.turn_actor || flags.turn_enemy || flags.command_actor
            }),
            EventTrigger::AfterBattleAction => Some(|condition| {
                let flags = &condition.flags;
                flags.switch_a
                    || flags.switch_b
                    || flags.variable
                    || flags.fatigue
                    || flags.enemy_hp
                    || flags.actor_hp
            }),
            EventTrigger::All => None,
        };
        schedule_next_page(game, required, source);
        self.refresh_target_window(game);
        !is_event_running(game)
    }

    /// `SetWait`
    fn set_wait(&mut self, min_wait: i32, max_wait: i32) {
        (self.battle_action_min_wait, self.battle_action_wait) =
            (max_wait.wrapping_sub(min_wait), max_wait);
    }

    /// `CheckWait`: true if the scene does not wait any more. The button Cancel stops the time,
    /// others shorten it.
    fn check_wait(&mut self, game: &Game) -> bool {
        if self.battle_action_wait <= 0 {
            return true;
        }
        if game.input.is_pressed(Button::Cancel) {
            return false;
        }
        self.battle_action_wait -= 1;
        if self.battle_action_wait > self.battle_action_min_wait {
            return false;
        }
        let is_shortened =
            game.input.is_pressed(Button::Decision) || game.input.is_pressed(Button::Shift);
        if !is_shortened && self.battle_action_wait > 0 {
            return false;
        }
        self.battle_action_wait = 0;
        true
    }
}

impl Scene for SceneBattle2k3 {
    /// `vUpdate`
    fn update(&mut self, game: &mut Game) {
        let goes_on = self.update_battle_state(game);
        while goes_on
            // Something can have ended the battle or called another scene.
            && game.scenes.current() == SceneKind::Battle
            && !self.base.is_window_moving()
            && !message::is_message_active(game)
            && (self.is_ending() || !is_event_running(game))
            && self.check_wait(game)
            && self.process_scene_action(game) == SceneAction::ContinueThisFrame
        {}
        self.update_animations(game);
        spriteset_battle::update(game);
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let sp_window = || (index == ui::SP_WINDOW).then_some(&self.sp_window.window);
        scene_battle::window(&self.base, index).or_else(sp_window)
    }

    fn continue_(&mut self, game: &mut Game, previous: SceneKind) {
        self.base.continue_(game, previous);
    }

    fn transition_in(&mut self, game: &mut Game, previous: SceneKind) {
        scene_battle::transition_in(game, previous);
    }

    fn transition_out(&mut self, game: &mut Game, next: SceneKind) {
        scene_battle::transition_out(game, next);
    }
}

/// The IDs of the actors in the party
fn party_actors(game: &Game) -> Vec<i32> {
    game.party.actor_ids().collect()
}

/// `Game_Battle::GetInterpreter().IsRunning()`
fn is_event_running(game: &Game) -> bool {
    game.battle.interpreter.interpreter.is_running()
}

/// Whether the gauges also become fuller while the player chooses
fn is_atb_active(game: &Game) -> bool {
    system::atb_mode(game) == SaveSystem::ATB_MODE_ATB_ACTIVE
}

/// `BattlerReadyToAct`
fn is_ready_to_act(game: &Game, actor_id: i32) -> bool {
    let id = BattlerId::Actor(actor_id);
    game.battler_data(id).is_atb_gauge_full()
        && battler::exists(game, id)
        && game.battler(id).can_act(&game.env)
}

/// The gauge is full, and nothing is chosen yet.
fn can_choose(data: &BattlerData) -> bool {
    data.is_atb_gauge_full() && data.algorithm.is_none()
}

/// `IsControllable`: whether the player chooses for the actor
fn is_controllable(game: &Game, actor_id: i32) -> bool {
    let battler = game.battler(BattlerId::Actor(actor_id));
    battler.significant_restriction(&game.env) == BattlerState::RESTRICTION_NORMAL
        && !(game.actors.get(actor_id)).is_some_and(|actor| actor.data.auto_battle)
}

/// `Scene_Battle::IsEscapeAllowed` with `IsEscapeAllowedFromOptionWindow`
fn is_escape_allowed_from_options(game: &Game, first_strike: bool) -> bool {
    let is_surprise = matches!(
        game.battle.condition,
        System::BATTLE_CONDITION_INITIATIVE | System::BATTLE_CONDITION_SURROUND
    );
    game.battle.allow_escape && battle::turn(game) == 0 && (first_strike || is_surprise)
}

/// `Scene_Battle::IsEscapeAllowed` with `IsEscapeAllowedFromActorCommand`
fn is_escape_allowed_from_command(game: &Game) -> bool {
    game.battle.allow_escape && game.battle.condition != System::BATTLE_CONDITION_PINCERS
}

/// The index that decides where an enemy looks in some conditions: visible ones are counted
/// without the hidden ones.
fn looks_to_the_other_side(game: &Game) -> Vec<bool> {
    let mut visible = 0;
    let enemies = game.battle.enemies.iter().enumerate();
    enemies
        .map(|(index, enemy)| {
            let place = if enemy.battle.hidden { index } else { visible };
            visible += usize::from(!enemy.battle.hidden);
            place % 2 == 0
        })
        .collect()
}

/// `InitEnemies`: their places and where they look
fn init_enemies(game: &mut Game) {
    let alternating = looks_to_the_other_side(game);
    for (index, is_other_side) in alternating.into_iter().enumerate() {
        let id = BattlerId::Enemy(index);
        let position = battle::calculate_2k3_battle_position(game, id);
        let condition = game.battle.condition;
        let data = game.battler_data_mut(id);
        data.position = position;
        data.direction_flipped = match condition {
            System::BATTLE_CONDITION_NONE => false,
            System::BATTLE_CONDITION_INITIATIVE
            | System::BATTLE_CONDITION_BACK
            | System::BATTLE_CONDITION_SURROUND => true,
            System::BATTLE_CONDITION_PINCERS => is_other_side,
            _ => continue,
        };
    }
}

/// `InitActors`: their places and where they look
pub fn init_actors(game: &mut Game) {
    // Somebody has to be in front. If nobody there can fight, all are.
    let actors = party_actors(game);
    let is_in_front = |actor_id: &i32| {
        let battler = game.battler(BattlerId::Actor(*actor_id));
        let actor = game.actors.get(*actor_id);
        actor.is_some_and(|actor| actor.data.row == SaveActor::ROW_TYPE_FRONT)
            && !battler.is_hidden()
            && battler.can_act_or_recoverable(&game.env)
    };
    if !actors.iter().any(is_in_front) {
        for actor_id in &actors {
            if let Some(actor) = game.actors.get_mut(*actor_id) {
                actor.data.row = SaveActor::ROW_TYPE_FRONT;
            }
        }
    }

    for (index, actor_id) in actors.into_iter().enumerate() {
        let id = BattlerId::Actor(actor_id);
        let position = battle::calculate_2k3_battle_position(game, id);
        let is_surrounded = game.battle.condition == System::BATTLE_CONDITION_SURROUND;
        let data = game.battler_data_mut(id);
        data.position = position;
        data.direction_flipped = is_surrounded && index % 2 == 1;
    }
}

/// `ResetAllBattlerZ`
fn reset_all_battler_z(game: &mut Game) {
    for enemy in battle::battlers(game, Side::Enemies) {
        spriteset_battle::reset_z(game, enemy);
    }
    for actor_id in party_actors(game) {
        spriteset_battle::reset_z(game, BattlerId::Actor(actor_id));
        sprite_actor::update_position(game, actor_id);
        sprite_actor::detect_state_change(game, actor_id);
    }
}

/// `CheckFlip`: whether somebody who is visible has such an x
fn is_any_at(game: &Game, others: &[BattlerId], is_such: impl Fn(i32) -> bool) -> bool {
    let others = others.iter().map(|other| game.battler_data(*other));
    others
        .filter(|other| !other.hidden)
        .any(|other| is_such(other.position.0))
}

/// `UpdateEnemiesDirection`
fn update_enemies_direction(game: &mut Game) {
    let actors = battle::battlers(game, Side::Allies);
    let alternating = looks_to_the_other_side(game);
    for (index, is_other_side) in alternating.into_iter().enumerate() {
        let id = BattlerId::Enemy(index);
        let x = game.battler_data(id).position.0;
        let is_flipped = match game.battle.condition {
            System::BATTLE_CONDITION_NONE | System::BATTLE_CONDITION_INITIATIVE => {
                !is_any_at(game, &actors, |other| other >= x)
            }
            System::BATTLE_CONDITION_BACK => is_any_at(game, &actors, |other| other <= x),
            System::BATTLE_CONDITION_SURROUND | System::BATTLE_CONDITION_PINCERS => is_other_side,
            _ => continue,
        };
        game.battler_data_mut(id).direction_flipped = is_flipped;
    }
}

/// `UpdateActorsDirection`
fn update_actors_direction(game: &mut Game) {
    let enemies = battle::battlers(game, Side::Enemies);
    for (index, id) in battle::battlers(game, Side::Allies).into_iter().enumerate() {
        let x = game.battler_data(id).position.0;
        let is_flipped = match game.battle.condition {
            System::BATTLE_CONDITION_NONE | System::BATTLE_CONDITION_INITIATIVE => {
                !is_any_at(game, &enemies, |other| other <= x)
            }
            System::BATTLE_CONDITION_BACK => is_any_at(game, &enemies, |other| other >= x),
            System::BATTLE_CONDITION_SURROUND | System::BATTLE_CONDITION_PINCERS => index % 2 == 1,
            _ => continue,
        };
        game.battler_data_mut(id).direction_flipped = is_flipped;
    }
}

/// `FaceTarget`: the actor turns around if the target is behind it.
fn face_target(game: &mut Game, actor_id: i32, target: BattlerId) {
    let (target_x, _) = game.battler_data(target).position;
    let data = game.battler_data_mut(BattlerId::Actor(actor_id));
    let (x, _) = data.position;
    let is_behind = if data.direction_flipped {
        target_x < x
    } else {
        target_x > x
    };
    data.direction_flipped ^= is_behind;
}

/// `OnPartyChanged`: an event has added or removed an actor.
pub fn on_party_changed(game: &mut Game, actor_id: i32, added: bool) {
    if !added {
        // The weapon stays.
        if let Some(view) = &mut game.view.battle {
            view.actors.remove(&actor_id);
        }
        return;
    }
    sprite_actor::add(game, actor_id);
    scene::async_next(game, SceneKind::Battle, Continuation::BattlePartyChanged);
}

/// The part of `OnPartyChanged` for which the original waits until the image is there
pub fn place_actors(game: &mut Game) {
    init_actors(game);
    reset_all_battler_z(game);
}

/// `OnEventHpChanged`: an event has hurt or healed somebody, which a number shows.
pub fn on_event_hp_changed(game: &mut Game, battler: BattlerId, change: i32) {
    let color = if change < 0 {
        system_color::DEFAULT
    } else {
        system_color::HEAL
    };
    let place = game.battler_data(battler).position;
    spriteset_battle::add_float_text(game, place, color, &change.unsigned_abs().to_string());
}
