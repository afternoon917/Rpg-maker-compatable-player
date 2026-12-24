//! Messages with choices, numbers and the inn. The time that a text takes is compared with
//! every frame.

use super::super::game::Game;
use super::*;

/// `Show choices` with three options and a branch for cancel. The options add to variable 1,
/// cancel to variable 2.
pub(super) fn choices(cancel_type: i32) -> Vec<EventCommand> {
    let mut list = vec![command(EventCommand::SHOW_CHOICE, &[cancel_type])];
    for (index, name) in (0..).zip(["Yes", "No way", "Maybe"]) {
        list.push(text_command(
            EventCommand::SHOW_CHOICE_OPTION,
            0,
            name,
            &[index],
        ));
        let add = [0, 1, 1, 1, 0, index + 1, 0];
        list.push(text_command(EventCommand::CONTROL_VARS, 1, "", &add));
    }
    list.push(command(EventCommand::SHOW_CHOICE_OPTION, &[4]));
    list.push(count_in(1, 2));
    list.push(command(EventCommand::SHOW_CHOICE_END, &[]));
    list
}

pub(super) fn message(text: &str) -> EventCommand {
    text_command(EventCommand::SHOW_MESSAGE, 0, text, &[])
}

pub(super) fn line(text: &str) -> EventCommand {
    text_command(EventCommand::SHOW_MESSAGE_2, 0, text, &[])
}

/// A foreground event says it all, and starts again.
fn talk(name: &str, database: &Database, commands: Vec<EventCommand>) -> Game {
    let map = map_with(vec![event(
        1,
        8,
        3,
        EventPage::TRIGGER_AUTO_START,
        commands,
    )]);
    compare_with_original(&Case {
        frames: 2500,
        keys: taps,
        ..Case::new(name, database, vec![map])
    })
}

#[test]
fn choices_and_numbers() {
    let mut list = vec![message("Hello \\s[5]there\\.")];
    list.extend(choices(5));
    list.extend([
        message("line \\|one"),
        line("two\\!"),
        line("\\>three\\^"),
        message("How many?"),
        command(EventCommand::INPUT_NUMBER, &[3, 5]),
        command(EventCommand::INPUT_NUMBER, &[2, 6]),
    ]);
    list.extend(choices(0));
    let game = talk("choices", &database(), list);
    assert!((1..=2).all(|id| game.variables.get(id) > 0));
}

/// A parallel event waits for the foreground and overtakes it.
#[test]
fn parallel_messages() {
    let mut list = vec![message("One"), line("two"), message("Three")];
    list.extend(choices(2));
    list.push(command(EventCommand::WAIT, &[9]));
    let parallel = vec![command(EventCommand::WAIT, &[7]), message("par"), count(7)];
    let events = vec![
        event(1, 8, 3, EventPage::TRIGGER_AUTO_START, list),
        event(2, 9, 9, EventPage::TRIGGER_PARALLEL, parallel),
    ];
    let game = compare_with_original(&Case {
        frames: 2500,
        keys: taps,
        ..Case::new("parallel_messages", &database(), vec![map_with(events)])
    });
    assert!(game.variables.get(7) > 0);
}

/// All commands of a text at several speeds, variables, long messages, symbols, faces.
#[test]
fn codes_in_texts() {
    let mut list = vec![
        message("\\s[1]ab c\\_d\\c[3]e\\.f\\$g\\xh\\\\i"),
        line("\\s[2]ab c\\_d\\c[3]e\\.f\\$g\\xh\\\\i"),
        line("\\s[7]abc\\<def\\>ghi\\<jkl"),
        line("\\s[18]a\\.b\\s[1]\\>instant"),
        line("more than one page\\"),
        line(""),
        line("$A$b $ $5 100% \\s[\\v[1]]xy\\s[0]z"),
        message("\\>all at once\\!and\\|on"),
        line("\\>end"),
        // Nothing hides the time of these: no button ends them
        message("kill\\^"),
        message("a\\|b\\.c \\s[4]d\\|e\\s[19]f\\.gg\\^"),
        line("\\s[3]ab\\s[1]cde\\_f\\<g\\>hi"),
        message("\\v[1] \\V[\\v[1]]\\C[\\v[1]] \u{e4}\u{f6}\u{fc}"),
        command(EventCommand::MESSAGE_OPTIONS, &[1, 1, 1, 1]),
        text_command(EventCommand::CHANGE_FACE_GRAPHIC, 0, "face", &[3, 1, 1]),
        message("odd"),
        message("even"),
        message(""),
        line(""),
        message("a"),
    ];
    list.extend(choices(1));
    list.push(count(1));
    let game = talk("codes", &database(), list);
    assert!(game.variables.get(1) > 0);
}

