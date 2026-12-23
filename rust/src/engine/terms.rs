//! Texts made from the terms of the database, such as a new level or the price of an inn:
//! `src/game_message_terms.cpp`.

use super::env::Env;
use crate::text::replace_placeholders;

/// `Player::IsCP932`: Japanese texts are put together in another way. M6 asks the
/// translation first.
fn is_japanese(env: &Env) -> bool {
    env.encoding.code_page() == Some(932)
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

/// `ActorMessage::GetLearningMessage`
pub fn learning_message(env: &Env, actor_name: &str, skill_name: &str) -> String {
    let terms = &env.db.terms;
    if env.is_rpg2k_e() {
        let values = [('S', actor_name), ('O', skill_name)];
        return replace_placeholders(&terms.skill_learned, &values);
    }
    let mut message = String::new();
    if env.is_patch_maniac() && !terms.maniac_skill_learned_a.is_empty() {
        message = format!("{} ", terms.maniac_skill_learned_a);
    }
    message += skill_name;
    if env.is_rpg2k3_e() {
        message += " ";
    }
    message + &terms.skill_learned
}
