//! The steps of an action in battles of 2003: `ProcessBattleAction...` of
//! `src/scene_battle_rpg2k3.cpp`. `movement` has the ways of the actors and of their weapons
//! to the targets.

mod movement;
#[cfg(test)]
mod tests;

use super::{EventTrigger, SceneBattle2k3, face_target};
use crate::engine::algorithm::{Algorithm, Kind};
use crate::engine::battle;
use crate::engine::battler::{self, BattlerId, Side};
use crate::engine::enemy::{BLINK_FRAMES, DEATH_FRAMES};
use crate::engine::font::system_color;
use crate::engine::game::Game;
use crate::engine::interpreter::commands_maniac_battle::{self, Hook};
use crate::engine::scene_battle::{self, State};
use crate::engine::system::{self, Sfx};
use crate::engine::view::sprite_actor::{self, LoopState, state as pose};
use crate::engine::view::spriteset_battle;
use crate::lcf::{self, BattleCommand, BattlerAnimation, BattlerAnimationItemSkill};

pub(super) use movement::Cba;

/// `cba_num_move_frames`: a way is over when `Cba::move_frame` comes here.
pub(super) const MOVE_FRAMES: i32 = 25;

/// `BattleActionState`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ActionState {
    #[default]
    Begin,
    PreEvents,
    Conditions,
    Notify,
    Combo,
    StartAlgo,
    CbaInit,
    CbaMove,
    StartAnimation,
    CbaRangedWeaponInit,
    CbaRangedWeaponMove,
    Animation,
    AnimationReflect,
    FinishPose,
    Execute,
    SwitchEvents,
    Apply,
    PostAction,
    PostEvents,
    Finished,
}

/// `BattleActionReturn`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActionReturn {
    Continue,
    Wait,
    Finished,
}

impl SceneBattle2k3 {
    /// `ProcessBattleAction`: one step of the action.
    pub(super) fn process_battle_action(
        &mut self,
        game: &mut Game,
        action: &mut Algorithm,
    ) -> ActionReturn {
        // `EndNotification` for one that this action has begun
        self.base.help_window.window.visible = false;

        // At once for the dead, without animations and delays
        if action.kind == Kind::None && game.battler(action.source).is_dead() {
            return ActionReturn::Finished;
        }

        let is_enemy_attack = matches!(action.kind, Kind::Normal(_)) && action.source.is_enemy();
        if battle::is_battle_animation_waiting(game) && !is_enemy_attack {
            return ActionReturn::Wait;
        }

        if let BattlerId::Actor(actor_id) = action.source {
            let runs_with_pose = matches!(
                self.battle_action_state,
                ActionState::CbaMove
                    | ActionState::StartAnimation
                    | ActionState::CbaRangedWeaponInit
                    | ActionState::CbaRangedWeaponMove
                    | ActionState::Animation
            );
            if !sprite_actor::is_idling(game, actor_id) && !runs_with_pose {
                return ActionReturn::Wait;
            }
        }

        match self.battle_action_state {
            ActionState::Begin => self.begin(game, action),
            ActionState::PreEvents => self.pre_events(game, action),
            ActionState::Conditions => self.conditions(game),
            ActionState::Notify => self.notify(game, action),
            ActionState::Combo => self.combo(game, action),
            ActionState::StartAlgo => self.start_algo(game, action),
            ActionState::CbaInit => {
                self.cba_init(game, action);
                self.go_on(ActionState::CbaMove, ActionReturn::Wait)
            }
            ActionState::CbaMove => self.process_cba_move(game),
            ActionState::StartAnimation => self.start_animation(game, action),
            ActionState::CbaRangedWeaponInit => self.ranged_weapon_init(game, action),
            ActionState::CbaRangedWeaponMove => self.ranged_weapon_move(game, action),
            ActionState::Animation => self.animation(game, action),
            ActionState::AnimationReflect => self.animation_reflect(game, action),
            ActionState::FinishPose => {
                finish_pose(game, action.source);
                self.go_on(ActionState::Execute, ActionReturn::Continue)
            }
            ActionState::Execute => self.execute(game, action),
            ActionState::SwitchEvents => self.after_events(game, action, ActionState::Apply),
            ActionState::Apply => self.apply(game, action),
            ActionState::PostAction => self.post_action(game, action),
            ActionState::PostEvents => self.after_events(game, action, ActionState::Finished),
            ActionState::Finished => {
                self.first_strike = false;
                ActionReturn::Finished
            }
        }
    }

