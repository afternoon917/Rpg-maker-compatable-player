//! Formulas and questions about skills: `src/algo.cpp` and `src/attribute.cpp`.

use super::battler::{Battler, Weapon};
use super::env::Env;
use super::game::Game;
use super::rand::Rand;
use super::{output, runtime_patches};
use crate::lcf::{self, Attribute, Item, SaveActor, Skill, State, System};

/// A normal skill or one of the skills that 2003 lets a game name itself
pub fn is_normal_or_subskill(skill: &Skill) -> bool {
    skill.r#type == Skill::TYPE_NORMAL || skill.r#type >= Skill::TYPE_SUBSKILL
}

pub fn skill_targets_enemies(skill: &Skill) -> bool {
    skill.scope == Skill::SCOPE_ENEMY || skill.scope == Skill::SCOPE_ENEMIES
}

/// SP that the skill takes from somebody with `max_sp`
pub fn calc_skill_cost(env: &Env, skill: &Skill, max_sp: i32, half_sp_cost: bool) -> i32 {
    let divisor = if half_sp_cost { 2 } else { 1 };
    if env.is_rpg2k3() && skill.sp_type == Skill::SP_TYPE_PERCENT {
        max_sp.wrapping_mul(skill.sp_percent) / 100 / divisor
    } else {
        skill.sp_cost.wrapping_add(i32::from(half_sp_cost)) / divisor
    }
}

/// HP that it takes, which only an extension of EasyRPG has
pub fn calc_skill_hp_cost(env: &Env, skill: &Skill, max_hp: i32) -> i32 {
    if env.is_rpg2k3() && skill.easyrpg_hp_type == Skill::HP_TYPE_PERCENT {
        (max_hp - 1).min(max_hp.wrapping_mul(skill.easyrpg_hp_percent) / 100)
    } else {
        skill.easyrpg_hp_cost
    }
}

/// `Algo::IsSkillUsable` in a battle
pub fn is_skill_usable_in_battle(skill: &Skill) -> bool {
    match skill.r#type {
        Skill::TYPE_ESCAPE | Skill::TYPE_TELEPORT => false,
        Skill::TYPE_SWITCH => skill.occasion_battle,
        _ => true,
    }
}

/// `Algo::IsSkillUsable`: whether it can do anything here. `require_states_persist` asks for a
/// state that stays after a battle, if states are all that the skill changes.
pub fn is_skill_usable(game: &Game, skill: &Skill, require_states_persist: bool) -> bool {
    if game.is_battle_running() {
        return is_skill_usable_in_battle(skill);
    }
    let has_target = match skill.r#type {
        Skill::TYPE_ESCAPE => {
            let allowed = game.system.data.escape_allowed;
            allowed && game.targets.escape.map_id != 0
        }
        Skill::TYPE_TELEPORT => {
            let allowed = game.system.data.teleport_allowed;
            allowed && !game.targets.teleports.is_empty()
        }
        Skill::TYPE_SWITCH => return skill.occasion_field,
        _ => {
            if skill_targets_enemies(skill) {
                return false;
            }
            if skill.affect_hp || skill.affect_sp {
                return true;
            }
            let states = skill.state_effects.iter().zip(&game.env.db.states);
            return { states }.any(|(inflicts, state)| {
                *inflicts
                    && (!require_states_persist || state.r#type == State::PERSISTENCE_PERSISTS)
            });
        }
    };
    has_target && !game.player.data.base.flying
}

/// `VarianceAdjustEffect`. Takes a random number if there is a variance.
pub fn variance_adjust_effect(env: &Env, rand: &mut Rand, base: i32, variance: i32) -> i32 {
    if variance > 0 && (base > 0 || env.is_legacy()) {
        let range = (variance.wrapping_mul(base) / 10).max(1);
        return base
            .wrapping_add(rand.number(0, range))
            .wrapping_sub(range / 2);
    }
    base
}

/// `CalcSkillEffect` as the menus need it: without a critical hit, and the rows as in a normal
/// battle. Takes a random number for the variance.
pub fn calc_skill_effect(
    env: &Env,
    rand: &mut Rand,
    source: Battler,
    target: Battler,
    skill: &Skill,
) -> i32 {
    let cond = System::BATTLE_CONDITION_NONE;
    calc_skill_effect_in_battle(env, Some(rand), source, target, skill, false, cond, false)
}

