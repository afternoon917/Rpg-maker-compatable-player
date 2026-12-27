//! Texts made from the terms of the database, such as a new level or what somebody does in a
//! battle: `src/game_message_terms.cpp`.

use super::algo;
use super::battler::{Battler, Side};
use super::env::Env;
use crate::lcf::{self, Attribute, Enemy, Item, Skill, State, Terms};
use crate::text::replace_placeholders;

/// `Player::IsCP932`: Japanese texts are put together in another way.
fn is_japanese(env: &Env) -> bool {
    env.code_page() == Some(932)
}

/// `ActorMessage::GetLevelUpMessage`
pub fn level_up_message(env: &Env, actor_name: &str, level: i32) -> String {
    let terms = &env.db.terms;
    if env.is_rpg2k3_e() {
        // Empty without the Maniac patch
        let (before, between, after) = if env.is_patch_maniac() {
            (
                terms.maniac_level_up_a.as_str(),
                terms.maniac_level_up_b.as_str(),
                terms.maniac_level_up_c.as_str(),
            )
        } else {
            ("", "", "")
        };
        let mut message = String::new();
        if !before.is_empty() {
            message = format!("{before} ");
        }
        message += &format!("{actor_name} {}  {}", terms.level_up, terms.level);
        if !between.is_empty() {
            message += &format!(" {between}");
        }
        message += &format!(" {level}");
        message + after
    } else if env.is_rpg2k_e() {
        let level = level.to_string();
        let values = [('S', actor_name), ('V', &level), ('U', &terms.level)];
        replace_placeholders(&terms.level_up, &values)
    } else {
        let (particle, space) = if is_japanese(env) {
            ("\u{306F}", " ")
        } else {
            (" ", "")
        };
        format!(
            "{actor_name}{particle}{} {level}{space}{}",
            terms.level, terms.level_up
        )
    }
}

/// What the Maniac patch puts before a message, with a space
fn maniac_term(env: &Env, term: &str) -> String {
    if env.is_patch_maniac() && !term.is_empty() {
        format!("{term} ")
    } else {
        String::new()
    }
}

/// `ActorMessage::GetLearningMessage`
pub fn learning_message(env: &Env, actor_name: &str, skill_name: &str) -> String {
    let terms = &env.db.terms;
    if env.is_rpg2k_e() {
        let values = [('S', actor_name), ('O', skill_name)];
        return replace_placeholders(&terms.skill_learned, &values);
    }
    let mut message = maniac_term(env, &terms.maniac_skill_learned_a);
    message += skill_name;
    if env.is_rpg2k3_e() {
        message += " ";
    }
    message + &terms.skill_learned
}

/// `Feature::HasPlaceholders`: the terms of battles are whole sentences with `%S` and the like,
/// as in the English RPG Maker 2000. Others are put together from pieces.
pub fn has_placeholders(env: &Env) -> bool {
    env.is_rpg2k_e()
        || (env.is_rpg2k3()
            && env.has_rpg2k_battle_system()
            && env.db.system.easyrpg_battle_use_rpg2ke_strings)
}

// `BattleMessage`

/// What the target does or is: `term` goes on after its name (`GetStateMessage`,
/// `GetBasicStartMessage2k`).
fn about(env: &Env, target: Battler, term: &str) -> String {
    let name = target.name(env);
    if has_placeholders(env) {
        replace_placeholders(term, &[('S', name)])
    } else {
        format!("{name}{term}")
    }
}

/// One of two terms, by the party of the target
fn by_side<'a>(target: Battler, actor: &'a str, enemy: &'a str) -> &'a str {
    match target.side() {
        Side::Allies => actor,
        Side::Enemies => enemy,
    }
}

/// `GetStateInflictMessage`
pub fn state_inflict_message(env: &Env, target: Battler, state: &State) -> String {
    let term = by_side(target, &state.message_actor, &state.message_enemy);
    about(env, target, term)
}

pub fn state_recovery_message(env: &Env, target: Battler, state: &State) -> String {
    about(env, target, &state.message_recovery)
}

pub fn state_affected_message(env: &Env, target: Battler, state: &State) -> String {
    about(env, target, &state.message_affected)
}