    /// `SetBattleActionState` and the end of a step
    fn go_on(&mut self, next: ActionState, result: ActionReturn) -> ActionReturn {
        self.battle_action_state = next;
        result
    }

    /// `ProcessBattleActionBegin`
    fn begin(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        let source = action.source;
        // RPG_RT bug: actors hit and hurt all enemies as if those were in the front row. The
        // copy that the source keeps is the one that runs after the events.
        if let BattlerId::Actor(actor_id) = source {
            action.set_treat_enemies_as_if_in_front_row(true);
            if let Some(chosen) = &mut game.battler_data_mut(source).algorithm {
                chosen.set_treat_enemies_as_if_in_front_row(true);
            }

            // What conditions of events ask for. The actions of enemies do not change it, so
            // events see the last actor then.
            let interpreter = &mut game.battle.interpreter;
            interpreter.current_actor_id = actor_id;
            if let Kind::Normal(_) | Kind::Skill { .. } | Kind::Item { .. } = action.kind {
                let target = match action.original_single_target() {
                    Some(BattlerId::Enemy(index)) => Some(index),
                    _ => None,
                };
                if let Some(index) = target {
                    interpreter.target_enemy_index = index as i32;
                }
                interpreter.targets_single_enemy = target.is_some();
            }
        }
        self.go_on(ActionState::PreEvents, ActionReturn::Continue)
    }

    /// `ProcessBattleActionPreEvents`: events run, and then what the source does can be another
    /// action.
    fn pre_events(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        let source = action.source;
        if !self.check_battle_end_and_schedule_events(
            game,
            EventTrigger::BeforeBattleAction,
            Some(source),
        ) {
            return ActionReturn::Continue;
        }
        // Events can go on while an animation of them is there.
        if battle::is_battle_animation_waiting(game) {
            return ActionReturn::Wait;
        }

        // SP are gone, silence, ...
        scene_battle::prepare_battle_action(game, source);
        // One that has an action keeps some action until it is over.
        let Some(chosen) = &game.battler_data(source).algorithm else {
            return ActionReturn::Finished;
        };
        *action = chosen.clone();

        let battler = game.battler(source);
        if battler.is_hidden()
            || !battler::is_in_party(game, source)
            || !battler.can_act_or_recoverable(&game.env)
        {
            return ActionReturn::Finished;
        }

        if source.is_enemy() {
            if !battler::exists(game, source) && self.first_strike {
                return ActionReturn::Finished;
            }
            if !matches!(action.kind, Kind::None | Kind::DoNothing) {
                if game.env.is_english() || game.env.is_patch_dynrpg() {
                    system::se_play_system(game, Sfx::EnemyAttacks);
                }
                let data = game.battler_data_mut(source);
                data.flash([31, 31, 31], 32, 48);
            }
        }
        self.go_on(ActionState::Conditions, ActionReturn::Continue)
    }

    /// `ProcessBattleActionConditions`: states of all battlers hurt, heal and end.
    fn conditions(&mut self, game: &mut Game) -> ActionReturn {
        let mut battlers = battle::active_battlers(game, Side::Allies);
        battlers.extend(battle::active_battlers(game, Side::Enemies));
        for id in battlers {
            battler::battle_state_heal(game, id);
            let (mut battler, env) = game.battler_mut(id);
            let change = battler.apply_conditions(env);
            if change != 0 {
                draw_change(game, id, change);
            }
            if let BattlerId::Actor(actor_id) = id {
                sprite_actor::detect_state_change(game, actor_id);
            }
        }
        self.base.status_window.refresh(game);
        self.go_on(ActionState::Notify, ActionReturn::Continue)
    }