/// `GetAttributeRateModifier`: percent for a rank from A to E
fn attribute_rate_modifier(attribute: &Attribute, rank: i32) -> i32 {
    match rank {
        0 => attribute.a_rate,
        1 => attribute.b_rate,
        2 => attribute.c_rate,
        3 => attribute.d_rate,
        4 => attribute.e_rate,
        _ => 0,
    }
}

/// `ApplyAttributeMultiplier`: the strongest physical and the strongest magical attribute of all
/// `sets` change the effect.
pub(super) fn apply_attribute_multiplier(
    env: &Env,
    effect: i32,
    target: Battler,
    sets: &[&[bool]],
) -> i32 {
    let mut physical = i32::MIN;
    let mut magical = i32::MIN;
    let count = sets.iter().map(|set| set.len()).max().unwrap_or(0);
    for id in 1..=count as i32 {
        if !sets.iter().any(|set| lcf::element(set, id) == Some(&true)) {
            continue;
        }
        let Some(attribute) = lcf::element(&env.db.attributes, id) else {
            output::warning(format_args!(
                "ApplyAttributeMultipler: Invalid attribute ID {id}"
            ));
            break;
        };
        let modifier = attribute_rate_modifier(attribute, target.attribute_rate(env, id));
        if attribute.r#type == Attribute::TYPE_PHYSICAL {
            physical = physical.max(modifier);
        } else {
            magical = magical.max(modifier);
        }
    }
    // Negative attributes do not exist in 2000
    let limit = if env.is_rpg2k() { -1 } else { i32::MIN };
    let percent = |value: i32, rate: i32| value.wrapping_mul(rate) / 100;
    match (physical > limit, magical > limit) {
        (true, true) if physical >= 0 && magical >= 0 => {
            percent(percent(effect, physical), magical)
        }
        (true, true) => percent(effect, physical.max(magical)),
        (true, false) => percent(effect, physical),
        (false, true) => percent(effect, magical),
        (false, false) => effect,
    }
}

/// `ApplyAttributeNormalAttackMultiplier`: the attributes of the weapons that strike, of bare
/// hands or of an enemy
pub(super) fn apply_attribute_normal_attack_multiplier(
    env: &Env,
    effect: i32,
    source: Battler,
    target: Battler,
    weapon: Weapon,
) -> i32 {
    let sets: Vec<&[bool]> = match source {
        Battler::Actor(actor) if actor.is_unarmed(env) => {
            let db = actor.db_actor(env).into_iter();
            db.map(|db| &db.easyrpg_unarmed_attribute_set[..]).collect()
        }
        // Only the hands: a weapon in the place of armor does not count here
        Battler::Actor(actor) => [
            (Weapon::Primary, actor.weapon(env)),
            (Weapon::Secondary, actor.second_weapon(env)),
        ]
        .into_iter()
        .filter(|(hand, _)| weapon == Weapon::All || weapon == *hand)
        .filter_map(|(_, item)| Some(&item?.attribute_set[..]))
        .collect(),
        // Not `Enemy::db`: for an invalid enemy the original looks at the first one
        Battler::Enemy(enemy) => lcf::element(&env.db.enemies, enemy.enemy_id)
            .into_iter()
            .map(|db| &db.easyrpg_attribute_set[..])
            .collect(),
    };
    apply_attribute_multiplier(env, effect, target, &sets)
}

// The rules of battles. `cond` is `battle.condition`. With `row_bug` an enemy counts as being in
// the front row; without it enemies have no row (`emulate_2k3_enemy_row_bug`).

/// `IsRowAdjusted`: whether the row changes the damage that the battler does (`offense`) or gets
pub fn is_row_adjusted(battler: Battler, cond: i32, offense: bool, allow_enemy: bool) -> bool {
    let row = match battler {
        Battler::Actor(actor) => actor.data.row,
        Battler::Enemy(_) if allow_enemy => SaveActor::ROW_TYPE_FRONT,
        Battler::Enemy(_) => return false,
    };
    // The row in a damaged saved game may be neither: then it is not equal to `offense`
    let is_equal = row == i32::from(offense);
    match cond {
        System::BATTLE_CONDITION_SURROUND => true,
        System::BATTLE_CONDITION_NONE | System::BATTLE_CONDITION_INITIATIVE => !is_equal,
        System::BATTLE_CONDITION_BACK => is_equal,
        _ => false,
    }
}

/// To `int` as the original does it on a PC: what does not fit becomes the smallest number.
pub(super) fn to_int(value: f64) -> i32 {
    if value > f64::from(i32::MIN) - 1.0 && value < f64::from(i32::MAX) + 1.0 {
        value as i32
    } else {
        i32::MIN
    }
}