pub fn state_already_message(env: &Env, target: Battler, state: &State) -> String {
    about(env, target, &state.message_already)
}

pub fn death_message(env: &Env, target: Battler) -> String {
    lcf::element(&env.db.states, State::DEATH_ID)
        .map(|state| state_inflict_message(env, target, state))
        .unwrap_or_default()
}

/// `GetActionFailureMessage`
fn action_failure_message(env: &Env, source: Battler, target: Battler, term: &str) -> String {
    let target = target.name(env);
    if has_placeholders(env) {
        replace_placeholders(term, &[('S', source.name(env)), ('O', target)])
    } else {
        format!("{target}{term}")
    }
}

pub fn physical_failure_message(env: &Env, source: Battler, target: Battler) -> String {
    action_failure_message(env, source, target, &env.db.terms.dodge)
}

pub fn skill_failure_message(env: &Env, source: Battler, target: Battler, skill: &Skill) -> String {
    let terms = &env.db.terms;
    let term = match skill.failure_message {
        0 => &terms.skill_failure_a,
        1 => &terms.skill_failure_b,
        2 => &terms.skill_failure_c,
        3 => &terms.dodge,
        _ => "",
    };
    action_failure_message(env, source, target, term)
}

pub fn undamaged_message(env: &Env, target: Battler) -> String {
    let terms = &env.db.terms;
    let term = by_side(target, &terms.actor_undamaged, &terms.enemy_undamaged);
    about(env, target, term)
}

pub fn critical_hit_message(env: &Env, source: Battler, target: Battler) -> String {
    let terms = &env.db.terms;
    let term = by_side(target, &terms.actor_critical, &terms.enemy_critical);
    if has_placeholders(env) {
        replace_placeholders(term, &[('S', source.name(env)), ('O', target.name(env))])
    } else {
        term.to_owned()
    }
}

/// `GetHpRecoveredMessage`, `GetSpRecoveredMessage`: `points` is the term `health_points` or
/// `spirit_points`.
pub fn recovered_message(env: &Env, target: Battler, value: i32, points: &str) -> String {
    value_message(env, target, value, points, &env.db.terms.hp_recovery)
}

/// Name, what has changed, how much, and that it did
fn value_message(env: &Env, target: Battler, value: i32, points: &str, term: &str) -> String {
    let name = target.name(env);
    if has_placeholders(env) {
        let values = [('S', name), ('V', &value.to_string()), ('U', points)];
        replace_placeholders(term, &values)
    } else if is_japanese(env) {
        format!("{name}\u{306E}{points}\u{304C} {value} {term}")
    } else {
        format!("{name} {points} {value}{term}")
    }
}

/// `GetParameterAbsorbedMessage`, `GetHpAbsorbedMessage` and so on: `points` is the term for
/// what the source gets, such as `health_points` or `attack`.
pub fn parameter_absorbed_message(
    env: &Env,
    source: Battler,
    target: Battler,
    value: i32,
    points: &str,
) -> String {
    let terms = &env.db.terms;
    let term = by_side(target, &terms.actor_hp_absorbed, &terms.enemy_hp_absorbed);
    let name = target.name(env);
    if has_placeholders(env) {
        let values = [
            ('S', source.name(env)),
            ('O', name),
            ('V', &value.to_string()),
            ('U', points),
        ];
        replace_placeholders(term, &values)
    } else if is_japanese(env) {
        let particle = by_side(target, "\u{306F}", "\u{306E}");
        format!("{name}{particle}{points}\u{3092} {value} {term}")
    } else {
        format!("{name} {points} {value}{term}")
    }
}

pub fn damaged_message(env: &Env, target: Battler, value: i32) -> String {
    let terms = &env.db.terms;
    let term = by_side(target, &terms.actor_damaged, &terms.enemy_damaged);
    let name = target.name(env);
    if has_placeholders(env) {
        let value = value.to_string();
        let values = [('S', name), ('V', &value), ('U', &terms.health_points)];
        replace_placeholders(term, &values)
    } else if is_japanese(env) {
        let particle = by_side(target, "\u{306F}", "\u{306B}");
        format!("{name}{particle} {value} {term}")
    } else {
        format!("{name} {value}{term}")
    }
}

