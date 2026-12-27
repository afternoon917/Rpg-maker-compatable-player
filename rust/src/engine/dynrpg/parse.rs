//! Reading the comments that call plugins: `DynRpg::ParseCommand` of `src/game_dynrpg.cpp`.

use crate::engine::game::Game;
use crate::engine::output;
use crate::text::atoi;

/// Limit of this port for all arguments together, in bytes: a comment can name a long string again
/// and again.
const MAX_BYTES: usize = 1 << 25;

/// What comes next
enum Mode {
    Function,
    Comma,
    Argument,
    Text,
    Token,
}

/// `@function argument, "a text", ...`: the name in lower case and the arguments. `None` if it is
/// no call or if something is wrong with it.
///
/// A token is a text without quotes; its spaces do not count. See [`token`].
pub fn command(game: &Game, comment: &str) -> Option<(String, Vec<String>)> {
    let mut rest = comment.strip_prefix('@')?.chars().peekable();
    let mut mode = Mode::Function;
    let mut function = String::new();
    let mut args = Vec::new();
    // The argument up to here
    let mut part = String::new();
    let end_function = |part: &mut String| {
        if part.is_empty() {
            output::warning(format_args!("Empty DynRPG function name"));
            return None;
        }
        Some(std::mem::take(part).to_ascii_lowercase())
    };
    let mut free = MAX_BYTES;
    let mut read_token = |function: &str, part: &str| {
        let token = token(game, function, part);
        let Some(rest) = free.checked_sub(token.len()) else {
            output::warning(format_args!("{function}: The arguments are too long"));
            return None;
        };
        free = rest;
        Some(token)
    };

    while let Some(character) = rest.next() {
        match (&mode, character) {
            (Mode::Function, ' ') => {
                function = end_function(&mut part)?;
                mode = Mode::Argument;
            }
            (Mode::Function, ',') => {
                function = end_function(&mut part)?;
                args.push(String::new());
                mode = Mode::Argument;
            }
            (Mode::Function, _) => part.push(character),
            // Line breaks between the lines of the comment, also in texts
            (_, '\r' | '\n') => {}

            (Mode::Text, '"') if rest.peek() == Some(&'"') => {
                rest.next();
                part.push('"');
            }
            (Mode::Text, '"') => {
                args.push(std::mem::take(&mut part));
                mode = Mode::Comma;
            }
            (Mode::Text, _) => part.push(character),

            (_, ' ') => {}
            (Mode::Comma, ',') => mode = Mode::Argument,
            (Mode::Comma, _) => {
                output::warning(format_args!("{function}: Expected \",\", got token"));
                return None;
            }
            (Mode::Argument, ',') => args.push(String::new()),
            (Mode::Argument, '"') => mode = Mode::Text,
            (Mode::Argument, _) => {
                part.push(character);
                mode = Mode::Token;
            }
            (Mode::Token, ',') => {
                args.push(read_token(&function, &std::mem::take(&mut part))?);
                mode = Mode::Argument;
            }
            (Mode::Token, _) => part.push(character),
        }
    }
    match mode {
        Mode::Function => function = end_function(&mut part)?,
        Mode::Comma => {}
        // Nothing behind the last comma
        Mode::Argument if args.is_empty() => {}
        Mode::Argument => args.push(String::new()),
        // The second quote can be missing
        Mode::Text => args.push(part),
        Mode::Token => args.push(read_token(&function, &part)?),
    }
    Some((function, args))
}

/// `ParseToken`: a token in lower case or what it stands for. `V12` is the value of variable 12,
/// `VV12` that of the variable whose ID is in it, `NV12` the name of the actor whose ID is in it.
/// With the Maniac patch there are also strings (`T12`).
fn token(game: &Game, function: &str, token: &str) -> String {
    let is_maniac = game.env.is_patch_maniac();
    let digits = token.find(|character: char| character.is_ascii_digit());
    let (letters, number) = token.split_at(digits.unwrap_or(token.len()));
    if letters.is_empty() {
        return token.to_owned();
    }
    let (first, variables) = letters.split_at(letters.chars().next().map_or(0, char::len_utf8));
    let is_reference = match first {
        "V" | "v" | "N" | "n" => true,
        "T" | "t" => is_maniac,
        _ => false,
    } && variables
        .bytes()
        .all(|letter| matches!(letter, b'V' | b'v'));
    if !is_reference {
        return token.to_ascii_lowercase();
    }

    // Letters behind the number do not matter. Without a number it is 0
    let mut number = atoi(number.as_bytes());
    for _ in variables.bytes() {
        number = game.variables.get(number);
    }
    match first {
        "V" | "v" => game.variables.get(number).to_string(),
        "T" | "t" => game.strings.get(number).to_owned(),
        _ => match game.actors.get(number) {
            Some(actor) => actor.name(&game.env).to_owned(),
            None => {
                output::warning(format_args!(
                    "{function}: Invalid actor id {number} in {token}"
                ));
                String::new()
            }
        },
    }
}

