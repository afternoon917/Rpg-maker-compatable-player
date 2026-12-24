//! Formulas and questions about skills: the parts of `src/algo.cpp` and `src/attribute.cpp` that
//! menus need. M5 adds the battlers that are enemies.

use super::actors::Actor;
use super::env::Env;
use super::game::Game;
use super::output;
use super::rand::Rand;
use crate::lcf::{self, Attribute, SaveActor, Skill, State};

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

/// `Algo::IsSkillUsable`: whether it can do anything here. `require_states_persist` asks for a
/// state that stays after a battle, if states are all that the skill changes.
pub fn is_skill_usable(game: &Game, skill: &Skill, require_states_persist: bool) -> bool {
    let in_battle = game.is_battle_running();
    let has_target = match skill.r#type {
        Skill::TYPE_ESCAPE => {
            let allowed = game.system.data.escape_allowed;
            allowed && game.targets.escape.map_id != 0
        }
        Skill::TYPE_TELEPORT => {
            let allowed = game.system.data.teleport_allowed;
            allowed && !game.targets.teleports.is_empty()
        }
        Skill::TYPE_SWITCH => {
            return if in_battle {
                skill.occasion_battle
            } else {
                skill.occasion_field
            };
        }
        _ => {
            if in_battle {
                return true;
            }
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
    !in_battle && has_target && !game.player.data.base.flying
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

/// `CalcSkillEffect` outside of a battle, between actors and without a critical hit. Takes a
/// random number for the variance.
pub fn calc_skill_effect(
    env: &Env,
    rand: &mut Rand,
    source: &Actor,
    target: &Actor,
    skill: &Skill,
) -> i32 {
    let of = |rate: i32, value: i32, divisor: i32| rate.wrapping_mul(value) / divisor;
    let mut effect = skill
        .power
        .wrapping_add(of(skill.physical_rate, source.atk(env), 20))
        .wrapping_add(of(skill.magical_rate, source.spi(env), 40));
    if skill_targets_enemies(skill) && !skill.ignore_defense {
        effect = effect
            .wrapping_sub(of(skill.physical_rate, target.def(env), 40))
            .wrapping_sub(of(skill.magical_rate, target.spi(env), 80));
    }
    effect = effect.max(0);

    let has_row = env.has_row() && skill.easyrpg_affected_by_row_modifiers;
    // Without a battle the front row hits harder and the back row is hit less. The row in a
    // damaged saved game may be neither: then both are true.
    if has_row && source.data.row != SaveActor::ROW_TYPE_BACK {
        effect = effect.wrapping_mul(125) / 100;
    }
    effect = apply_attribute_skill_multiplier(env, effect, target, skill);
    if has_row && target.data.row != SaveActor::ROW_TYPE_FRONT {
        effect = effect.wrapping_mul(75) / 100;
    }
    variance_adjust_effect(env, rand, effect, skill.variance)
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

/// `ApplyAttributeSkillMultiplier`: the strongest physical and the strongest magical attribute
/// of the skill change the effect.
fn apply_attribute_skill_multiplier(env: &Env, effect: i32, target: &Actor, skill: &Skill) -> i32 {
    let mut physical = i32::MIN;
    let mut magical = i32::MIN;
    for (id, set) in (1..).zip(&skill.attribute_effects) {
        if !*set {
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
