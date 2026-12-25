//! The steps of an action in battles of 2000: `ProcessBattleAction...` of
//! `src/scene_battle_rpg2k.cpp`

use std::mem;

use super::SceneBattle2k;
use crate::engine::algorithm::{Algorithm, Change, Kind, StateChange};
use crate::engine::battler::{self, BattlerId, Side};
use crate::engine::enemy::{BLINK_FRAMES, DEATH_FRAMES};
use crate::engine::game::Game;
use crate::engine::system::{self, Sfx};
use crate::engine::terms;
use crate::lcf;

/// `BattleActionState`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ActionState {
    #[default]
    Begin,
    Usage,
    Animation,
    AnimationReflect,
    Execute,
    Critical,
    Apply,
    Failure,
    Damage,
    Params,
    States,
    Attributes,
    Finished,
}

/// `BattleActionReturn`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionReturn {
    Continue,
    Finished,
}

/// Where the action is that runs. All of it begins anew with each action.
#[derive(Debug, Default)]
pub(super) struct Steps {
    /// `battle_action_state`
    state: ActionState,
    /// `battle_action_substate`: a [`substate`], or for `Params` twice the number of the value,
    /// and one more while its message is shown
    substate: usize,
    /// `battle_action_substate_index`: which message, animation, state or attribute is next
    index: usize,
    /// Numbers of lines in the window: after the start of the action, before its results and
    /// after the damage
    start_line: usize,
    results_line: usize,
    damage_line: usize,
    /// Comes into the window after a short wait
    pending_message: String,
}

/// Parts of the steps that wait in between. Each step has only some of them.
mod substate {
    pub const BEGIN: usize = 0;
    pub const MESSAGE: usize = 1;
    pub const APPLY: usize = 2;
    pub const STATES: usize = 3;
    pub const STATE_MESSAGE: usize = 4;
    pub const END: usize = 5;
}

/// The values of `Params`, in this order: HP, SP, attack, defense, spirit and agility
const NUM_PARAMS: usize = 6;

/// How many frames of an animation are played, only its sounds, when it is at an actor
const ACTOR_ANIMATION_CUTOFF: i32 = 40;

impl SceneBattle2k {
    /// `ProcessBattleAction`: the next step of the action. The scene calls it with `Steps`
    /// from the default until it is finished; `set_wait` says when the next step comes.
    pub(super) fn process_battle_action(
        &mut self,
        game: &mut Game,
        action: &mut Algorithm,
    ) -> ActionReturn {
        use ActionState::{
            Animation, AnimationReflect, Apply, Attributes, Begin, Critical, Damage, Execute,
            Failure, Finished, Params, States, Usage,
        };
        match (self.steps.state, action.target()) {
            (Begin, _) => self.begin(game, action),
            (Usage, _) => self.usage(game, action),
            (Animation, _) => self.animation(game, action),
            (AnimationReflect, _) => self.animation_reflect(game, action),
            (Execute, _) => self.execute(game, action),
            (Critical, Some(target)) => self.critical(game, action, target),
            (Apply, _) => self.apply(game, action),
            (Failure, _) => self.failure(game, action),
            (Damage, Some(target)) => self.damage(game, action, target),
            (Params, Some(target)) => self.params(game, action, target),
            (States, Some(target)) => self.states(game, action, target),
            (Attributes, Some(target)) => self.attributes(game, action, target),
            // `execute` and `apply` go to these only with a target.
            (Critical | Damage | Params | States | Attributes, None) => self.go_on(Finished),
            (Finished, _) => return self.finished(game, action),
        }
        ActionReturn::Continue
    }

    /// `SetBattleActionState`
    fn go_on(&mut self, next: ActionState) {
        self.steps.state = next;
        self.steps.substate = substate::BEGIN;
        self.steps.index = 0;
    }

    /// `SetWaitForUsage`: how long the text about the action is there, at least as long as its
    /// animation
    fn set_wait_for_usage(&mut self, kind: &Kind, animation_frames: i32) {
        let (min_wait, max_wait) = match kind {
            Kind::Normal(_) => (20, 40),
            Kind::Escape => (36, 60),
            Kind::None | Kind::DoNothing => (0, 0),
            _ => (20, 60),
        };
        self.set_wait(
            min_wait.max(animation_frames),
            max_wait.max(animation_frames),
        );
    }

    /// `Push` and `ScrollToEnd`
    fn show(&mut self, game: &Game, message: &str) {
        self.message_window.push(game, message);
        self.message_window.scroll_to_end();
    }

