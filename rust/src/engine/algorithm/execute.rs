//! `Execute` and `vExecute`: what an action does to its target. This only calculates and takes
//! the random numbers; their order decides everything after them.

use super::{Algorithm, Effect, Kind, Normal, StateChange, StateEffect, weapons};
use crate::engine::algo::{self, Blow};
use crate::engine::battler::{Battler, BattlerId};
use crate::engine::env::Env;
use crate::engine::game::Game;
use crate::engine::rand::Rand;
use crate::engine::state::{self, PermanentStates};
use crate::lcf::{self, Item, Skill, State};

/// `MaxDamageValue`
fn max_damage_value(env: &Env) -> i32 {
    let in_database = env.db.system.easyrpg_max_damage;
    match env.constants.max_damage_value.unwrap_or(in_database) {
        -1 if env.is_rpg2k() => 999,
        -1 => 9_999,
        value => value,
    }
}

/// `Utils::Clamp`. Limits from data can be the wrong way around.
fn clamp(value: i32, min: i32, max: i32) -> i32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

fn limit_damage(env: &Env, damage: i32) -> i32 {
    let max = max_damage_value(env);
    clamp(damage, max.wrapping_neg(), max)
}

/// The states of the target while the action goes through its own: what it has done to them so
/// far matters for the next one.
struct TargetStates<'a> {
    env: &'a Env,
    target: Battler<'a>,
    states: Vec<i16>,
    permanent: PermanentStates,
}

impl<'a> TargetStates<'a> {
    fn new(env: &'a Env, target: Battler<'a>) -> Self {
        Self {
            env,
            target,
            states: target.states().to_vec(),
            // `GetPermanentStates`: only actors wear something.
            permanent: match target {
                Battler::Actor(actor) => actor.permanent_states(env),
                Battler::Enemy(_) => PermanentStates::new(),
            },
        }
    }

    fn has(&self, state_id: i32) -> bool {
        lcf::element(&self.states, state_id).is_some_and(|turns| *turns > 0)
    }

    fn add(&mut self, state_id: i32) -> bool {
        state::add(self.env, state_id, &mut self.states, &self.permanent, true)
    }

    fn remove(&mut self, state_id: i32) -> bool {
        state::remove(self.env, state_id, &mut self.states, &self.permanent)
    }

    /// A blow inflicts a state in `chance` percent, less if the target resists it. Unlike skills
    /// it does not try that again with a state that is there.
    fn inflict_by_blow(
        &mut self,
        rand: &mut Rand,
        effect: &mut Effect,
        state_id: i32,
        chance: i32,
    ) {
        let resisted = self.target.state_probability(self.env, state_id);
        if rand.percent_chance(chance.wrapping_mul(resisted) / 100)
            && !self.has(state_id)
            && self.add(state_id)
        {
            effect.add_state(self.target, state_id, StateChange::Inflicted);
        }
    }

    /// `easyrpg_state_set`: states by an attack without a weapon
    fn inflict_by_hands(
        &mut self,
        rand: &mut Rand,
        effect: &mut Effect,
        states: &[bool],
        chance: i32,
    ) {
        for (state_id, inflicts) in (1..).zip(states) {
            if *inflicts && chance > 0 {
                self.inflict_by_blow(rand, effect, state_id, chance);
            }
        }
    }

    /// `BattlePhysicalStateHeal`: states that end by a blow
    fn heal_by_blow(&mut self, rand: &mut Rand, effect: &mut Effect, physical_rate: i32) {
        if physical_rate <= 0 {
            return;
        }
        for state_id in 1..=self.states.len() as i32 {
            if !self.has(state_id) {
                continue;
            }
            let chance = match lcf::element(&self.env.db.states, state_id) {
                Some(state) if state.release_by_damage > 0 => {
                    state.release_by_damage.wrapping_mul(physical_rate) / 100
                }
                _ => continue,
            };
            if rand.chance_of(chance, 100) && self.remove(state_id) {
                effect.add_state(self.target, state_id, StateChange::HealedByAttack);
            }
        }
    }
}

impl Effect {
    /// `AddAffectedState`
    pub(super) fn add_state(&mut self, target: Battler, state_id: i32, change: StateChange) {
        let is_healed = matches!(change, StateChange::Healed | StateChange::HealedByAttack);
        if state_id == State::DEATH_ID && is_healed && target.is_dead() {
            self.revived = true;
        }
        self.states.push(StateEffect { state_id, change });
    }
}

impl Algorithm {
    /// `Execute`: calculates `effect` for the target. True if it succeeds.
    pub fn execute(&mut self, game: &mut Game) -> bool {
        self.effect = self.calculate(game);
        self.effect.success
    }