/// `GetParameterChangeMessage`, `GetAtkChangeMessage` and so on: `points` is the term for what
/// has changed, such as `attack`. Empty without a change.
pub fn parameter_change_message(env: &Env, target: Battler, value: i32, points: &str) -> String {
    let terms = &env.db.terms;
    let term = match value {
        0 => return String::new(),
        1.. => &terms.parameter_increase,
        _ => &terms.parameter_decrease,
    };
    value_message(env, target, value.wrapping_abs(), points, term)
}

pub fn sp_reduce_message(env: &Env, target: Battler, value: i32) -> String {
    let points = &env.db.terms.spirit_points;
    parameter_change_message(env, target, value.wrapping_neg(), points)
}

/// Empty without a change
pub fn attribute_shift_message(
    env: &Env,
    target: Battler,
    value: i32,
    attribute: &Attribute,
) -> String {
    let terms = &env.db.terms;
    let term = match value {
        0 => return String::new(),
        1.. => &terms.resistance_increase,
        _ => &terms.resistance_decrease,
    };
    let (name, attribute) = (target.name(env), &attribute.name);
    if has_placeholders(env) {
        replace_placeholders(term, &[('S', name), ('O', attribute)])
    } else if is_japanese(env) {
        format!("{name}\u{306F}{attribute} {term}")
    } else {
        format!("{name} {attribute}{term}")
    }
}

// What somebody begins to do, in battles of 2000

pub fn normal_attack_start_message_2k(env: &Env, source: Battler) -> String {
    about(env, source, &env.db.terms.attacking)
}

pub fn defend_start_message_2k(env: &Env, source: Battler) -> String {
    about(env, source, &env.db.terms.defending)
}

pub fn observe_start_message_2k(env: &Env, source: Battler) -> String {
    about(env, source, &env.db.terms.observing)
}

pub fn charge_up_start_message_2k(env: &Env, source: Battler) -> String {
    about(env, source, &env.db.terms.focus)
}

pub fn self_destruct_start_message_2k(env: &Env, source: Battler) -> String {
    about(env, source, &env.db.terms.autodestruction)
}

pub fn escape_start_message_2k(env: &Env, source: Battler) -> String {
    about(env, source, &env.db.terms.enemy_escape)
}

/// `GetTransformStartMessage`
pub fn transform_start_message(env: &Env, source: Battler, new_enemy: Option<&Enemy>) -> String {
    let term = &env.db.terms.enemy_transform;
    if has_placeholders(env) {
        // The original crashes without the enemy
        let new_name = new_enemy.map_or("", |enemy| &enemy.name);
        replace_placeholders(term, &[('S', source.name(env)), ('O', new_name)])
    } else {
        about(env, source, term)
    }
}

/// The name of the target of a skill that is for one
fn skill_target_name<'a>(env: &'a Env, target: Option<Battler<'a>>, skill: &Skill) -> &'a str {
    let target = target.filter(|_| algo::is_normal_or_subskill(skill) && skill_targets_one(skill));
    target.map_or("???", |target| target.name(env))
}

/// `Algo::SkillTargetsOne`
fn skill_targets_one(skill: &Skill) -> bool {
    [Skill::SCOPE_ALLY, Skill::SCOPE_ENEMY, Skill::SCOPE_SELF].contains(&skill.scope)
}

/// `GetSkillFirstStartMessage2k`
pub fn skill_first_start_message_2k(
    env: &Env,
    source: Battler,
    target: Option<Battler>,
    skill: &Skill,
) -> String {
    if has_placeholders(env) {
        skill_sentence(env, source, target, skill, &skill.using_message1)
    } else {
        about(env, source, &skill.using_message1)
    }
}

/// `GetSkillSecondStartMessage2k`
pub fn skill_second_start_message_2k(
    env: &Env,
    source: Battler,
    target: Option<Battler>,
    skill: &Skill,
) -> String {
    if has_placeholders(env) {
        skill_sentence(env, source, target, skill, &skill.using_message2)
    } else {
        skill.using_message2.clone()
    }
}

fn skill_sentence(
    env: &Env,
    source: Battler,
    target: Option<Battler>,
    skill: &Skill,
    term: &str,
) -> String {
    let values = [
        ('S', source.name(env)),
        ('O', skill_target_name(env, target, skill)),
        ('U', &skill.name),
    ];
    replace_placeholders(term, &values)
}