    fn show_pending_message(&mut self, game: &Game) {
        let message = mem::take(&mut self.steps.pending_message);
        self.show(game, &message);
    }

    /// `PopUntil` and `ScrollToEnd`
    fn take_back(&mut self, line: usize) {
        self.message_window.pop_until(line);
        self.message_window.scroll_to_end();
    }

    /// `ProcessBattleActionBegin`: a turn of the source begins. Its states hurt, heal and end,
    /// and a message tells about the most important one.
    fn begin(&mut self, game: &mut Game, action: &Algorithm) {
        let source = action.source;
        if self.steps.substate == substate::BEGIN {
            self.message_window.clear();
            let message = process_states(game, source);
            if action.kind != Kind::None || message.is_some() {
                game.battler_data_mut(source).flash([31; 3], 10, 10);
            }
            if let Some(message) = message {
                self.steps.pending_message = message;
                self.set_wait(4, 4);
                self.steps.substate = substate::MESSAGE;
                return;
            }
        }

        if self.steps.substate == substate::MESSAGE {
            let message = mem::take(&mut self.steps.pending_message);
            let name = game.battler(source).name(&game.env);
            self.message_window.push_with_subject(game, &message, name);
            self.set_wait(20, 60);
            self.steps.substate = substate::END;
            return;
        }

        self.message_window.clear();
        if action.kind == Kind::None {
            self.go_on(ActionState::Finished);
        } else {
            self.set_wait(4, 4);
            self.go_on(ActionState::Usage);
        }
    }

    /// `ProcessBattleActionUsage`: the action starts, and up to two messages tell what it is.
    fn usage(&mut self, game: &mut Game, action: &mut Algorithm) {
        if self.steps.substate == substate::BEGIN {
            action.start(game);
            self.message_window.clear();
            self.steps.pending_message = action.start_message(game, 0);
            self.steps.substate = substate::MESSAGE;
        }
        if !self.steps.pending_message.is_empty() {
            self.show_pending_message(game);
            self.steps.index += 1;
            self.steps.pending_message = action.start_message(game, self.steps.index as i32);
            if !self.steps.pending_message.is_empty() {
                self.set_wait_for_usage(&action.kind, 0);
                return;
            }
        }
        self.steps.start_line = self.message_window.lines.len();
        if let Some(sound) = action.start_se(game) {
            system::se_play(game, &sound, false);
        }
        self.go_on(ActionState::Animation);
    }

    /// `ProcessBattleActionAnimation`
    fn animation(&mut self, game: &mut Game, action: &mut Algorithm) {
        let Some(frames) = self.play_animations(game, action) else {
            return;
        };
        // For the last message and the last animation
        self.set_wait_for_usage(&action.kind, frames);
        self.go_on(if action.reflect_targets(game) {
            ActionState::AnimationReflect
        } else {
            ActionState::Execute
        });
    }

    /// `ProcessBattleActionAnimationReflect`: once more, at the new targets
    fn animation_reflect(&mut self, game: &mut Game, action: &Algorithm) {
        if let Some(frames) = self.play_animations(game, action) {
            self.set_wait(frames, frames);
            self.go_on(ActionState::Execute);
        }
    }

    /// `ProcessBattleActionAnimationImpl`: one animation after the other. Returns the frames of
    /// the last one when that has begun.
    fn play_animations(&mut self, game: &mut Game, action: &Algorithm) -> Option<i32> {
        let mut frames = 0;
        loop {
            let animation_id = action.animation_id(game, self.steps.index as i32);
            self.steps.index += 1;
            // The original crashes without a target.
            let Some(target) = action.target().filter(|_| animation_id != 0) else {
                return Some(frames);
            };
            let (only_sound, cutoff) = match target.side() {
                Side::Enemies => (false, -1),
                Side::Allies => (true, ACTOR_ANIMATION_CUTOFF),
            };
            frames = action.play_animation(game, animation_id, only_sound, cutoff, false);
            if action.animation_id(game, self.steps.index as i32) == 0 {
                return Some(frames);
            }
            if frames != 0 {
                self.set_wait(frames, frames);
                return None;
            }
        }
    }

    /// `ProcessBattleActionExecute`: calculates what happens to one target.
    fn execute(&mut self, game: &mut Game, action: &mut Algorithm) {
        if !action.is_current_target_valid(game) {
            return self.go_on(ActionState::Finished);
        }
        action.execute(game);
        if let Kind::Normal(_) | Kind::SelfDestruct = action.kind {
            self.set_wait(4, 4);
        }
        self.go_on(if action.effect.success && action.effect.critical_hit {
            ActionState::Critical
        } else {
            ActionState::Apply
        });
    }