/// `tests/dynrpg.cpp`
#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::output::take_messages;
    use crate::engine::testing;
    use crate::lcf;

    /// The arguments of `@FunC`
    fn args_with(game: &Game, args: &str) -> Vec<String> {
        let (function, args) = command(game, &format!("@FunC{args}")).unwrap();
        assert_eq!(function, "func");
        args
    }

    fn args(args: &str) -> Vec<String> {
        args_with(&testing::game(vec![]), args)
    }

    fn game_with_variables(values: &[i32]) -> Game {
        let mut game = testing::game(vec![]);
        game.variables.set_data(values.to_vec());
        game.variables.set_warnings(0);
        take_messages();
        game
    }

    #[test]
    fn texts_and_tokens() {
        assert_eq!(
            args(r#" abc , "Hello World", 42, 1.5, 1.5a, "Str"",ing""#),
            ["abc", "Hello World", "42", "1.5", "1.5a", "Str\",ing"]
        );
        assert_eq!(args(" abc , \"Hello "), ["abc", "Hello "]);
        assert_eq!(
            args(" ab cd,Bla  ,   Bla Blub, Ab\"C \"d e, 1A, \u{c9}A"),
            ["abcd", "bla", "blablub", "ab\"c\"de", "1A", "\u{c9}a"]
        );
        // Every comma is one
        assert_eq!(args(" , abc,,,xyz,,"), ["", "abc", "", "", "xyz", "", ""]);
        assert_eq!(args(",a"), ["", "a"]);
        assert_eq!(args(","), ["", ""]);
        assert_eq!(args("  "), [""; 0]);
        assert_eq!(args(""), [""; 0]);
    }

    #[test]
    fn line_breaks_do_not_count() {
        assert_eq!(
            args(" 4\r\n2, \"Hello \r\nWorld\",\r\nab\r\nc"),
            ["42", "Hello World", "abc"]
        );
        // But they do in the name
        let name = command(&testing::game(vec![]), "@A\r\nb").unwrap().0;
        assert_eq!(name, "a\r\nb");
    }

    #[test]
    fn values_of_variables() {
        let game = game_with_variables(&[100, 4, 2, 1]);
        assert_eq!(args_with(&game, " V2,vV3,VVVV3"), ["4", "4", "100"]);
        let game = game_with_variables(&[0, 4, 2, 1]);
        assert_eq!(
            args_with(&game, " V2junk,VV3 junk,VVVjunk3, V2.5, V, VV, V 2"),
            ["4", "4", "vvvjunk3", "4", "0", "0", "4"]
        );
        // Strings only with the Maniac patch
        assert_eq!(args_with(&game, " T1"), ["t1"]);
    }

    #[test]
    fn strings_of_the_maniac_patch() {
        let mut game = game_with_variables(&[2]);
        game.env.config.patch_maniac = 1;
        game.strings.set_save_data(vec!["One".into(), "Two".into()]);
        assert_eq!(
            args_with(&game, " T1, tv1, TVV1, TT1, VT1, T"),
            ["One", "Two", "", "tt1", "vt1", ""]
        );
        // The original would take all memory
        let long = "a".repeat(MAX_BYTES / 2);
        game.strings.set_save_data(vec![long]);
        assert_eq!(args_with(&game, " T1, T1").len(), 2);
        assert_eq!(command(&game, "@func T1, T1, T1, T1"), None);
    }

    #[test]
    fn names_of_actors() {
        let mut database = testing::database();
        database.actors = (1..=4)
            .map(|id| lcf::Actor {
                id,
                name: format!("Actor {id}"),
                ..Default::default()
            })
            .collect();
        let mut game = testing::game_with(database, testing::map_with(vec![]));
        game.variables.set_data(vec![0, 4, 2]);
        take_messages();
        assert_eq!(
            args_with(&game, " N2junk,NV3 junk,nVV3, NN1, VN1, N5, Nv1"),
            ["Actor 2", "Actor 2", "Actor 4", "nn1", "vn1", "", ""]
        );
        let warnings = take_messages().into_iter().map(|message| message.text);
        assert_eq!(
            warnings.collect::<Vec<_>>(),
            [
                "func: Invalid actor id 5 in N5",
                "func: Invalid actor id 0 in Nv1"
            ]
        );
    }

    #[test]
    fn no_calls() {
        let game = testing::game(vec![]);
        take_messages();
        for comment in ["", "a", " @a", "$a"] {
            assert_eq!(command(&game, comment), None);
        }
        assert!(take_messages().is_empty());
        for (comment, warning) in [
            ("@", "Empty DynRPG function name"),
            ("@ aaa", "Empty DynRPG function name"),
            ("@,a", "Empty DynRPG function name"),
            ("@FunC \"Arg\"junk", "func: Expected \",\", got token"),
            ("@FunC a, \"b\" \"c\"", "func: Expected \",\", got token"),
        ] {
            assert_eq!(command(&game, comment), None);
            assert_eq!(take_messages()[0].text, warning);
        }
    }
}
