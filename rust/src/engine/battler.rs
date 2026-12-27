//! What actors and enemies have in common in battles: `src/game_battler.cpp`.
//!
//! Somebody in a battle is named by a [`BattlerId`]. [`Game::battler`] gives a [`Battler`] to
//! ask and [`Game::battler_mut`] a [`BattlerMut`] to change; both are references that know what
//! they point to, and the rules that are the same for both kinds are their methods.

use super::actors::{self, Actor, Actors, Parameter};
use super::algo;
use super::algorithm::{Algorithm, Kind};
use super::battle::Battle;
use super::enemy::Enemy;
use super::env::Env;
use super::game::Game;
use super::rand::Rand;
use super::screen::Screen;
use super::state::{self, PermanentStates};
use super::view::sprite_actor;
use super::{flash, output, shake, system};
use crate::gfx::color::Color;
use crate::lcf::{self, Item, Skill, State};

/// `GetMaxAtbGauge`
pub const MAX_ATB_GAUGE: i32 = 300_000;

/// Somebody who fights: `Game_Battler*` of the original. One is only made for an actor of the
/// database and for an enemy of this battle, and both stay until its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BattlerId {
    /// ID of the actor
    Actor(i32),
    /// Index in `battle.enemies`, from 0
    Enemy(usize),
}

/// One of the two parties: `Game_Party_Base*`, and `BattlerType` of a battler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Allies = 0,
    Enemies = 1,
}

impl Side {
    pub fn other(self) -> Self {
        match self {
            Side::Allies => Side::Enemies,
            Side::Enemies => Side::Allies,
        }
    }
}

impl BattlerId {
    /// `GetType`, `GetParty`
    pub fn side(self) -> Side {
        match self {
            BattlerId::Actor(_) => Side::Allies,
            BattlerId::Enemy(_) => Side::Enemies,
        }
    }

    pub fn is_enemy(self) -> bool {
        self.side() == Side::Enemies
    }
}

/// `Game_Battler::Weapon`: which weapon of an actor a question is about
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weapon {
    All,
    /// Bare hands
    None,
    Primary,
    Secondary,
}