    /// `ProcessBattleActionCritical`
    fn critical(&mut self, game: &Game, action: &Algorithm, target: BattlerId) {
        let (source, target) = (game.battler(action.source), game.battler(target));
        let message = terms::critical_hit_message(&game.env, source, target);
        self.show(game, &message);
        self.set_wait(10, 30);
        self.go_on(ActionState::Apply);
    }

    /// `ProcessBattleActionApply`
    fn apply(&mut self, game: &mut Game, action: &mut Algorithm) {
        action.apply_custom_effect(game);
        action.apply_switch_effect(game);
        self.steps.results_line = self.message_window.lines.len();
        self.go_on(if !action.effect.success {
            ActionState::Failure
        } else if action.target().is_none() {
            ActionState::Finished
        } else {
            ActionState::Damage
        });
    }

    /// `ProcessBattleActionFailure`
    fn failure(&mut self, game: &mut Game, action: &Algorithm) {
        if self.steps.substate == substate::BEGIN {
            self.set_wait(4, 4);
            self.steps.substate = substate::MESSAGE;
            return;
        }
        if let Some(sound) = action.failure_se(game) {
            system::se_play(game, &sound, false);
        }
        let message = action.failure_message(game);
        self.show(game, &message);
        self.set_wait(20, 60);
        self.go_on(ActionState::Finished);
    }

    /// `ProcessBattleActionDamage`: HP that the target loses, and the states that end by it
    fn damage(&mut self, game: &mut Game, action: &mut Algorithm, target: BattlerId) {
        let hp = action.effect.hp;
        match self.steps.substate {
            substate::BEGIN => {
                let can_be_nothing = action.effect.positive || hp.is_absorbed;
                if !hp.is_set || hp.value > 0 || (can_be_nothing && hp.value == 0) {
                    self.go_on(ActionState::Params);
                } else {
                    self.set_wait(4, 4);
                    self.steps.substate = substate::MESSAGE;
                }
            }
            substate::MESSAGE => {
                if !hp.is_absorbed {
                    show_hit(game, target, hp.value);
                }
                let message = damage_message(game, target, hp);
                self.show(game, &message);
                self.set_wait(20, if hp.is_absorbed { 60 } else { 40 });
                self.steps.substate = substate::APPLY;
            }
            // Only after the message, so that an enemy vanishes at the right time
            substate::APPLY => {
                action.apply_hp_effect(game);
                if game.battler(target).is_dead() {
                    self.show_death(game, target);
                }
                self.steps.damage_line = self.message_window.lines.len();
                self.steps.substate = substate::STATES;
            }
            substate::STATES => {
                self.steps.substate = match heal_by_attack(game, action, &mut self.steps.index) {
                    Some(message) => {
                        self.steps.pending_message = message;
                        self.take_back(self.steps.damage_line);
                        self.set_wait(4, 4);
                        substate::STATE_MESSAGE
                    }
                    None => substate::END,
                };
            }
            substate::STATE_MESSAGE => {
                self.show_pending_message(game);
                self.set_wait(20, 40);
                self.steps.substate = substate::STATES;
            }
            _ => {
                self.set_wait(0, 10);
                self.go_on(ActionState::Params);
            }
        }
    }

    /// `ProcessBattleActionParamEffects`: HP that the target gets, and its other values one
    /// after the other. Each message takes the place of the one before.
    fn params(&mut self, game: &mut Game, action: &mut Algorithm, target: BattlerId) {
        if self.steps.substate % 2 == 1 {
            self.show_pending_message(game);
            self.set_wait(20, 60);
            self.steps.substate += 1;
            return;
        }
        while self.steps.substate < 2 * NUM_PARAMS {
            let message = apply_param(game, action, target, self.steps.substate / 2);
            if !message.is_empty() {
                self.steps.pending_message = message;
                self.take_back(self.steps.results_line);
                self.set_wait(4, 4);
                self.steps.substate += 1;
                return;
            }
            self.steps.substate += 2;
        }
        self.go_on(ActionState::States);
    }