fn item_sentence(env: &Env, source: Battler, item: &Item, term: &str) -> String {
    replace_placeholders(term, &[('S', source.name(env)), ('O', &item.name)])
}

pub fn item_start_message_2k(env: &Env, source: Battler, item: &Item) -> String {
    let term = &env.db.terms.use_item;
    if item.easyrpg_using_message != Item::DEFAULT_MESSAGE {
        item_sentence(env, source, item, &item.easyrpg_using_message)
    } else if has_placeholders(env) {
        item_sentence(env, source, item, term)
    } else {
        let particle = if is_japanese(env) { "\u{306F}" } else { " " };
        format!("{}{particle}{}{term}", source.name(env), item.name)
    }
}

// The same in battles of 2003, which have own terms only as an extension of EasyRPG

fn start_message_2k3(env: &Env, source: Battler, term: &str, default: &str) -> String {
    if term == Terms::DEFAULT_TERM {
        default.to_owned()
    } else {
        replace_placeholders(term, &[('S', source.name(env))])
    }
}

/// `GetDoubleAttackStartMessage2k3`
pub fn double_attack_start_message_2k3(env: &Env, source: Battler) -> String {
    let term = &env.db.terms.easyrpg_battle2k3_double_attack;
    start_message_2k3(env, source, term, "Double Attack")
}

pub fn skill_start_message_2k3(
    env: &Env,
    source: Battler,
    target: Option<Battler>,
    skill: &Skill,
) -> String {
    let mut term = &skill.easyrpg_battle2k3_message;
    if term == Skill::DEFAULT_MESSAGE {
        term = &env.db.terms.easyrpg_battle2k3_skill;
        if term == Terms::DEFAULT_TERM {
            return skill.name.clone();
        }
    }
    skill_sentence(env, source, target, skill, term)
}

pub fn item_start_message_2k3(env: &Env, source: Battler, item: &Item) -> String {
    let mut term = &item.easyrpg_using_message;
    if term == Item::DEFAULT_MESSAGE {
        term = &env.db.terms.easyrpg_battle2k3_item;
        if term == Terms::DEFAULT_TERM {
            return item.name.clone();
        }
    }
    item_sentence(env, source, item, term)
}

pub fn observe_start_message_2k3(env: &Env, source: Battler) -> String {
    let term = &env.db.terms.easyrpg_battle2k3_observe;
    start_message_2k3(env, source, term, "Observe")
}

pub fn defend_start_message_2k3(env: &Env, source: Battler) -> String {
    let term = &env.db.terms.easyrpg_battle2k3_defend;
    start_message_2k3(env, source, term, "Defend")
}

pub fn charge_up_start_message_2k3(env: &Env, source: Battler) -> String {
    let term = &env.db.terms.easyrpg_battle2k3_charge;
    start_message_2k3(env, source, term, "Charge Up")
}

pub fn self_destruct_start_message_2k3(env: &Env, source: Battler) -> String {
    let term = &env.db.terms.easyrpg_battle2k3_selfdestruct;
    start_message_2k3(env, source, term, "Self-Destruct")
}

pub fn escape_start_message_2k3(env: &Env, source: Battler) -> String {
    let term = &env.db.terms.easyrpg_battle2k3_escape;
    start_message_2k3(env, source, term, "Escape")
}

// `PartyMessage`: after a victory

/// `GetExperienceGainedMessage`
pub fn experience_gained_message(env: &Env, exp: i32) -> String {
    let terms = &env.db.terms;
    if has_placeholders(env) {
        let values = [('V', &*exp.to_string()), ('U', &terms.exp_short)];
        return replace_placeholders(&terms.exp_received, &values);
    }
    let space = if env.is_rpg2k3_e() { " " } else { "" };
    let before = maniac_term(env, &terms.maniac_exp_received_a);
    format!("{before}{exp}{space}{}", terms.exp_received)
}