    /// `ProcessBattleActionNotify`
    fn notify(&mut self, game: &mut Game, action: &Algorithm) -> ActionReturn {
        let text = action.start_message(game, 0);
        self.show_notification(game, &text);
        if !text.is_empty() {
            match action.kind {
                Kind::Skill { .. } => self.base.set_wait(15, 50),
                _ => self.base.set_wait(10, 40),
            }
        }
        self.go_on(ActionState::Combo, ActionReturn::Continue)
    }

    /// `ProcessBattleActionCombo`: an event has given the actor more attacks or skills with one
    /// command.
    fn combo(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        if let BattlerId::Actor(_) = action.source {
            let data = game.battler_data(action.source);
            let (command_id, times) = (data.combo_command_id, data.combo_times);
            if times > 1 && command_id >= 0 && command_id == data.last_battle_action {
                let commands = &game.env.db.battlecommands.commands;
                let kind = lcf::element(commands, command_id).map(|command| command.r#type);
                if let Some(
                    BattleCommand::TYPE_ATTACK
                    | BattleCommand::TYPE_SKILL
                    | BattleCommand::TYPE_SUBSKILL,
                ) = kind
                {
                    action.apply_combo_hits_multiplier(times);
                }
            }
        }
        self.go_on(ActionState::StartAlgo, ActionReturn::Continue)
    }

    /// `ProcessBattleActionStartAlgo`: for each repetition
    fn start_algo(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        let targets_party = action.original_party_target().is_some();
        action.start(game);

        let BattlerId::Actor(actor_id) = action.source else {
            return self.go_on(ActionState::StartAnimation, ActionReturn::Wait);
        };
        if action.kind == Kind::Escape {
            self.set_state(game, State::Escape);
            return ActionReturn::Continue;
        }
        if let (false, Some(target @ BattlerId::Enemy(_))) = (targets_party, action.target()) {
            face_target(game, actor_id, target);
        }
        if action.current_repeat() == 0 && self.starts_way(game, action) {
            return self.go_on(ActionState::CbaInit, ActionReturn::Wait);
        }
        self.go_on(ActionState::StartAnimation, ActionReturn::Wait)
    }

    /// `ProcessBattleActionStartAnimation`: the pose of an actor and the weapon in its hand
    fn start_animation(&mut self, game: &mut Game, action: &Algorithm) -> ActionReturn {
        let next = match action.source {
            BattlerId::Actor(actor_id) if start_pose(game, actor_id, action) => {
                ActionState::CbaRangedWeaponInit
            }
            _ => ActionState::Animation,
        };
        self.go_on(next, ActionReturn::Wait)
    }

    /// `ProcessBattleActionAnimation`: the animation at the targets
    fn animation(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        play_animation(game, action, action.source);
        if let Some(sound) = action.start_se(game) {
            system::se_play(game, &sound, false);
        }
        if action.cba_movement(game) != BattlerAnimationItemSkill::MOVEMENT_NONE {
            self.cba.is_back = true;
        }
        let next = if action.reflect_targets(game) {
            ActionState::AnimationReflect
        } else {
            ActionState::Execute
        };
        self.go_on(next, ActionReturn::Continue)
    }

    /// `ProcessBattleActionAnimationReflect`: once more, at the new targets
    fn animation_reflect(&mut self, game: &mut Game, action: &Algorithm) -> ActionReturn {
        if let Some(reflecting) = action.reflect_target() {
            play_animation(game, action, reflecting);
        }
        self.go_on(ActionState::FinishPose, ActionReturn::Continue)
    }

    /// `ProcessBattleActionExecute`: calculates what happens to one target.
    fn execute(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        if !action.is_current_target_valid(game) {
            return self.go_back(game, action);
        }
        finish_pose(game, action.source);

        action.execute(game);
        action.apply_custom_effect(game);
        action.apply_switch_effect(game);
        let next = if action.effect.switch_id > 0 {
            ActionState::SwitchEvents
        } else {
            ActionState::Apply
        };
        self.go_on(next, ActionReturn::Continue)
    }

    /// `ProcessBattleActionSwitchEvents` and `ProcessBattleActionPostEvents`
    fn after_events(
        &mut self,
        game: &mut Game,
        action: &Algorithm,
        next: ActionState,
    ) -> ActionReturn {
        let trigger = EventTrigger::AfterBattleAction;
        if self.check_battle_end_and_schedule_events(game, trigger, Some(action.source)) {
            self.battle_action_state = next;
        }
        ActionReturn::Continue
    }

    /// `ProcessBattleActionApply`: the target gets what `execute` has found out, and all see
    /// it.
    fn apply(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        // `execute` had one, and nothing takes it away.
        let Some(target) = action.target() else {
            return self.go_on(ActionState::PostAction, ActionReturn::Continue);
        };
        let was_dead = game.battler(target).is_dead();

        // RPG_RT bug: an absorbing skill that heals because of negative attributes does not
        // absorb HP any more. This is not so for SP.
        let was_absorbing_hp = action.effect.hp.is_absorbed;
        if was_absorbing_hp && action.effect.hp.value > 0 {
            action.effect.hp.is_absorbed = false;
        }

        action.apply_hp_effect(game);
        // RPG_RT bug: damage that heals because of negative attributes heals twice. The number
        // shows only one of them.
        let hp = action.effect.hp;
        if !action.effect.positive && !was_absorbing_hp && hp.is_set && hp.value > 0 {
            action.apply_hp_effect(game);
        }
        action.apply_sp_effect(game);
        action.apply_atk_effect(game);
        action.apply_def_effect(game);
        action.apply_spi_effect(game);
        action.apply_agi_effect(game);
        action.apply_state_effects(game);
        action.apply_attribute_shift_effects(game);

        self.show_target(game, action, target, was_dead);
        if action.effect.success {
            show_success(game, action, target);
        } else {
            if let Some(sound) = action.failure_se(game) {
                system::se_play(game, &sound, false);
            }
            let db = game.env.db.clone();
            let kind = FloatText::Miss;
            draw_float_text(game, target, system_color::DEFAULT, &db.terms.miss, kind);
        }
        self.base.status_window.refresh(game);

        if action.target_next(game) {
            return self.go_on(ActionState::Execute, ActionReturn::Continue);
        }
        if action.repeat_next(game, false) {
            return self.go_on(ActionState::StartAlgo, ActionReturn::Continue);
        }
        if let (BattlerId::Actor(actor_id), Kind::Normal(_)) = (action.source, &action.kind) {
            finish_attack(game, actor_id, action);
        }
        self.go_back(game, action)
    }

    /// The part of `ProcessBattleActionApply` with the pose or the picture of the target
    fn show_target(
        &mut self,
        game: &mut Game,
        action: &Algorithm,
        target: BattlerId,
        was_dead: bool,
    ) {
        let (hp, success) = (action.effect.hp, action.effect.success);
        let is_dead = game.battler(target).is_dead();
        match target {
            BattlerId::Actor(actor_id) => {
                if success && hp.is_set && hp.value < 0 && !is_dead {
                    let default = LoopState::DefaultAfterFinish;
                    sprite_actor::set_animation_state(game, actor_id, pose::DAMAGE, default, 0);
                }
                if !was_dead && is_dead {
                    let wait = LoopState::WaitAfterFinish;
                    sprite_actor::set_animation_state(game, actor_id, pose::DEAD, wait, 0);
                }
                sprite_actor::detect_state_change(game, actor_id);
            }
            BattlerId::Enemy(index) => {
                if success && hp.is_set && hp.value <= 0 {
                    game.battle.enemies[index].blink_timer = BLINK_FRAMES;
                }
                if success && !was_dead && is_dead {
                    system::se_play_system(game, Sfx::EnemyKill);
                    game.battle.enemies[index].death_timer = DEATH_FRAMES;
                    self.refresh_target_window(game);
                }
            }
        }
    }

    /// `ProcessBattleActionPostAction`
    fn post_action(&mut self, game: &mut Game, action: &mut Algorithm) -> ActionReturn {
        action.process_post_action_switches(game);
        // RPG_RT bug: events do not run after the other actions of actors.
        let has_events =
            action.source.is_enemy() || matches!(action.kind, Kind::Normal(_) | Kind::Skill { .. });
        let next = if has_events {
            ActionState::PostEvents
        } else {
            ActionState::Finished
        };
        self.go_on(next, ActionReturn::Continue)
    }

    /// The way back if the action has one, else its end
    fn go_back(&mut self, game: &Game, action: &Algorithm) -> ActionReturn {
        let next = if action.cba_movement(game) == BattlerAnimationItemSkill::MOVEMENT_NONE {
            ActionState::PostAction
        } else {
            ActionState::CbaInit
        };
        self.go_on(next, ActionReturn::Continue)
    }
}

/// `AdjustPoseForDirection`
fn adjust_pose_for_direction(pose: i32, is_flipped: bool) -> i32 {
    match pose {
        BattlerAnimation::POSE_ATTACK_RIGHT if is_flipped => BattlerAnimation::POSE_ATTACK_LEFT,
        BattlerAnimation::POSE_ATTACK_LEFT if is_flipped => BattlerAnimation::POSE_ATTACK_RIGHT,
        BattlerAnimation::POSE_WALK_RIGHT if is_flipped => BattlerAnimation::POSE_WALK_LEFT,
        BattlerAnimation::POSE_WALK_LEFT if is_flipped => BattlerAnimation::POSE_WALK_RIGHT,
        _ => pose,
    }
}

/// The pose of the actor for this action. True if a weapon flies then.
fn start_pose(game: &mut Game, actor_id: i32, action: &Algorithm) -> bool {
    if sprite_actor::sprite(game, actor_id).is_none() {
        return false;
    }
    let source_pose = action.source_pose(game);
    let is_flipped = game.battler(action.source).is_direction_flipped();
    let pose = adjust_pose_for_direction(source_pose, is_flipped);
    if pose == BattlerAnimation::POSE_IDLE {
        finish_pose(game, action.source);
        return false;
    }

    let mut animation_id = 0;
    let mut is_ranged = false;
    if let Kind::Normal(_) = action.kind {
        if let Some(sprite) = sprite_actor::sprite_mut(game, actor_id) {
            sprite.set_normal_attacking(true);
        }
        let weapons = game.view.battle.as_ref().map(|view| &view.weapons);
        if weapons.is_some_and(|weapons| weapons.contains_key(&actor_id))
            && let Some(data) = action.weapon_animation_data(game).cloned()
        {
            match data.r#type {
                BattlerAnimationItemSkill::ANIM_TYPE_WEAPON if data.weapon_animation_id >= 0 => {
                    let is_left = source_pose == BattlerAnimation::POSE_ATTACK_LEFT;
                    swing_weapon(game, actor_id, data.weapon_animation_id, is_left);
                }
                BattlerAnimationItemSkill::ANIM_TYPE_BATTLE => {
                    animation_id = data.battle_animation_id;
                }
                _ => {}
            }
            is_ranged = data.ranged;
        }
    }
    let number = pose.wrapping_add(1);
    let wait = LoopState::WaitAfterFinish;
    sprite_actor::set_animation_state(game, actor_id, number, wait, animation_id);
    is_ranged
}