    /// `ProcessBattleActionStateEffects`
    fn states(&mut self, game: &mut Game, action: &mut Algorithm, target: BattlerId) {
        match self.steps.substate {
            substate::BEGIN => {
                if self.steps.index >= action.effect.states.len() {
                    return self.go_on(ActionState::Attributes);
                }
                let was_dead = game.battler(target).is_dead();
                let index = &mut self.steps.index;
                let Some(message) = apply_states(game, action, target, was_dead, index) else {
                    return;
                };
                self.steps.pending_message = message;
                self.take_back(self.steps.results_line);
                if !was_dead && game.battler(target).is_dead() {
                    // RPG_RT waits here once more. The original leaves that out.
                    self.show_death(game, target);
                    self.go_on(ActionState::Attributes);
                } else {
                    self.steps.substate = substate::STATES;
                }
            }
            substate::STATES => {
                self.set_wait(4, 4);
                self.steps.substate = substate::STATE_MESSAGE;
            }
            _ => self.show_and_go_on_with_next(game),
        }
    }

    /// `ProcessBattleActionAttributeEffects`
    fn attributes(&mut self, game: &mut Game, action: &mut Algorithm, target: BattlerId) {
        if self.steps.substate != substate::BEGIN {
            return self.show_and_go_on_with_next(game);
        }
        if self.steps.index >= action.effect.attributes.len() {
            return self.go_on(ActionState::Finished);
        }
        self.steps.pending_message = shift_attributes(game, action, target, &mut self.steps.index);
        self.take_back(self.steps.results_line);
        self.set_wait(4, 4);
        self.steps.substate = substate::MESSAGE;
    }

    /// The message of a state or an attribute, which can be empty, and then the next one
    fn show_and_go_on_with_next(&mut self, game: &Game) {
        self.show_pending_message(game);
        self.set_wait(20, 60);
        self.steps.index += 1;
        self.steps.substate = substate::BEGIN;
    }

    /// `ProcessBattleActionDeath`
    fn show_death(&mut self, game: &mut Game, target: BattlerId) {
        let message = terms::death_message(&game.env, game.battler(target));
        self.show(game, &message);
        self.set_wait(36, 60);
        if let BattlerId::Enemy(index) = target {
            game.battle.enemies[index].death_timer = DEATH_FRAMES;
            system::se_play_system(game, Sfx::EnemyKill);
        }
    }

    /// `ProcessBattleActionFinished`: once more, the next target, or the end
    fn finished(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        if action.repeat_next(game, true) || action.target_next(game) {
            self.take_back(self.steps.start_line);
            self.go_on(ActionState::Execute);
            return ActionReturn::Continue;
        }
        self.message_window.clear();
        action.process_post_action_switches(game);
        ActionReturn::Finished
    }
}

/// The states of somebody whose turn begins. Returns the message of the most important one, to
/// which the name still has to come. A state that has ended always has a message, even an empty
/// one.
fn process_states(game: &mut Game, source: BattlerId) -> Option<String> {
    let data = game.battler_data_mut(source);
    data.battle_turn = data.battle_turn.wrapping_add(1);
    let healed = battler::battle_state_heal(game, source);
    let (mut battler, env) = game.battler_mut(source);
    battler.apply_conditions(env);

    let battler = battler.get();
    let states = (1..).zip(&env.db.states);
    let (state_id, state) = states
        .filter(|(state_id, _)| healed.contains(state_id) || battler.has_state(*state_id))
        .max_by_key(|(_, state)| state.priority)?;
    if healed.contains(&state_id) {
        Some(state.message_recovery.clone())
    } else {
        (!state.message_affected.is_empty()).then(|| state.message_affected.clone())
    }
}

/// Sound, shaking of the screen and blinking for damage that is not absorbed
fn show_hit(game: &mut Game, target: BattlerId, change: i32) {
    match target {
        BattlerId::Actor(_) => {
            system::se_play_system(game, Sfx::AllyDamage);
            if change < 0 {
                game.screen.shake_once(3, 5, 8);
            }
        }
        BattlerId::Enemy(index) => {
            system::se_play_system(game, Sfx::EnemyDamage);
            game.battle.enemies[index].blink_timer = BLINK_FRAMES;
        }
    }
}

fn damage_message(game: &Game, target: BattlerId, hp: Change) -> String {
    let (env, target) = (&game.env, game.battler(target));
    let value = hp.value.wrapping_neg();
    if hp.is_absorbed {
        // The original names the target also as the one who absorbs. Only the English engine
        // shows that name.
        let points = &env.db.terms.health_points;
        terms::parameter_absorbed_message(env, target, target, value, points)
    } else if value == 0 {
        terms::undamaged_message(env, target)
    } else {
        terms::damaged_message(env, target, value)
    }
}