/// The part of `CalcNormalAttackToHit` and `CalcSkillToHit` that is the same for a target that
/// does not evade everything
fn calc_physical_to_hit(
    env: &Env,
    to_hit: i32,
    source: Battler,
    target: Battler,
    weapon: Weapon,
    has_row_adjustment: impl FnOnce() -> bool,
) -> i32 {
    if !target.can_act(env) {
        return 100;
    }
    let to_hit = to_hit.wrapping_mul(source.hit_chance_modifier_from_states(env)) / 100;
    if source.attack_ignores_evasion(env, weapon) {
        return to_hit;
    }

    // `CalcToHitAgiAdjustment`
    let source_agi = source.agi(env, weapon).max(1) as f32;
    let target_agi = target.agi(env, Weapon::All) as f32;
    let factor = 1.0 + (target_agi / source_agi - 1.0) / 2.0;
    let miss = 100i32.wrapping_sub(to_hit) as f32 * factor;
    let mut to_hit = to_int(f64::from(100.0 - miss));

    if target.has_physical_evasion_up(env) {
        to_hit = to_hit.wrapping_sub(25);
    }
    if has_row_adjustment() {
        to_hit = to_hit.wrapping_sub(25);
    }
    to_hit
}

/// `CalcNormalAttackToHit`: percent
pub fn calc_normal_attack_to_hit(
    env: &Env,
    source: Battler,
    target: Battler,
    weapon: Weapon,
    cond: i32,
    row_bug: bool,
) -> i32 {
    if target.evades_all_physical_attacks(env) {
        return 0;
    }
    let to_hit = source.hit_chance(env, weapon);
    calc_physical_to_hit(env, to_hit, source, target, weapon, || {
        env.has_row() && is_row_adjusted(target, cond, false, row_bug)
    })
}

/// `CalcSkillToHit`: percent
pub fn calc_skill_to_hit(
    env: &Env,
    source: Battler,
    target: Battler,
    skill: &Skill,
    cond: i32,
    row_bug: bool,
) -> i32 {
    let to_hit = match skill.hit {
        -1 => source.hit_chance(env, Weapon::All),
        hit => hit,
    };
    let for_enemies = skill_targets_enemies(skill);
    if for_enemies
        && skill.easyrpg_affected_by_evade_all_physical_attacks
        && target.evades_all_physical_attacks(env)
    {
        return 0;
    }
    // Physical skills are those with this message. The editor of 2003 has no such setting any
    // more, but RPG_RT still looks at it
    if skill.failure_message != 3 || !for_enemies {
        return to_hit;
    }
    calc_physical_to_hit(env, to_hit, source, target, Weapon::All, || {
        env.has_row()
            && skill.easyrpg_affected_by_row_modifiers
            && is_row_adjusted(target, cond, false, row_bug)
    })
}

/// `CalcCriticalHitChance`: percent. Without a `fixed_chance` (-1) it is that of the source.
pub fn calc_critical_hit_chance(
    env: &Env,
    source: Battler,
    target: Battler,
    weapon: Weapon,
    fixed_chance: i32,
) -> i32 {
    if target.prevents_critical(env) || source.side() == target.side() {
        return 0;
    }
    if fixed_chance >= 0 {
        return fixed_chance;
    }
    to_int(f64::from(source.critical_hit_chance(env, weapon)) * 100.0)
}

/// `AdjustDamageForDefend`
pub fn adjust_damage_for_defend(env: &Env, damage: i32, target: Battler) -> i32 {
    if !target.data().defending {
        return damage;
    }
    let is_strong = target.has_strong_defense(env);
    runtime_patches::guarded_damage(env, damage, is_strong).unwrap_or(match is_strong {
        false => damage / 2,
        true => damage / 2 / 2,
    })
}

/// The blow of `calc_normal_attack_effect`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blow {
    pub weapon: Weapon,
    pub is_critical_hit: bool,
    pub is_charged: bool,
}