#[test]
fn inn() {
    let mut database = database();
    database.terms.inn_a_greeting_1 = "A".into();
    database.terms.inn_a_greeting_3 = "B".into();
    database.terms.inn_a_accept = "C".into();
    database.terms.inn_a_cancel = "D".into();
    // Without enough money the first choice only makes a sound
    let mut list = Vec::new();
    for price in [0, 5] {
        list.extend([
            command(EventCommand::SHOW_INN, &[0, price, 1]),
            command(EventCommand::STAY, &[]),
            count_in(1, 1),
            command(EventCommand::NO_STAY, &[]),
            count_in(1, 2),
            command(EventCommand::END_INN, &[]),
            command(EventCommand::WAIT, &[2]),
        ]);
    }
    let game = talk("inn", &database, list);
    assert!((1..=2).all(|id| game.variables.get(id) > 0));
}

/// Narrow and wide characters take different times. Which ones are wide depends on the
/// encoding of the game.
#[test]
fn character_widths() {
    let database = database();
    for (name, encoding, text) in [
        // Outside of Latin, but narrow in the fonts for western games
        (
            "widths-1252",
            "1252",
            "Wait\u{2026} \u{201c}so\u{201d} \u{20ac}\u{2122} \u{2014} done",
        ),
        // Cyrillic and the ellipsis are wide in Japanese games, halfwidth kana narrow.
        (
            "widths-932",
            "932",
            "ab\u{2026}\u{416}c\u{3042}\u{ff71}\u{ff72}d\u{ff21} e\u{3000}f",
        ),
        // A wide character in the place of a command, then a value
        ("widths-command", "932", "\\\u{3002}\\V[1]abcdef"),
    ] {
        // `\^`: no button, so that the time of the text shows
        let commands = vec![message(&format!("{text}\\^")), count(1)];
        let map = map_with(vec![event(
            1,
            8,
            3,
            EventPage::TRIGGER_AUTO_START,
            commands,
        )]);
        let game = compare_with_original(&Case {
            frames: 200,
            encoding,
            ..Case::new(name, &database, vec![map])
        });
        assert!(game.variables.get(1) > 2);
    }
}

/// The English RPG Maker 2000 has placeholders in these texts. The original stops to look for
/// them after an empty name at the start.
#[test]
fn level_messages_with_placeholders() {
    let mut database = super::state::party_database(2000);
    database.actors[0].name = String::new();
    database.terms.level_up = "%S has reached %U %V!".into();
    database.terms.skill_learned = "%S learned %O!".into();
    let list = vec![
        command(EventCommand::CHANGE_LEVEL, &[0, 0, 0, 0, 5, 1]),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    let trigger = EventPage::TRIGGER_AUTO_START;
    let game = compare_with_original(&Case {
        frames: 400,
        // As early as possible, so that the length of the texts shows
        keys: |frame| match frame % 2 {
            0 => vec![Button::Decision],
            _ => vec![],
        },
        options: &["--engine", "rpg2ke"],
        ..Case::new(
            "level_messages",
            &database,
            vec![map_with(vec![event(1, 8, 3, trigger, list)])],
        )
    });
    assert!(!game.event(0).data.base.active);
}