/// Takes the next state away that ends by the blow, from `index` on, which is behind it then.
/// Returns its message.
fn heal_by_attack(game: &mut Game, action: &mut Algorithm, index: &mut usize) -> Option<String> {
    let db = game.env.db.clone();
    while let Some(&effect) = action.effect.states.get(*index) {
        *index += 1;
        if effect.change == StateChange::HealedByAttack
            && let Some(state) = lcf::element(&db.states, effect.state_id)
            && let Some(target) = action.target()
        {
            action.apply_state_effect(game, effect);
            let target = game.battler(target);
            return Some(terms::state_recovery_message(&game.env, target, state));
        }
    }
    None
}

/// Changes one of the values of the target. Returns the message, empty without a change.
fn apply_param(game: &mut Game, action: &mut Algorithm, target: BattlerId, which: usize) -> String {
    let db = game.env.db.clone();
    let terms = &db.terms;
    let effect = &action.effect;
    // Damage was shown before, and who comes back to life has got the HP with it.
    let recovers_hp = effect.hp.value > 0 && !effect.revived;
    let absorbs_sp = effect.sp.is_absorbed;
    let (is_absorbed, points) = match which {
        0 | 1 => (false, ""),
        2 => (effect.atk.is_absorbed, &*terms.attack),
        3 => (effect.def.is_absorbed, &*terms.defense),
        4 => (effect.spi.is_absorbed, &*terms.spirit),
        _ => (effect.agi.is_absorbed, &*terms.agility),
    };
    let value = match which {
        0 if recovers_hp => action.apply_hp_effect(game),
        0 => return String::new(),
        1 => action.apply_sp_effect(game),
        2 => action.apply_atk_effect(game),
        3 => action.apply_def_effect(game),
        4 => action.apply_spi_effect(game),
        _ => action.apply_agi_effect(game),
    };

    let env = &game.env;
    let (source, target) = (game.battler(action.source), game.battler(target));
    let loss = value.wrapping_neg();
    match which {
        0 => terms::recovered_message(env, target, value, &terms.health_points),
        // Absorbing has a message also if nothing was left.
        1 if absorbs_sp => {
            terms::parameter_absorbed_message(env, source, target, loss, &terms.spirit_points)
        }
        1 if value > 0 => terms::recovered_message(env, target, value, &terms.spirit_points),
        1 => terms::sp_reduce_message(env, target, loss),
        _ if is_absorbed && value != 0 => {
            terms::parameter_absorbed_message(env, source, target, loss, points)
        }
        _ => terms::parameter_change_message(env, target, value, points),
    }
}

/// Changes the states of the target from `index` on, up to one that has a message or kills. Its
/// place is in `index` then. `None` if there is a state in between that has ended by the blow
/// before: the original starts again behind it.
fn apply_states(
    game: &mut Game,
    action: &mut Algorithm,
    target: BattlerId,
    was_dead: bool,
    index: &mut usize,
) -> Option<String> {
    let db = game.env.db.clone();
    while let Some(&effect) = action.effect.states.get(*index) {
        if effect.change == StateChange::HealedByAttack {
            *index += 1;
            return None;
        }
        if let Some(state) = lcf::element(&db.states, effect.state_id) {
            action.apply_state_effect(game, effect);
            let (env, target) = (&game.env, game.battler(target));
            let message = match effect.change {
                StateChange::Inflicted => terms::state_inflict_message(env, target, state),
                StateChange::Healed => terms::state_recovery_message(env, target, state),
                StateChange::AlreadyInflicted => terms::state_already_message(env, target, state),
                _ => String::new(),
            };
            if (!was_dead && target.is_dead()) || !message.is_empty() {
                return Some(message);
            }
        }
        *index += 1;
    }
    Some(String::new())
}

/// Shifts the attributes of the target from `index` on, up to one that changes. Its place is in
/// `index` then. Returns its message.
fn shift_attributes(
    game: &mut Game,
    action: &mut Algorithm,
    target: BattlerId,
    index: &mut usize,
) -> String {
    while let Some(&shift) = action.effect.attributes.get(*index) {
        let shifted = action.apply_attribute_shift_effect(game, shift);
        if shifted != 0
            && let Some(attribute) = lcf::element(&game.env.db.attributes, shift.0)
        {
            let target = game.battler(target);
            return terms::attribute_shift_message(&game.env, target, shifted, attribute);
        }
        *index += 1;
    }
    String::new()
}

#[cfg(test)]
mod tests;