/// `SetWeaponAnimation` and `StartAttack` of the weapon that the actor holds. The weapon asks
/// the game for the actor, so it is out of it meanwhile.
fn swing_weapon(game: &mut Game, actor_id: i32, weapon_animation_id: i32, is_left: bool) {
    let view = game.view.battle.as_mut();
    let Some(mut weapon) = view.and_then(|view| view.weapons.remove(&actor_id)) else {
        return;
    };
    weapon.set_weapon_animation(weapon_animation_id.wrapping_add(1));
    weapon.start_attack(game, is_left);
    if let Some(view) = &mut game.view.battle {
        view.weapons.insert(actor_id, weapon);
    }
}

/// The end of the pose of a normal attack
fn finish_attack(game: &mut Game, actor_id: i32, action: &Algorithm) {
    let Some(sprite) = sprite_actor::sprite_mut(game, actor_id) else {
        return;
    };
    sprite.set_normal_attacking(false);
    let is_weapon = action
        .weapon_animation_data(game)
        .is_some_and(|data| data.r#type == BattlerAnimationItemSkill::ANIM_TYPE_WEAPON);
    let view = game.view.battle.as_mut();
    if is_weapon && let Some(weapon) = view.and_then(|view| view.weapons.get_mut(&actor_id)) {
        weapon.stop_attack();
    }
}

/// `SetAnimationLoop`: after its pose the actor stands there as usual.
fn finish_pose(game: &mut Game, source: BattlerId) {
    if let BattlerId::Actor(actor_id) = source
        && let Some(sprite) = sprite_actor::sprite_mut(game, actor_id)
    {
        sprite.set_animation_loop(LoopState::DefaultAfterFinish);
    }
}

/// `PlayAnimation` with `CheckAnimFlip`: `from` is who the animation comes from.
fn play_animation(game: &mut Game, action: &Algorithm, from: BattlerId) {
    let animation_id = action.animation_id(game, 0);
    if animation_id != 0 {
        let invert = check_anim_flip(game, from);
        action.play_animation(game, animation_id, false, -1, invert);
    }
}

/// `CheckAnimFlip`: animations can be turned around if the battler attacks from the other side.
fn check_anim_flip(game: &Game, battler: BattlerId) -> bool {
    game.env.db.system.invert_animations
        && game.battler(battler).is_direction_flipped() != battler.is_enemy()
}

/// The part of `ProcessBattleActionApply` for an action that has hit: numbers and sounds
fn show_success(game: &mut Game, action: &Algorithm, target: BattlerId) {
    let effect = &action.effect;
    if effect.critical_hit {
        game.screen.flash_once([28; 3], 20, 8);
    }
    if !effect.hp.is_set {
        return;
    }
    let hp = effect.hp.value;
    let is_damage = !effect.positive && !effect.hp.is_absorbed;
    if hp != 0 || is_damage {
        draw_change(game, target, hp);
        if effect.hp.is_absorbed {
            draw_change(game, action.source, hp.wrapping_neg());
        }
    }
    if is_damage {
        system::se_play_system(
            game,
            match target.side() {
                Side::Allies => Sfx::AllyDamage,
                Side::Enemies => Sfx::EnemyDamage,
            },
        );
    }
}

/// The number for a change of HP
fn draw_change(game: &mut Game, battler: BattlerId, change: i32) {
    let (color, kind) = if change > 0 {
        (system_color::HEAL, FloatText::Heal)
    } else {
        (system_color::DEFAULT, FloatText::Damage)
    };
    let text = change.unsigned_abs().to_string();
    draw_float_text(game, battler, color, &text, kind);
}

/// `FloatTextType`
#[derive(Clone, Copy)]
pub(super) enum FloatText {
    Damage = 0,
    Heal = 1,
    Miss = 2,
}

/// `DrawFloatText`: an event of the Maniac patch can show the number itself.
pub(super) fn draw_float_text(
    game: &mut Game,
    battler: BattlerId,
    color: i32,
    text: &str,
    kind: FloatText,
) {
    let place = game.battler_data(battler).position;
    if game.env.is_patch_maniac() {
        let values = [place.0, place.1, kind as i32, leading_number(text)];
        if commands_maniac_battle::run_hook(game, Hook::DamagePop, battler, &values) {
            return;
        }
    }
    spriteset_battle::add_float_text(game, place, color, text);
}

/// What `std::istream` reads as an `int`: 0 for a text that begins with something else
fn leading_number(text: &str) -> i32 {
    let text = text.trim_start_matches([' ', '\t', '\n', '\x0b', '\x0c', '\r']);
    let (is_negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let digits = digits.bytes().take_while(u8::is_ascii_digit);
    let value = digits.fold(0i64, |value, digit| {
        (value * 10 + i64::from(digit - b'0')).min(1 << 31)
    });
    let value = if is_negative { -value } else { value };
    value.min(i32::MAX.into()) as i32
}