/// `CalcNormalAttackEffect`: the damage. With `rand` it varies.
pub fn calc_normal_attack_effect(
    env: &Env,
    rand: Option<&mut Rand>,
    source: Battler,
    target: Battler,
    blow: Blow,
    cond: i32,
    row_bug: bool,
) -> i32 {
    let atk = source.atk(env, blow.weapon);
    let def = target.def(env, Weapon::All);
    let mut damage = (atk / 2).wrapping_sub(def / 4).max(0);

    if env.has_row() && is_row_adjusted(source, cond, true, false) {
        damage = damage.wrapping_mul(125) / 100;
    }
    damage = apply_attribute_normal_attack_multiplier(env, damage, source, target, blow.weapon);
    if env.has_row() && is_row_adjusted(target, cond, false, row_bug) {
        damage = damage.wrapping_mul(75) / 100;
    }

    // A critical hit does not become stronger by being charged
    if blow.is_critical_hit {
        damage = damage.wrapping_mul(3);
    } else if blow.is_charged {
        damage = damage.wrapping_mul(2);
    }
    match rand {
        Some(rand) => variance_adjust_effect(env, rand, damage, 4),
        None => damage,
    }
}

/// `CalcSkillEffect`. With `rand` it varies.
#[expect(clippy::too_many_arguments, reason = "all of them are needed")]
pub fn calc_skill_effect_in_battle(
    env: &Env,
    rand: Option<&mut Rand>,
    source: Battler,
    target: Battler,
    skill: &Skill,
    is_critical_hit: bool,
    cond: i32,
    row_bug: bool,
) -> i32 {
    let of = |rate: i32, value: i32, divisor: i32| rate.wrapping_mul(value) / divisor;
    let all = Weapon::All;
    let mut effect = skill
        .power
        .wrapping_add(of(skill.physical_rate, source.atk(env, all), 20))
        .wrapping_add(of(skill.magical_rate, source.spi(env, all), 40));
    if skill_targets_enemies(skill) && !skill.ignore_defense {
        effect = effect
            .wrapping_sub(of(skill.physical_rate, target.def(env, all), 40))
            .wrapping_sub(of(skill.magical_rate, target.spi(env, all), 80));
    }
    effect = effect.max(0);

    let has_row = env.has_row() && skill.easyrpg_affected_by_row_modifiers;
    if has_row && is_row_adjusted(source, cond, true, false) {
        effect = effect.wrapping_mul(125) / 100;
    }
    // `ApplyAttributeSkillMultiplier`
    effect = apply_attribute_multiplier(env, effect, target, &[&skill.attribute_effects]);
    if has_row && is_row_adjusted(target, cond, false, row_bug) {
        effect = effect.wrapping_mul(75) / 100;
    }

    if is_critical_hit {
        effect = effect.wrapping_mul(3);
    }
    match rand {
        Some(rand) => variance_adjust_effect(env, rand, effect, skill.variance),
        None => effect,
    }
}

/// `CalcSelfDestructEffect`. With `rand` it varies.
pub fn calc_self_destruct_effect(
    env: &Env,
    rand: Option<&mut Rand>,
    source: Battler,
    target: Battler,
) -> i32 {
    let (atk, def) = (source.atk(env, Weapon::All), target.def(env, Weapon::All));
    let effect = atk.wrapping_sub(def / 2).max(0);
    match rand {
        Some(rand) => variance_adjust_effect(env, rand, effect, 4),
        None => effect,
    }
}

/// `GetNumberOfAttacks` with this weapon
pub fn number_of_attacks(env: &Env, actor_id: i32, weapon: &Item) -> i32 {
    let hits = if weapon.dual_attack { 2i32 } else { 1 };
    match lcf::element(&weapon.animation_data, actor_id) {
        Some(data) if env.is_rpg2k3() => hits.wrapping_mul(data.attacks.wrapping_add(1)),
        _ => hits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::{database, game_with, map_with};

    #[test]
    fn costs_of_skills() {
        let mut game = game_with(database(), map_with(vec![]));
        let skill = Skill {
            sp_cost: 9,
            sp_type: Skill::SP_TYPE_PERCENT,
            sp_percent: 30,
            easyrpg_hp_type: Skill::HP_TYPE_PERCENT,
            easyrpg_hp_percent: 200,
            easyrpg_hp_cost: 3,
            ..Default::default()
        };
        let costs = |game: &Game| {
            let env = &game.env;
            [false, true].map(|half| calc_skill_cost(env, &skill, 201, half))
        };
        game.env.config.engine = crate::engine::env::engine_type::RPG2K;
        assert_eq!(costs(&game), [9, 5]);
        assert_eq!(calc_skill_hp_cost(&game.env, &skill, 50), 3);
        game.env.config.engine = crate::engine::env::engine_type::RPG2K3;
        assert_eq!(costs(&game), [60, 30]);
        // Never the last HP
        assert_eq!(calc_skill_hp_cost(&game.env, &skill, 50), 49);
    }
}
