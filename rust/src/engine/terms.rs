//! Texts made from the terms of the database, such as a new level or the price of an inn:
//! `src/game_message_terms.cpp`.

use super::env::Env;

/// `ActorMessage::GetLevelUpMessage`
pub fn level_up_message(env: &Env, actor_name: &str, level: i32) -> String {
    todo!("State")
}

/// `ActorMessage::GetLearningMessage`
pub fn learning_message(env: &Env, actor_name: &str, skill_name: &str) -> String {
    todo!("State")
}

/// `Utils::ReplacePlaceholders`: puts values in the place of `%V` and so on. The letters are
/// large; the text can have small ones too. An unknown one stays.
pub fn replace_placeholders(template: &str, values: &[(char, &str)]) -> String {
    let mut result = String::new();
    let mut rest = template;
    while let Some(at) = rest.find('%') {
        let letter = rest[at + 1..].chars().next();
        let value = letter.and_then(|letter| {
            let letter = letter.to_ascii_uppercase();
            values.iter().find(|(name, _)| *name == letter)
        });
        let Some((_, value)) = value else {
            result += &rest[..=at];
            rest = &rest[at + 1..];
            continue;
        };
        result += &rest[..at];
        result += value;
        rest = &rest[at + 2..];
    }
    result + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_replaced() {
        let values = [('V', "10"), ('U', "G%V")];
        let replace = |template| replace_placeholders(template, &values);
        assert_eq!(replace("%v %U."), "10 G%V.");
        assert_eq!(replace("100% %x %"), "100% %x %");
        assert_eq!(replace("%%V"), "%10");
    }
}