    /// `vExecute`
    fn calculate(&self, game: &mut Game) -> Effect {
        let db = game.env.db.clone();
        // What turns a switch on needs no target.
        let switch_id = match self.kind {
            Kind::Skill { skill_id, .. } => lcf::element(&db.skills, skill_id)
                .filter(|skill| skill.r#type == Skill::TYPE_SWITCH)
                .map(|skill| skill.switch_id),
            Kind::Item { item_id } => lcf::element(&db.items, item_id)
                .filter(|item| item.r#type == Item::TYPE_SWITCH)
                .map(|item| item.switch_id),
            _ => None,
        };
        if let Some(switch_id) = switch_id {
            return Effect {
                switch_id,
                ..Effect::succeeds()
            };
        }

        // The original crashes without a target.
        let Some(target) = self.target() else {
            return Effect::default();
        };
        match self.kind {
            Kind::Normal(normal) => self.strike(game, target, normal),
            Kind::Skill {
                skill_id,
                treat_enemies_as_if_in_front_row: row_bug,
                ..
            } => match lcf::element(&db.skills, skill_id) {
                Some(skill) => self.use_skill(game, target, skill, row_bug),
                None => Effect::default(),
            },
            Kind::Item { item_id } => match lcf::element(&db.items, item_id) {
                Some(item) if item.r#type == Item::TYPE_MEDICINE => {
                    take_medicine(&game.env, game.battler(target), item)
                }
                _ => Effect::default(),
            },
            Kind::SelfDestruct => self.explode(game, target),
            _ => Effect::succeeds(),
        }
    }

    /// `Normal::vExecute`
    fn strike(&self, game: &mut Game, target: BattlerId, normal: Normal) -> Effect {
        let Game {
            env,
            rand,
            actors,
            battle,
            ..
        } = game;
        let env = &*env;
        let (source, target) = (
            Battler::of(actors, battle, self.source),
            Battler::of(actors, battle, target),
        );
        let weapon = self.weapon();
        let cond = battle.condition;
        let mut effect = Effect::default();

        let to_hit = algo::calc_normal_attack_to_hit(env, source, target, weapon, cond, true);
        let critical = algo::calc_critical_hit_chance(env, source, target, weapon, -1);
        if !rand.percent_chance(to_hit) {
            return effect;
        }
        effect.success = true;
        effect.critical_hit = rand.percent_chance(critical);

        let blow = Blow {
            weapon,
            is_critical_hit: effect.critical_hit,
            is_charged: normal.charged_attack,
        };
        let row_bug = normal.treat_enemies_as_if_in_front_row;
        let damage = algo::calc_normal_attack_effect(
            env,
            Some(&mut *rand),
            source,
            target,
            blow,
            cond,
            row_bug,
        );
        let damage = algo::adjust_damage_for_defend(env, damage, target);
        let change = limit_damage(env, damage).wrapping_neg();
        effect.hp.set(change);
        // The states of a dead one do not change any more.
        if target.hp().wrapping_add(change) <= 0 {
            return effect;
        }

        let mut states = TargetStates::new(env, target);
        states.heal_by_blow(rand, &mut effect, 100);
        match source {
            Battler::Actor(actor) => {
                let weapons = weapons(env, actor, weapon);
                if weapons[0].is_some() {
                    states_by_weapons(rand, &mut effect, &mut states, weapons);
                } else if let Some(data) = lcf::element(&env.db.actors, actor.data.id) {
                    let set = &data.easyrpg_unarmed_state_set;
                    let chance = data.easyrpg_unarmed_state_chance;
                    states.inflict_by_hands(rand, &mut effect, set, chance);
                }
            }
            Battler::Enemy(enemy) => {
                if let Some(data) = lcf::element(&env.db.enemies, enemy.enemy_id) {
                    let set = &data.easyrpg_state_set;
                    states.inflict_by_hands(rand, &mut effect, set, data.easyrpg_state_chance);
                }
            }
        }
        effect
    }

    /// `Skill::vExecute` of a skill that is no switch
    fn use_skill(
        &self,
        game: &mut Game,
        target_id: BattlerId,
        skill: &Skill,
        row_bug: bool,
    ) -> Effect {
        if !algo::is_normal_or_subskill(skill) {
            // A weapon can call a teleport. Nothing happens.
            return Effect::succeeds();
        }
        let Game {
            env,
            rand,
            actors,
            battle,
            ..
        } = game;
        let env = &*env;
        let (source, target) = (
            Battler::of(actors, battle, self.source),
            Battler::of(actors, battle, target_id),
        );
        let is_self = self.source == target_id;
        let positive = !algo::skill_targets_enemies(skill);
        let mut effect = Effect {
            positive,
            ..Default::default()
        };

        let cond = battle.condition;
        let to_hit = algo::calc_skill_to_hit(env, source, target, skill, cond, true);
        let weapon = crate::engine::battler::Weapon::All;
        let fixed_chance = skill.easyrpg_critical_hit_chance;
        let critical = algo::calc_critical_hit_chance(env, source, target, weapon, fixed_chance);
        effect.critical_hit = rand.percent_chance(critical);

        let value = algo::calc_skill_effect_in_battle(
            env,
            Some(&mut *rand),
            source,
            target,
            skill,
            effect.critical_hit,
            cond,
            row_bug,
        );
        let mut value = limit_damage(env, value);
        if !positive {
            value = value.wrapping_neg();
        }

        let is_dead = target.is_dead();
        let cures_death = skill.state_effects.first() == Some(&true);
        if is_dead && !(positive && cures_death) {
            return effect;
        }
        let absorbs = skill.absorb_damage && !positive;
        let mut states = TargetStates::new(env, target);

        if skill.affect_hp && rand.percent_chance(to_hit) {
            // The skill has already taken what it costs from the source.
            let cost = if is_self {
                source.calculate_skill_hp_cost(env, skill.id)
            } else {
                0
            };
            let hp = target.hp().wrapping_sub(cost);
            if positive {
                // Negative healing does not kill.
                let change = value.max(hp.wrapping_sub(1).wrapping_neg());
                if change != 0 {
                    effect.hp.set(change);
                    effect.success = true;
                }
            } else {
                let change = algo::adjust_damage_for_defend(env, value, target);
                if absorbs {
                    let change = change.max(hp.wrapping_neg());
                    if change != 0 {
                        effect.hp.set(change);
                        effect.hp.is_absorbed = true;
                        effect.success = true;
                    }
                } else {
                    effect.hp.set(change);
                    if hp.wrapping_add(change) > 0 {
                        let rate = skill.physical_rate.wrapping_mul(10);
                        states.heal_by_blow(rand, &mut effect, rate);
                    }
                    // Also without any damage
                    effect.success = true;
                }
            }
        }
        // Nothing else happens to somebody who dies.
        if !is_dead && target.hp().wrapping_add(effect.hp.value) <= 0 {
            return effect;
        }

        if skill.affect_sp && rand.percent_chance(to_hit) {
            let cost = if is_self {
                source.calculate_skill_cost(env, skill.id)
            } else {
                0
            };
            let max_sp = target.max_sp(env);
            let sp = target.sp().wrapping_sub(cost);
            let change = if absorbs {
                value.max(sp.wrapping_neg())
            } else {
                clamp(sp.wrapping_add(value), 0, max_sp).wrapping_sub(sp)
            };
            if change != 0 {
                effect.sp.set(change);
                effect.sp.is_absorbed = absorbs;
                effect.success = true;
            }
        }
        if !positive && !effect.success && (skill.affect_hp || skill.affect_sp) {
            return effect;
        }

        let parameters = [
            (skill.affect_attack, &mut effect.atk),
            (skill.affect_defense, &mut effect.def),
            (skill.affect_spirit, &mut effect.spi),
            (skill.affect_agility, &mut effect.agi),
        ];
        for (index, (is_affected, change)) in parameters.into_iter().enumerate() {
            if !is_affected || !rand.percent_chance(to_hit) {
                continue;
            }
            let possible = match index {
                0 => target.can_change_atk_modifier(env, value),
                1 => target.can_change_def_modifier(env, value),
                2 => target.can_change_spi_modifier(env, value),
                _ => target.can_change_agi_modifier(env, value),
            };
            if possible != 0 {
                change.set(possible);
                change.is_absorbed = absorbs && skill.easyrpg_enable_stat_absorbing;
                effect.success = true;
            }
        }

        let heals = positive != (env.is_rpg2k3() && skill.reverse_state_effect);
        let kills = change_states(rand, &mut effect, &mut states, skill, heals, to_hit);

        if effect.revived && value > 0 {
            // Without HP among the effects the value is a percentage.
            effect.hp.set(if skill.affect_hp {
                value
            } else {
                target.max_hp(env).wrapping_mul(value) / 100
            });
        }
        // Death can come with other states, but not with attributes.
        if kills {
            effect.success = true;
            return effect;
        }

        let shift = if positive { 1 } else { -1 };
        if skill.affect_attr_defence && (positive || !target.is_immune_to_attribute_downshifts(env))
        {
            let to_hit = match skill.easyrpg_attribute_hit {
                -1 => to_hit,
                to_hit => to_hit,
            };
            for (id, is_affected) in (1..).zip(&skill.attribute_effects) {
                if *is_affected
                    && target.can_shift_attribute_rate(env, id, shift) != 0
                    && rand.percent_chance(to_hit)
                {
                    effect.attributes.push((id, shift));
                    effect.success = true;
                }
            }
        }
        effect
    }

    /// `SelfDestruct::vExecute`
    fn explode(&self, game: &mut Game, target: BattlerId) -> Effect {
        let Game {
            env,
            rand,
            actors,
            battle,
            ..
        } = game;
        let env = &*env;
        let (source, target) = (
            Battler::of(actors, battle, self.source),
            Battler::of(actors, battle, target),
        );
        let damage = algo::calc_self_destruct_effect(env, Some(&mut *rand), source, target);
        let damage = algo::adjust_damage_for_defend(env, damage, target);
        let change = limit_damage(env, damage).wrapping_neg();
        let mut effect = Effect::succeeds();
        effect.hp.set(change);
        if target.hp().wrapping_add(change) > 0 {
            TargetStates::new(env, target).heal_by_blow(rand, &mut effect, 100);
        }
        effect
    }
}

/// The states of one or two weapons. If one heals a state and the other inflicts it, both
/// happen in the order of the weapons; if both do the same, the larger chance counts.
fn states_by_weapons(
    rand: &mut Rand,
    effect: &mut Effect,
    states: &mut TargetStates,
    weapons: [Option<&Item>; 2],
) {
    let weapons = weapons.iter().flatten();
    let is_healing = |weapon: &Item| states.env.is_rpg2k3() && weapon.reverse_state_effect;
    let num_states = weapons.clone().map(|weapon| weapon.state_set.len()).max();
    for index in 0..num_states.unwrap_or(0) {
        let state_id = index as i32 + 1;
        let (mut heal, mut inflict) = (0, 0);
        for weapon in weapons.clone() {
            if weapon.state_set.get(index) == Some(&true) {
                let chance = if is_healing(weapon) {
                    &mut heal
                } else {
                    &mut inflict
                };
                *chance = weapon.state_chance.max(*chance);
            }
        }
        for weapon in weapons.clone() {
            if is_healing(weapon) {
                if heal > 0 && rand.percent_chance(heal) && states.remove(state_id) {
                    effect.add_state(states.target, state_id, StateChange::Healed);
                }
                heal = 0;
            } else if inflict > 0 {
                states.inflict_by_blow(rand, effect, state_id, inflict);
                inflict = 0;
            }
        }
    }
}

/// The states of a skill. True if one of them is death.
fn change_states(
    rand: &mut Rand,
    effect: &mut Effect,
    states: &mut TargetStates,
    skill: &Skill,
    heals: bool,
    to_hit: i32,
) -> bool {
    let to_hit = match skill.easyrpg_state_hit {
        -1 => to_hit,
        to_hit => to_hit,
    };
    let (env, target) = (states.env, states.target);
    let mut kills = false;
    for (state_id, is_affected) in (1..).zip(&skill.state_effects) {
        if !*is_affected {
            continue;
        }
        let has_state = states.has(state_id);
        if !heals && has_state {
            effect.success = true;
            effect.add_state(target, state_id, StateChange::AlreadyInflicted);
            continue;
        }
        if !rand.percent_chance(to_hit) {
            continue;
        }
        if heals {
            if has_state {
                // Also if the state cannot be removed
                effect.success = true;
                if states.remove(state_id) {
                    effect.add_state(target, state_id, StateChange::Healed);
                }
            }
        } else if rand.percent_chance(target.state_probability(env, state_id))
            && states.add(state_id)
        {
            effect.success = true;
            effect.add_state(target, state_id, StateChange::Inflicted);
            kills |= state_id == State::DEATH_ID;
        }
    }
    kills
}

/// `Item::vExecute` of a medicine, which always succeeds
fn take_medicine(env: &Env, target: Battler, item: &Item) -> Effect {
    let mut effect = Effect {
        positive: true,
        ..Effect::succeeds()
    };
    if let Battler::Actor(actor) = target
        && !actor.is_item_usable(env, item.id)
    {
        return effect;
    }
    if item.ko_only && !target.is_dead() {
        return effect;
    }

    let mut states = TargetStates::new(env, target);
    for (state_id, is_healed) in (1..).zip(&item.state_set) {
        if *is_healed && states.remove(state_id) {
            effect.add_state(target, state_id, StateChange::Healed);
        }
    }
    let recovers =
        |rate: i32, max: i32, points| (rate.wrapping_mul(max) / 100).wrapping_add(points);
    if (item.recover_hp != 0 || item.recover_hp_rate != 0) && (!target.is_dead() || effect.revived)
    {
        let max = target.max_hp(env);
        effect
            .hp
            .set(recovers(item.recover_hp_rate, max, item.recover_hp));
    }
    if item.recover_sp != 0 || item.recover_sp_rate != 0 {
        let max = target.max_sp(env);
        effect
            .sp
            .set(recovers(item.recover_sp_rate, max, item.recover_sp));
    }
    effect
}