/// `GetGoldReceivedMessage`
pub fn gold_received_message(env: &Env, money: i32) -> String {
    let terms = &env.db.terms;
    if has_placeholders(env) {
        let values = [('V', &*money.to_string()), ('U', &terms.gold)];
        return replace_placeholders(&terms.gold_recieved_a, &values);
    }
    format!(
        "{} {money}{}{}",
        terms.gold_recieved_a, terms.gold, terms.gold_recieved_b
    )
}

/// `GetItemReceivedMessage`
pub fn item_received_message(env: &Env, item: Option<&Item>) -> String {
    let terms = &env.db.terms;
    // The warning comes when the party gets the item
    let name = item.map_or("??? BAD ITEM ???", |item| &item.name);
    if has_placeholders(env) {
        return replace_placeholders(&terms.item_recieved, &[('S', name)]);
    }
    let space = if env.is_rpg2k3_e() { " " } else { "" };
    let before = maniac_term(env, &terms.maniac_item_received_a);
    format!("{before}{name}{space}{}", terms.item_recieved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::env::engine_type::{ENGLISH, MAJOR_UPDATED, RPG2K, RPG2K3};
    use crate::engine::testing;

    fn env(engine: i32, edit: impl Fn(&mut lcf::Database)) -> Env {
        let ldb_id = if engine & RPG2K3 != 0 { 2003 } else { 2000 };
        let mut database = testing::database_of(ldb_id);
        let terms = &mut database.terms;
        terms.exp_received = "received".into();
        terms.gold_recieved_a = "Found".into();
        terms.gold_recieved_b = "!".into();
        terms.item_recieved = "found".into();
        terms.gold = "G".into();
        terms.exp_short = "E".into();
        edit(&mut database);
        let mut env = testing::game_with(database, testing::map_with(vec![])).env;
        env.config.engine = engine;
        env
    }

    #[test]
    fn messages_after_a_victory() {
        let item = Item {
            name: "Sword".into(),
            ..Default::default()
        };
        let messages = |env: &Env| {
            [
                experience_gained_message(env, 7),
                gold_received_message(env, 8),
                item_received_message(env, Some(&item)),
                item_received_message(env, None),
            ]
        };
        for (engine, exp, item, missing) in [
            (RPG2K, "7received", "Swordfound", "??? BAD ITEM ???found"),
            (RPG2K3, "7received", "Swordfound", "??? BAD ITEM ???found"),
            (
                RPG2K3 | MAJOR_UPDATED | ENGLISH,
                "7 received",
                "Sword found",
                "??? BAD ITEM ??? found",
            ),
        ] {
            let texts = messages(&env(engine, |_| {}));
            assert_eq!(texts, [exp, "Found 8G!", item, missing]);
        }
        let with_placeholders = env(RPG2K | MAJOR_UPDATED | ENGLISH, |database| {
            let terms = &mut database.terms;
            terms.exp_received = "Got %V %U".into();
            terms.gold_recieved_a = "%V %U found".into();
            terms.item_recieved = "%S!".into();
        });
        let texts = messages(&with_placeholders);
        assert_eq!(
            texts,
            ["Got 7 E", "8 G found", "Sword!", "??? BAD ITEM ???!"]
        );
        let mut env = env(RPG2K3 | MAJOR_UPDATED | ENGLISH, |database| {
            database.terms.maniac_exp_received_a = "You".into();
            database.terms.maniac_item_received_a = "The".into();
        });
        assert_eq!(messages(&env)[0], "7 received");
        env.config.patch_maniac = 1;
        assert_eq!(messages(&env)[0], "You 7 received");
        assert_eq!(messages(&env)[2], "The Sword found");
    }

    /// Battles of 2000 in 2003 can have the texts of the English 2000.
    #[test]
    fn games_with_placeholders() {
        assert!(!has_placeholders(&env(RPG2K, |_| {})));
        assert!(has_placeholders(&env(RPG2K | ENGLISH, |_| {})));
        assert!(!has_placeholders(&env(RPG2K3 | ENGLISH, |_| {})));
        let with_strings = |use_2k_battle| {
            env(RPG2K3, |database| {
                database.system.easyrpg_battle_use_rpg2ke_strings = true;
                database.system.easyrpg_use_rpg2k_battle_system = use_2k_battle;
            })
        };
        assert!(!has_placeholders(&with_strings(false)));
        assert!(has_placeholders(&with_strings(true)));
    }
}