/// The values that only a battle needs. They are not saved.
#[derive(Clone, Debug)]
pub struct BattlerData {
    /// `gauge`, from 0 to [`MAX_ATB_GAUGE`]. No battle resets it.
    pub(super) atb_gauge: i32,
    /// What it will do, or does now. The scene has its own copy of an action that runs.
    pub algorithm: Option<Algorithm>,
    pub atk_modifier: i32,
    pub def_modifier: i32,
    pub spi_modifier: i32,
    pub agi_modifier: i32,
    pub battle_turn: i32,
    /// Counts the frames of a battle from a random start.
    pub frame_counter: i32,
    /// The battle command that was used last, -1 for none
    pub last_battle_action: i32,
    /// -1 for none
    pub combo_command_id: i32,
    pub combo_times: i32,
    pub position: (i32, i32),
    pub defending: bool,
    pub charged: bool,
    pub hidden: bool,
    pub direction_flipped: bool,
    /// From -1 to 1 for each attribute; can be shorter than the list of them
    pub attribute_shift: Vec<i32>,
    /// `battle_order`, for the order of the turns in 2000
    pub battle_order: i32,
    pub shake: Shake,
    pub flash: Flash,
    /// States of which the Maniac patch does not know yet, see
    /// [`run_state_hooks`](super::battle::run_state_hooks)
    pub new_states: Vec<i32>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Shake {
    pub position: i32,
    pub time_left: i32,
    pub strength: i32,
    pub speed: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Flash {
    pub color: [i32; 3],
    pub time_left: i32,
    pub current_level: f64,
}

/// `Utils::Clamp`, which does not mind limits in the wrong order
pub(super) fn clamp(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

impl Default for BattlerData {
    fn default() -> Self {
        Self {
            atb_gauge: 0,
            algorithm: None,
            atk_modifier: 0,
            def_modifier: 0,
            spi_modifier: 0,
            agi_modifier: 0,
            battle_turn: 0,
            frame_counter: 0,
            last_battle_action: -1,
            combo_command_id: -1,
            combo_times: 1,
            position: (0, 0),
            defending: false,
            charged: false,
            hidden: false,
            direction_flipped: false,
            attribute_shift: Vec::new(),
            battle_order: 0,
            shake: Shake::default(),
            flash: Flash::default(),
            new_states: Vec::new(),
        }
    }
}

impl BattlerData {
    pub fn atb_gauge(&self) -> i32 {
        self.atb_gauge
    }

    pub fn set_atb_gauge(&mut self, value: i32) {
        self.atb_gauge = value.clamp(0, MAX_ATB_GAUGE);
    }

    pub fn increment_atb_gauge(&mut self, value: i32) {
        self.set_atb_gauge(self.atb_gauge.wrapping_add(value));
    }

    pub fn is_atb_gauge_full(&self) -> bool {
        self.atb_gauge >= MAX_ATB_GAUGE
    }

    /// `GetBattleComboTimes`: at least 1, also if an event has set less
    pub fn battle_combo_times(&self) -> i32 {
        self.combo_times.max(1)
    }

    /// `ShakeOnce`. The position stays, as that of the screen.
    pub fn shake_once(&mut self, strength: i32, speed: i32, frames: i32) {
        self.shake.strength = strength;
        self.shake.speed = speed;
        self.shake.time_left = frames;
    }

    /// `Flash`
    pub fn flash(&mut self, color: [i32; 3], power: i32, frames: i32) {
        self.flash = Flash {
            color,
            time_left: frames,
            current_level: f64::from(power),
        };
    }

    /// `GetFlashColor`
    pub fn flash_color(&self) -> Color {
        flash::color(self.flash.color, self.flash.current_level)
    }

    /// The end of `RemoveStates`, and a part of `AddState`: what the battler was going to do is
    /// over, if it was anything.
    fn drop_action(&mut self) {
        if let Some(action) = &mut self.algorithm
            && action.kind != Kind::None
        {
            *action = Algorithm::none(action.source);
        }
    }
}

/// Somebody to ask
#[derive(Clone, Copy)]
pub enum Battler<'a> {
    Actor(&'a Actor),
    Enemy(&'a Enemy),
}

/// Somebody to change
pub enum BattlerMut<'a> {
    Actor(&'a mut Actor),
    Enemy(&'a mut Enemy),
}

impl Game {
    pub fn battler(&self, id: BattlerId) -> Battler<'_> {
        Battler::of(&self.actors, &self.battle, id)
    }

    /// With the `Env` that most of its methods need
    pub fn battler_mut(&mut self, id: BattlerId) -> (BattlerMut<'_>, &Env) {
        (
            BattlerMut::of(&mut self.actors, &mut self.battle, id),
            &self.env,
        )
    }

    /// The values for battles of somebody
    pub fn battler_data(&self, id: BattlerId) -> &BattlerData {
        match self.battler(id) {
            Battler::Actor(actor) => &actor.battle,
            Battler::Enemy(enemy) => &enemy.battle,
        }
    }

    pub fn battler_data_mut(&mut self, id: BattlerId) -> &mut BattlerData {
        match self.battler_mut(id).0 {
            BattlerMut::Actor(actor) => &mut actor.battle,
            BattlerMut::Enemy(enemy) => &mut enemy.battle,
        }
    }
}

impl<'a> Battler<'a> {
    /// Panics if there is nobody with this name; see [`BattlerId`].
    pub fn of(actors: &'a Actors, battle: &'a Battle, id: BattlerId) -> Self {
        match id {
            BattlerId::Actor(id) => Battler::Actor(actors.get(id).unwrap()),
            BattlerId::Enemy(index) => Battler::Enemy(&battle.enemies[index]),
        }
    }

    pub fn data(self) -> &'a BattlerData {
        match self {
            Battler::Actor(actor) => &actor.battle,
            Battler::Enemy(enemy) => &enemy.battle,
        }
    }

    pub fn side(self) -> Side {
        match self {
            Battler::Actor(_) => Side::Allies,
            Battler::Enemy(_) => Side::Enemies,
        }
    }

    /// `GetId`: of the actor or of the enemy in the database
    pub fn id(self) -> i32 {
        match self {
            Battler::Actor(actor) => actor.data.id,
            Battler::Enemy(enemy) => enemy.enemy_id,
        }
    }

    /// `GetName`
    pub fn name(self, env: &'a Env) -> &'a str {
        match self {
            Battler::Actor(actor) => actor.name(env),
            Battler::Enemy(enemy) => &enemy.db(env).name,
        }
    }

    // States

    /// `GetStates`: turns by state
    pub fn states(self) -> &'a [i16] {
        match self {
            Battler::Actor(actor) => &actor.data.status,
            Battler::Enemy(enemy) => &enemy.states,
        }
    }

    pub fn has_state(self, state_id: i32) -> bool {
        state::has(state_id, self.states())
    }

    /// `GetInflictedStates`: their IDs
    pub fn inflicted_states(self) -> Vec<i32> {
        let states = (1..).zip(self.states());
        { states }
            .filter(|(_, turns)| **turns > 0)
            .map(|(id, _)| id)
            .collect()
    }

    /// The same as entries of the database
    fn inflicted(self, env: &'a Env) -> impl Iterator<Item = &'a State> {
        (env.db.states.iter().zip(self.states()))
            .filter(|(_, turns)| **turns > 0)
            .map(|(state, _)| state)
    }

    /// `GetInflictedStatesOrderedByPriority`
    pub fn states_by_priority(self, env: &'a Env) -> Vec<&'a State> {
        state::sorted_by_priority(env, self.states())
    }

    /// `GetSignificantState`: the one that is shown
    pub fn significant_state(self, env: &'a Env) -> Option<&'a State> {
        state::significant_state(env, self.states())
    }

    /// `GetSignificantRestriction`: a `State::RESTRICTION_...`
    pub fn significant_restriction(self, env: &Env) -> i32 {
        state::significant_restriction(env, self.states())
    }

    /// `GetPermanentStates`
    fn permanent_states(self, env: &Env) -> PermanentStates {
        match self {
            Battler::Actor(actor) => actor.permanent_states(env),
            Battler::Enemy(_) => PermanentStates::new(),
        }
    }

    /// `CanAct`: no state keeps the battler from doing anything.
    pub fn can_act(self, env: &Env) -> bool {
        self.inflicted(env)
            .all(|state| state.restriction != State::RESTRICTION_DO_NOTHING)
    }

    /// `CanActOrRecoverable`
    pub fn can_act_or_recoverable(self, env: &Env) -> bool {
        self.inflicted(env).all(|state| {
            state.restriction != State::RESTRICTION_DO_NOTHING || state.auto_release_prob != 0
        })
    }

    pub fn evades_all_physical_attacks(self, env: &Env) -> bool {
        self.inflicted(env).any(|state| state.avoid_attacks)
    }

    pub fn has_reflect_state(self, env: &Env) -> bool {
        self.inflicted(env).any(|state| state.reflect_magic)
    }

    /// `GetStateProbability`: percent
    pub fn state_probability(self, env: &Env, state_id: i32) -> i32 {
        match self {
            Battler::Actor(actor) => actor.state_probability(env, state_id),
            Battler::Enemy(enemy) => enemy.state_probability(env, state_id),
        }
    }

    // Attributes

    /// `GetBaseAttributeRate`: the rank without the shift of this battle
    pub fn base_attribute_rate(self, env: &Env, attribute_id: i32) -> i32 {
        match self {
            Battler::Actor(actor) => actor.base_attribute_rate(env, attribute_id),
            Battler::Enemy(enemy) => enemy.base_attribute_rate(env, attribute_id),
        }
    }

    /// `GetAttributeRate`: the rank from 0 (A) to 4 (E) with the shift of this battle
    pub fn attribute_rate(self, env: &Env, attribute_id: i32) -> i32 {
        let rank = self.base_attribute_rate(env, attribute_id);
        clamp(rank + self.attribute_rate_shift(attribute_id), 0, 4)
    }

    /// `CanShiftAttributeRate`: how much of the shift is possible
    pub fn can_shift_attribute_rate(self, env: &Env, attribute_id: i32, shift: i32) -> i32 {
        if lcf::element(&env.db.attributes, attribute_id).is_none() {
            return 0;
        }
        let old = self.attribute_rate_shift(attribute_id);
        clamp(old.wrapping_add(shift), -1, 1) - old
    }

    /// `GetAttributeRateShift`
    pub fn attribute_rate_shift(self, attribute_id: i32) -> i32 {
        lcf::element(&self.data().attribute_shift, attribute_id).map_or(0, |shift| *shift)
    }

    pub fn is_immune_to_attribute_downshifts(self, env: &Env) -> bool {
        match self {
            Battler::Actor(actor) => {
                { actor.db_actor(env) }.is_some_and(|db| db.easyrpg_immune_to_attribute_downshifts)
            }
            Battler::Enemy(enemy) => enemy.db(env).easyrpg_immune_to_attribute_downshifts,
        }
    }

    // Values

    pub fn hp(self) -> i32 {
        match self {
            Battler::Actor(actor) => actor.hp(),
            Battler::Enemy(enemy) => enemy.hp,
        }
    }

    pub fn sp(self) -> i32 {
        match self {
            Battler::Actor(actor) => actor.sp(),
            Battler::Enemy(enemy) => enemy.sp,
        }
    }

    pub fn max_hp(self, env: &Env) -> i32 {
        self.base(env, Parameter::MaxHp, Weapon::All)
    }

    pub fn max_sp(self, env: &Env) -> i32 {
        self.base(env, Parameter::MaxSp, Weapon::All)
    }

    pub fn has_full_hp(self, env: &Env) -> bool {
        self.hp() == self.max_hp(env)
    }

    pub fn has_full_sp(self, env: &Env) -> bool {
        self.sp() == self.max_sp(env)
    }

    /// `GetBaseAtk` and so on. Those of an enemy have no limits.
    fn base(self, env: &Env, parameter: Parameter, weapon: Weapon) -> i32 {
        let enemy = match self {
            Battler::Actor(actor) => return actor.base_with_weapon(env, parameter, weapon),
            Battler::Enemy(enemy) => enemy,
        };
        let db = enemy.db(env);
        let value = match parameter {
            Parameter::MaxHp => db.max_hp,
            Parameter::MaxSp => db.max_sp,
            Parameter::Attack => db.attack,
            Parameter::Defense => db.defense,
            Parameter::Spirit => db.spirit,
            Parameter::Agility => db.agility,
        };
        enemy.scaling.apply(parameter, value)
    }

    /// What this battle has added to a value: `GetAtkModifier` and so on
    fn modifier(self, parameter: Parameter) -> i32 {
        let data = self.data();
        match parameter {
            Parameter::MaxHp | Parameter::MaxSp => 0,
            Parameter::Attack => data.atk_modifier,
            Parameter::Defense => data.def_modifier,
            Parameter::Spirit => data.spi_modifier,
            Parameter::Agility => data.agi_modifier,
        }
    }

    /// `AdjustParam` for a value that has the modifier: as the states change it
    /// (`CalcValueAfterAtkStates` and so on)
    pub(super) fn after_states(self, env: &Env, parameter: Parameter, value: i32) -> i32 {
        let affects: fn(&State) -> bool = match parameter {
            Parameter::Attack => |state| state.affect_attack,
            Parameter::Defense => |state| state.affect_defense,
            Parameter::Spirit => |state| state.affect_spirit,
            Parameter::Agility => |state| state.affect_agility,
            Parameter::MaxHp | Parameter::MaxSp => |_| false,
        };
        let value = clamp(value, 1, env.max_stat_battle_value());
        let mut half = false;
        let mut double = false;
        for state in self.inflicted(env).filter(|state| affects(state)) {
            half |= state.affect_type == State::AFFECT_TYPE_HALF;
            double |= state.affect_type == State::AFFECT_TYPE_DOUBLE;
        }
        // Not limited again, as in RPG_RT
        match (double, half) {
            (true, false) => value.wrapping_mul(2),
            (false, true) => (value / 2).max(1),
            _ => value,
        }
    }

    fn adjusted(self, env: &Env, parameter: Parameter, weapon: Weapon) -> i32 {
        let base = self.base(env, parameter, weapon);
        self.after_states(env, parameter, base.wrapping_add(self.modifier(parameter)))
    }

    /// `GetAtk`
    pub fn atk(self, env: &Env, weapon: Weapon) -> i32 {
        self.adjusted(env, Parameter::Attack, weapon)
    }

    pub fn def(self, env: &Env, weapon: Weapon) -> i32 {
        self.adjusted(env, Parameter::Defense, weapon)
    }

    pub fn spi(self, env: &Env, weapon: Weapon) -> i32 {
        self.adjusted(env, Parameter::Spirit, weapon)
    }

    pub fn agi(self, env: &Env, weapon: Weapon) -> i32 {
        self.adjusted(env, Parameter::Agility, weapon)
    }

    /// `GetBaseAtk`
    pub fn base_atk(self, env: &Env, weapon: Weapon) -> i32 {
        self.base(env, Parameter::Attack, weapon)
    }

    pub fn base_def(self, env: &Env, weapon: Weapon) -> i32 {
        self.base(env, Parameter::Defense, weapon)
    }

    pub fn base_spi(self, env: &Env, weapon: Weapon) -> i32 {
        self.base(env, Parameter::Spirit, weapon)
    }

    pub fn base_agi(self, env: &Env, weapon: Weapon) -> i32 {
        self.base(env, Parameter::Agility, weapon)
    }

    /// The modifier stays between a half less and twice the value.
    fn can_change_modifier(self, env: &Env, parameter: Parameter, change: i32) -> i32 {
        let old = self.modifier(parameter);
        let base = self.base(env, parameter, Weapon::All);
        let new = clamp(old.wrapping_add(change), base.wrapping_neg() / 2, base);
        new.wrapping_sub(old)
    }

    /// `CanChangeAtkModifier`: how much of the change is possible
    pub fn can_change_atk_modifier(self, env: &Env, change: i32) -> i32 {
        self.can_change_modifier(env, Parameter::Attack, change)
    }

    pub fn can_change_def_modifier(self, env: &Env, change: i32) -> i32 {
        self.can_change_modifier(env, Parameter::Defense, change)
    }

    pub fn can_change_spi_modifier(self, env: &Env, change: i32) -> i32 {
        self.can_change_modifier(env, Parameter::Spirit, change)
    }

    pub fn can_change_agi_modifier(self, env: &Env, change: i32) -> i32 {
        self.can_change_modifier(env, Parameter::Agility, change)
    }

    // Attacks

    /// `GetHitChance`: percent
    pub fn hit_chance(self, env: &Env, weapon: Weapon) -> i32 {
        match self {
            Battler::Actor(actor) => actor.hit_chance(env, weapon),
            Battler::Enemy(enemy) => enemy.hit_chance(env, weapon),
        }
    }

    /// `GetHitChanceModifierFromStates`: percent
    pub fn hit_chance_modifier_from_states(self, env: &Env) -> i32 {
        let modifiers = self.inflicted(env).map(|state| state.reduce_hit_ratio);
        modifiers.fold(100, i32::min)
    }

    /// `GetCriticalHitChance`: 1.0 is always.
    pub fn critical_hit_chance(self, env: &Env, weapon: Weapon) -> f32 {
        match self {
            Battler::Actor(actor) => actor.critical_hit_chance(env, weapon),
            Battler::Enemy(enemy) => enemy.critical_hit_chance(env),
        }
    }

    pub fn has_strong_defense(self, env: &Env) -> bool {
        match self {
            Battler::Actor(actor) => actor.data.super_guard,
            Battler::Enemy(enemy) => enemy.db(env).easyrpg_super_guard,
        }
    }

    pub fn has_preemptive_attack(self, env: &Env, weapon: Weapon) -> bool {
        match self {
            Battler::Actor(actor) => actor.weapon_items(env, weapon).any(|item| item.preemptive),
            Battler::Enemy(_) => false,
        }
    }

    pub fn number_of_attacks(self, env: &Env, weapon: Weapon) -> i32 {
        match self {
            Battler::Actor(actor) => actor.number_of_attacks(env, weapon),
            Battler::Enemy(_) => 1,
        }
    }

    pub fn has_attack_all(self, env: &Env, weapon: Weapon) -> bool {
        match self {
            Battler::Actor(actor) => actor.has_attack_all(env, weapon),
            Battler::Enemy(enemy) => enemy.db(env).easyrpg_attack_all,
        }
    }

    pub fn attack_ignores_evasion(self, env: &Env, weapon: Weapon) -> bool {
        match self {
            Battler::Actor(actor) => actor.attack_ignores_evasion(env, weapon),
            Battler::Enemy(enemy) => enemy.db(env).easyrpg_ignore_evasion,
        }
    }

    pub fn prevents_critical(self, env: &Env) -> bool {
        match self {
            Battler::Actor(actor) => actor.prevents_critical(env),
            Battler::Enemy(enemy) => enemy.db(env).easyrpg_prevent_critical,
        }
    }

    pub fn has_physical_evasion_up(self, env: &Env) -> bool {
        match self {
            Battler::Actor(actor) => actor.has_physical_evasion_up(env),
            Battler::Enemy(enemy) => enemy.db(env).easyrpg_raise_evasion,
        }
    }

    // Skills

    /// The part of `IsSkillUsable` that is about the battler: its weapons, SP, HP and states.
    /// The skill if nothing of that forbids it
    pub(super) fn can_use_skill(self, env: &'a Env, skill_id: i32) -> Option<&'a Skill> {
        let Some(skill) = lcf::element(&env.db.skills, skill_id) else {
            output::warning(format_args!("IsSkillUsable: Invalid skill ID {skill_id}"));
            return None;
        };
        if let Battler::Actor(actor) = self
            && !actor.has_weapons_for(env, skill)
        {
            return None;
        }
        if self.calculate_skill_cost(env, skill_id) > self.sp()
            || self.calculate_skill_hp_cost(env, skill_id) >= self.hp()
        {
            return None;
        }
        let is_forbidden = self.inflicted(env).any(|state| {
            (state.restrict_skill
                && skill.physical_rate >= state.restrict_skill_level
                && !skill.easyrpg_ignore_restrict_skill)
                || (state.restrict_magic
                    && skill.magical_rate >= state.restrict_magic_level
                    && !skill.easyrpg_ignore_restrict_magic)
        });
        (!is_forbidden).then_some(skill)
    }

    /// `IsSkillUsable` in a battle, where nothing outside of the battler matters. See
    /// [`actors::is_skill_usable`] for the menus.
    pub fn is_skill_usable(self, env: &Env, skill_id: i32) -> bool {
        self.can_use_skill(env, skill_id)
            .is_some_and(algo::is_skill_usable_in_battle)
    }

    /// `CalculateSkillCost`: 0 for a skill that does not exist
    pub fn calculate_skill_cost(self, env: &Env, skill_id: i32) -> i32 {
        let Some(skill) = lcf::element(&env.db.skills, skill_id) else {
            output::warning(format_args!(
                "CalculateSkillCost: Invalid skill ID {skill_id}"
            ));
            return 0;
        };
        let has_half_cost = match self {
            Battler::Actor(actor) => actor.has_half_sp_cost(env),
            Battler::Enemy(_) => false,
        };
        algo::calc_skill_cost(env, skill, self.max_sp(env), has_half_cost)
    }

    /// `CalculateSkillHpCost`
    pub fn calculate_skill_hp_cost(self, env: &Env, skill_id: i32) -> i32 {
        let Some(skill) = lcf::element(&env.db.skills, skill_id) else {
            output::warning(format_args!(
                "CalculateSkillHpCost: Invalid skill ID {skill_id}"
            ));
            return 0;
        };
        algo::calc_skill_hp_cost(env, skill, self.max_hp(env))
    }

    /// `CalculateWeaponSpCost`: of one attack
    pub fn calculate_weapon_sp_cost(self, env: &Env, weapon: Weapon) -> i32 {
        match self {
            Battler::Actor(actor) => actor.weapon_sp_cost(env, weapon),
            Battler::Enemy(_) => 0,
        }
    }

    // Being there

    pub fn is_dead(self) -> bool {
        self.hp() == 0
    }

    pub fn is_hidden(self) -> bool {
        self.data().hidden
    }

    /// `Exists`: not hidden, alive, and an actor is in the party. The caller tells the latter,
    /// because an actor does not know.
    pub fn exists(self, is_in_party: bool) -> bool {
        !self.is_hidden() && !self.is_dead() && is_in_party
    }

    /// `IsImmortal` never is true in the original.
    pub fn is_direction_flipped(self) -> bool {
        self.data().direction_flipped
    }

    /// `IsSpriteDirectionFlipped`. `fixed_facing` is that of the battler's sprite: 1 for always
    /// flipped, 2 for never, 0 for as the battler looks.
    pub fn is_sprite_direction_flipped(self, fixed_facing: i32) -> bool {
        match fixed_facing {
            1 => true,
            2 => false,
            _ => self.is_direction_flipped(),
        }
    }

    /// `GetOriginalPosition`
    pub fn original_position(self, env: &Env) -> (i32, i32) {
        match self {
            Battler::Actor(actor) => {
                { actor.db_actor(env) }.map_or((0, 0), |db| (db.battle_x, db.battle_y))
            }
            Battler::Enemy(enemy) => (enemy.member.x, enemy.member.y),
        }
    }

    /// `GetFlyingOffset`: up and down, in pixels
    pub fn flying_offset(self, env: &Env) -> i32 {
        match self {
            Battler::Actor(_) => 0,
            Battler::Enemy(enemy) => enemy.flying_offset(env),
        }
    }

    /// `GetDisplayX` and `GetDisplayY`: with the shaking of the battler and of the screen
    pub fn display_position(self, env: &Env, screen: &Screen) -> (i32, i32) {
        let (x, y) = self.data().position;
        (
            (env.menu_offset.0)
                .wrapping_add(x)
                .wrapping_add(screen.shake_offset_x())
                .wrapping_add(self.data().shake.position),
            (env.menu_offset.1)
                .wrapping_add(y)
                .wrapping_add(self.flying_offset(env))
                .wrapping_add(screen.shake_offset_y()),
        )
    }

    /// `GetBattleAnimationId`: of the figure in battles of 2003, 0 for a picture
    pub fn battle_animation_id(self, env: &Env) -> i32 {
        match self {
            Battler::Actor(actor) => actor.battle_animation_id(env),
            Battler::Enemy(_) => 0,
        }
    }
}

/// Whether the battler is in its party: `IsInParty`
pub fn is_in_party(game: &Game, id: BattlerId) -> bool {
    match id {
        BattlerId::Actor(id) => game.party.is_actor_in_party(id),
        BattlerId::Enemy(_) => true,
    }
}

/// `Exists`
pub fn exists(game: &Game, id: BattlerId) -> bool {
    game.battler(id).exists(is_in_party(game, id))
}

/// `GetPartyIndex`: -1 for an actor that is not in the party
pub fn party_index(game: &Game, id: BattlerId) -> i32 {
    match id {
        BattlerId::Actor(id) => {
            let index = game.party.actor_ids().position(|other| other == id);
            index.map_or(-1, |index| index as i32)
        }
        BattlerId::Enemy(index) => index as i32,
    }
}

impl<'a> BattlerMut<'a> {
    /// See [`Battler::of`].
    pub fn of(actors: &'a mut Actors, battle: &'a mut Battle, id: BattlerId) -> Self {
        match id {
            BattlerId::Actor(id) => BattlerMut::Actor(actors.get_mut(id).unwrap()),
            BattlerId::Enemy(index) => BattlerMut::Enemy(&mut battle.enemies[index]),
        }
    }

    /// The same to ask
    pub fn get(&self) -> Battler<'_> {
        match self {
            BattlerMut::Actor(actor) => Battler::Actor(actor),
            BattlerMut::Enemy(enemy) => Battler::Enemy(enemy),
        }
    }

    pub fn data(&mut self) -> &mut BattlerData {
        match self {
            BattlerMut::Actor(actor) => &mut actor.battle,
            BattlerMut::Enemy(enemy) => &mut enemy.battle,
        }
    }

    /// `GetStates`
    fn states(&mut self) -> &mut Vec<i16> {
        match self {
            BattlerMut::Actor(actor) => &mut actor.data.status,
            BattlerMut::Enemy(enemy) => &mut enemy.states,
        }
    }

    /// Returns the new value.
    pub fn set_hp(&mut self, env: &Env, hp: i32) -> i32 {
        let hp = clamp(hp, 0, self.get().max_hp(env));
        match self {
            BattlerMut::Actor(actor) => actor.data.current_hp = hp,
            BattlerMut::Enemy(enemy) => enemy.hp = hp,
        }
        hp
    }

    pub fn set_sp(&mut self, env: &Env, sp: i32) -> i32 {
        let sp = clamp(sp, 0, self.get().max_sp(env));
        match self {
            BattlerMut::Actor(actor) => actor.data.current_sp = sp,
            BattlerMut::Enemy(enemy) => enemy.sp = sp,
        }
        sp
    }

    /// `ChangeHp`: the change that was possible. `lethal` allows 0. The dead stay dead.
    pub fn change_hp(&mut self, env: &Env, change: i32, lethal: bool) -> i32 {
        if self.get().is_dead() {
            return 0;
        }
        let old = self.get().hp();
        let mut new = old.wrapping_add(change);
        if !lethal {
            new = new.max(1);
        }
        let new = self.set_hp(env, new);
        if new <= 0 {
            self.add_state(env, State::DEATH_ID, true);
        }
        new.wrapping_sub(old)
    }

    /// `Kill`
    pub fn kill(&mut self, env: &Env) {
        self.change_hp(env, self.get().hp().wrapping_neg(), true);
    }

    /// `ChangeSp`: the change that was possible
    pub fn change_sp(&mut self, env: &Env, change: i32) -> i32 {
        let old = self.get().sp();
        self.set_sp(env, old.wrapping_add(change)).wrapping_sub(old)
    }

    /// `ChangeAtkModifier`: the change that was possible
    pub fn change_atk_modifier(&mut self, env: &Env, change: i32) -> i32 {
        let change = self.get().can_change_atk_modifier(env, change);
        let modifier = &mut self.data().atk_modifier;
        *modifier = modifier.wrapping_add(change);
        change
    }

    pub fn change_def_modifier(&mut self, env: &Env, change: i32) -> i32 {
        let change = self.get().can_change_def_modifier(env, change);
        let modifier = &mut self.data().def_modifier;
        *modifier = modifier.wrapping_add(change);
        change
    }

    pub fn change_spi_modifier(&mut self, env: &Env, change: i32) -> i32 {
        let change = self.get().can_change_spi_modifier(env, change);
        let modifier = &mut self.data().spi_modifier;
        *modifier = modifier.wrapping_add(change);
        change
    }

    pub fn change_agi_modifier(&mut self, env: &Env, change: i32) -> i32 {
        let change = self.get().can_change_agi_modifier(env, change);
        let modifier = &mut self.data().agi_modifier;
        *modifier = modifier.wrapping_add(change);
        change
    }

    /// `ShiftAttributeRate`: returns the shift that was possible.
    pub fn shift_attribute_rate(&mut self, env: &Env, attribute_id: i32, shift: i32) -> i32 {
        let shift = (self.get()).can_shift_attribute_rate(env, attribute_id, shift);
        if shift != 0 {
            // Only attributes of the database can be shifted
            let count = attribute_id as usize;
            let shifts = &mut self.data().attribute_shift;
            if count > shifts.len() {
                shifts.resize(count, 0);
            }
            shifts[count - 1] += shift;
        }
        shift
    }

    /// `AddState`: false if the state is not there afterwards. In a battle it can stop what the
    /// battler was going to do.
    pub fn add_state(&mut self, env: &Env, state_id: i32, allow_battle_states: bool) -> bool {
        let permanent = self.get().permanent_states(env);
        if !state::add(
            env,
            state_id,
            self.states(),
            &permanent,
            allow_battle_states,
        ) {
            return false;
        }
        if state_id == State::DEATH_ID {
            self.set_hp(env, 0);
            let data = self.data();
            data.set_atb_gauge(0);
            data.atk_modifier = 0;
            data.def_modifier = 0;
            data.spi_modifier = 0;
            data.agi_modifier = 0;
            data.defending = false;
            data.charged = false;
            data.attribute_shift.clear();
        }
        if !env.is_battle_running {
            return true;
        }
        if self.get().significant_restriction(env) != State::RESTRICTION_NORMAL {
            let data = self.data();
            data.defending = false;
            data.charged = false;
            data.drop_action();
        }
        // The skill of an item needs nothing from the battler
        if let Some(&Kind::Skill {
            skill_id,
            item_id: None,
            ..
        }) = self.data().algorithm.as_ref().map(|action| &action.kind)
            && !self.get().is_skill_usable(env, skill_id)
        {
            let data = self.data();
            data.charged = false;
            data.drop_action();
        }
        if env.is_patch_maniac() {
            self.data().new_states.push(state_id);
        }
        true
    }

    /// `RemoveStates`: who loses the state of death comes back with 1 HP. Who can do something
    /// else than before has to choose again.
    fn remove_states(&mut self, env: &Env, remove: impl FnOnce(&mut [i16]) -> bool) -> bool {
        let old_restriction = self.get().significant_restriction(env);
        let was_dead = self.get().has_state(State::DEATH_ID);
        if !remove(self.states()) {
            return false;
        }
        if was_dead != self.get().has_state(State::DEATH_ID) {
            self.set_hp(env, 1);
        }
        if self.get().significant_restriction(env) != old_restriction {
            self.data().drop_action();
        }
        true
    }

    /// `RemoveState(state_id, always_remove_battle_states)`: the latter also takes one that ends
    /// with a battle from somebody whose equipment gives it.
    pub fn remove_state(&mut self, env: &Env, state_id: i32, always_remove: bool) -> bool {
        let ends = lcf::element(&env.db.states, state_id)
            .is_some_and(|state| state.r#type == State::PERSISTENCE_ENDS);
        let permanent = if always_remove && ends {
            PermanentStates::new()
        } else {
            self.get().permanent_states(env)
        };
        self.remove_states(env, |states| {
            state::remove(env, state_id, states, &permanent)
        })
    }

    /// `RemoveBattleStates`: those that end with a battle or by themselves
    pub fn remove_battle_states(&mut self, env: &Env) {
        let permanent = self.get().permanent_states(env);
        self.remove_states(env, |states| {
            state::remove_all_battle(env, states, &permanent)
        });
    }

    pub fn remove_all_states(&mut self, env: &Env) {
        let permanent = self.get().permanent_states(env);
        self.remove_states(env, |states| state::remove_all(env, states, &permanent));
    }

    /// `ApplyConditions`: poison and the like. Returns the change of the HP that the states
    /// want, not the possible one.
    pub fn apply_conditions(&mut self, env: &Env) -> i32 {
        let change = |kind: i32, points: i32, percent: i32, max: i32| {
            let points = points.wrapping_add(max.wrapping_mul(percent) / 100);
            match kind {
                State::CHANGE_TYPE_LOSE => points.wrapping_neg().min(0),
                State::CHANGE_TYPE_GAIN => points.max(0),
                _ => 0,
            }
        };
        let mut sum = 0i32;
        for state_id in self.get().inflicted_states() {
            let Some(state) = lcf::element(&env.db.states, state_id) else {
                continue;
            };
            let (hp, hp_percent) = (state.hp_change_val, state.hp_change_max);
            let (sp, sp_percent) = (state.sp_change_val, state.sp_change_max);
            let (max_hp, max_sp) = (self.get().max_hp(env), self.get().max_sp(env));
            let hp = change(state.hp_change_type, hp, hp_percent, max_hp);
            let sp = change(state.sp_change_type, sp, sp_percent, max_sp);
            self.change_hp(env, hp, false);
            self.change_sp(env, sp);
            sum = sum.wrapping_add(hp);
        }
        sum
    }

    /// `ResetBattle`: before and after a battle. Takes a random number for the frame counter.
    /// The pictures are gone with those of the battle.
    pub fn reset_battle(&mut self, rand: &mut Rand) {
        // RPG_RT keeps the gauge for the next battle. The rest is not reset in the original
        let data = self.data();
        *data = BattlerData {
            atb_gauge: data.atb_gauge,
            position: data.position,
            battle_order: data.battle_order,
            shake: data.shake,
            flash: data.flash,
            frame_counter: rand.number(0, 63),
            ..Default::default()
        };
        if let BattlerMut::Enemy(enemy) = self {
            enemy.blink_timer = 0;
            enemy.death_timer = 0;
            enemy.explode_timer = 0;
        }
    }

    /// The part of `UseItem` for medicine
    fn use_medicine(&mut self, env: &Env, item: &Item) -> bool {
        let of_max =
            |rate: i32, max: i32, points: i32| (rate.wrapping_mul(max) / 100).wrapping_add(points);
        let hp = of_max(
            item.recover_hp_rate,
            self.get().max_hp(env),
            item.recover_hp,
        );
        let sp = of_max(
            item.recover_sp_rate,
            self.get().max_sp(env),
            item.recover_sp,
        );
        let revives = item.state_set.first() == Some(&true);
        if self.get().is_dead() {
            if !revives {
                return false;
            }
        } else if item.ko_only {
            return false;
        }

        let mut was_used = false;
        let mut revived = 0;
        let state_ids = (1..=env.db.states.len() as i32).zip(&item.state_set);
        for (state_id, _) in state_ids.filter(|(_, set)| **set) {
            let has_state = self.get().has_state(state_id);
            was_used |= has_state;
            if state_id == State::DEATH_ID && has_state {
                revived = 1;
            }
            self.remove_state(env, state_id, false);
        }
        if hp > 0 && !self.get().has_full_hp(env) {
            self.change_hp(env, hp - revived, false);
            was_used = true;
        }
        if sp > 0 && !self.get().has_full_sp(env) {
            self.change_sp(env, sp);
            was_used = true;
        }
        was_used
    }

    /// The part of `UseSkill` for normal skills: they only heal here. `effect` is what the
    /// formula gives.
    fn heal_with_skill(&mut self, env: &Env, skill: &Skill, effect: i32) -> bool {
        // Negative attributes do damage, which cannot kill
        let is_damage = effect < 0;
        let effect = effect.wrapping_abs();

        let mut was_used = false;
        let mut revived = 0;
        let mut cures_hp_percentage = false;
        let state_ids = (1..=env.db.states.len() as i32).zip(&skill.state_effects);
        for (state_id, _) in state_ids.filter(|(_, set)| **set) {
            if skill.reverse_state_effect {
                was_used |= !self.get().has_state(state_id);
                self.add_state(env, state_id, true);
                continue;
            }
            if state_id == State::DEATH_ID && self.get().is_dead() {
                revived = 1;
            }
            was_used |= self.get().has_state(state_id);
            self.remove_state(env, state_id, false);
            // Who is revived by a skill without HP gets a share of them
            if state_id == State::DEATH_ID && !skill.affect_hp && revived > 0 {
                cures_hp_percentage = true;
            }
        }
        if effect <= 0 {
            return was_used;
        }
        if !is_damage {
            if skill.affect_hp && !self.get().has_full_hp(env) && !self.get().is_dead() {
                was_used = true;
                self.change_hp(env, effect - revived, false);
            } else if cures_hp_percentage {
                was_used = true;
                let points = self.get().max_hp(env).wrapping_mul(effect) / 100;
                self.change_hp(env, points - revived, false);
            }
            if skill.affect_sp && !self.get().has_full_sp(env) && !self.get().is_dead() {
                was_used = true;
                self.change_sp(env, effect);
            }
        } else {
            if skill.affect_hp && !self.get().is_dead() {
                was_used = true;
                self.change_hp(env, -effect, false);
            }
            if skill.affect_sp && !self.get().is_dead() {
                was_used = true;
                self.change_sp(env, -effect);
            }
        }
        was_used
    }
}

/// `BattleStateHeal`: the states that end by themselves in this turn. Takes random numbers.
pub fn battle_state_heal(game: &mut Game, id: BattlerId) -> Vec<i32> {
    let Game {
        actors,
        battle,
        env,
        rand,
        ..
    } = game;
    let mut battler = BattlerMut::of(actors, battle, id);
    let mut healed = Vec::new();
    for (state_id, state) in (1..).zip(&env.db.states) {
        // One state can end another one
        let Some(turns) = lcf::element(battler.get().states(), state_id).filter(|t| **t > 0) else {
            continue;
        };
        if i32::from(*turns) > state.hold_turn
            && rand.chance_of(state.auto_release_prob, 100)
            && battler.remove_state(env, state_id, false)
        {
            healed.push(state_id);
        } else if let Some(turns) = battler.states().get_mut(state_id as usize - 1) {
            *turns = turns.wrapping_add(1);
        }
    }
    healed
}

/// `UpdateBattle`: shaking, flashing and the counters, once in each frame of a battle. Also the
/// pictures of an actor
pub fn update_battle(game: &mut Game, id: BattlerId) {
    if let BattlerId::Enemy(index) = id {
        let enemy = &mut game.battle.enemies[index];
        for timer in [
            &mut enemy.blink_timer,
            &mut enemy.death_timer,
            &mut enemy.explode_timer,
        ] {
            if *timer > 0 {
                *timer -= 1;
            }
        }
    }
    let data = game.battler_data_mut(id);
    let shake = &mut data.shake;
    let (strength, speed) = (shake.strength, shake.speed);
    shake::update(
        &mut shake.position,
        &mut shake.time_left,
        strength,
        speed,
        false,
    );
    flash::update(&mut data.flash.current_level, &mut data.flash.time_left);
    data.frame_counter = data.frame_counter.wrapping_add(1);

    let BattlerId::Actor(actor_id) = id else {
        return;
    };
    if sprite_actor::sprite(game, actor_id).is_some() {
        sprite_actor::update(game, actor_id);
    }
    // Taken out for the update, which looks at the whole game
    let weapons = game.view.battle.as_mut().map(|view| &mut view.weapons);
    if let Some(mut weapon) = weapons.and_then(|weapons| weapons.remove(&actor_id)) {
        weapon.update(game);
        if let Some(view) = &mut game.view.battle {
            view.weapons.insert(actor_id, weapon);
        }
    }
}

/// `UseItem`: what the item does to one battler. `source` is who invokes the skill of the item.
/// False if it did nothing. Only for the items that a menu can use
pub fn use_item(game: &mut Game, id: BattlerId, item_id: i32, source: BattlerId) -> bool {
    let db = game.env.db.clone();
    let Some(item) = lcf::element(&db.items, item_id) else {
        match id {
            BattlerId::Actor(_) => {
                output::warning(format_args!("UseItem: Can't use invalid item {item_id}"));
            }
            BattlerId::Enemy(_) => output::warning(format_args!(
                "UseItem: Can't use item with invalid ID {item_id}"
            )),
        }
        return false;
    };
    if let BattlerId::Actor(actor_id) = id
        && let Some(was_used) = actors::use_permanent_item(game, actor_id, item)
    {
        return was_used;
    }
    match item.r#type {
        Item::TYPE_MEDICINE => {
            let (mut battler, env) = game.battler_mut(id);
            return battler.use_medicine(env, item);
        }
        Item::TYPE_SWITCH => return true,
        Item::TYPE_SPECIAL => {}
        Item::TYPE_WEAPON..=Item::TYPE_ACCESSORY if item.use_skill => {}
        _ => return false,
    }
    let Some(skill) = lcf::element(&db.skills, item.skill_id) else {
        output::warning(format_args!(
            "UseItem: Can't use item {} skill with invalid ID {}",
            item.id, item.skill_id
        ));
        return false;
    };
    use_skill(game, id, skill, source)
}

/// `UseSkill`: what a skill does to one battler outside of the actions of a battle. It pays
/// nothing, see [`party::use_skill`](super::party::use_skill). False if it did nothing.
pub fn use_skill(game: &mut Game, id: BattlerId, skill: &Skill, source: BattlerId) -> bool {
    if algo::is_normal_or_subskill(skill) {
        let for_party = [Skill::SCOPE_ALLY, Skill::SCOPE_PARTY, Skill::SCOPE_SELF];
        if !for_party.contains(&skill.scope) {
            return false;
        }
        let Game {
            actors,
            battle,
            env,
            rand,
            ..
        } = game;
        let source = Battler::of(actors, battle, source);
        let target = Battler::of(actors, battle, id);
        let effect = algo::calc_skill_effect(env, rand, source, target, skill);
        return BattlerMut::of(actors, battle, id).heal_with_skill(env, skill, effect);
    }
    match skill.r#type {
        Skill::TYPE_TELEPORT | Skill::TYPE_ESCAPE => {
            system::se_play(game, &skill.sound_effect, false);
            true
        }
        Skill::TYPE_SWITCH => {
            system::se_play(game, &skill.sound_effect, false);
            game.switches.set(skill.switch_id, true);
            true
        }
        _ => false,
    }
}
