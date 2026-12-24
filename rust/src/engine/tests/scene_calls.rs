//! Commands that open a scene, when more than one wants one and while messages are there.

use super::scene_menu::{ENGINES, images, menu_database};
use super::*;
use crate::lcf::EventCommand as C;

const AUTO: i32 = EventPage::TRIGGER_AUTO_START;
const PARALLEL: i32 = EventPage::TRIGGER_PARALLEL;

fn menu() -> EventCommand {
    command(C::OPEN_MAIN_MENU, &[])
}

fn erase() -> EventCommand {
    command(C::ERASE_EVENT, &[])
}

/// A shop that only sells one item to the party, so that one cancel leaves it, with its branches
fn shop() -> Vec<EventCommand> {
    vec![
        command(C::OPEN_SHOP, &[1, 0, 1, 0, 1]),
        command(C::TRANSACTION, &[]),
        count_in(1, 11),
        command(C::NO_TRANSACTION, &[]),
        count_in(1, 12),
        command(C::END_SHOP, &[]),
    ]
}

/// An inn with its branches
fn inn(price: i32) -> Vec<EventCommand> {
    vec![
        command(C::SHOW_INN, &[0, price, 1]),
        command(C::STAY, &[]),
        count_in(1, 13),
        command(C::NO_STAY, &[]),
        count_in(1, 14),
        command(C::END_INN, &[]),
    ]
}

fn message(text: &str) -> EventCommand {
    text_command(C::SHOW_MESSAGE, 0, text, &[])
}

/// Events in a row beside each other, all pictures compared
fn calls<'a>(
    name: &'a str,
    database: &'a Database,
    events: Vec<(i32, Vec<EventCommand>)>,
) -> Case<'a> {
    let events = (1..).zip(events);
    let events = events.map(|(id, (trigger, commands))| event(id, id, 3, trigger, commands));
    Case {
        pixels: Some(2),
        files: images(),
        ..Case::new(name, database, vec![map_with(events.collect())])
    }
}

/// Answers messages and choices, and leaves menus
fn answers(frame: i32) -> Vec<Button> {
    match frame % 80 {
        30 => vec![Button::Decision],
        70 => vec![Button::Cancel],
        _ => vec![],
    }
}

/// While a parallel event talks, the calls of another event wait.
#[test]
fn calls_wait_for_messages() {
    for (ldb_id, options) in ENGINES {
        let database = menu_database(ldb_id);
        let talk = vec![message("Wait for me"), wait(3)];
        let gold = command(C::CHANGE_GOLD, &[0, 0, 5]);
        let mut opens = vec![gold, wait(1), menu(), count(1)];
        opens.extend(shop());
        opens.extend([wait(5), count(2)]);
        opens.extend(inn(0));
        opens.extend([wait(5), count(3)]);
        opens.extend(inn(1));
        opens.extend([wait(5), count(4), erase()]);
        let game = compare_with_original(&Case {
            frames: 700,
            options,
            keys: answers,
            ..calls(
                "calls-wait",
                &database,
                vec![(PARALLEL, talk), (AUTO, opens)],
            )
        });
        // Every call was reached, and nothing bought in the shop
        let counts = [1, 2, 3, 4, 12].map(|id| game.variables.get(id));
        assert_eq!(counts, [1; 5], "{ldb_id}");
        let inns = game.variables.get(13) + game.variables.get(14);
        assert_eq!(inns, 2, "{ldb_id}");
    }
}

/// Parallel events ask for different scenes in one frame: the last one wins, and the events
/// behind it run one command each.
#[test]
fn several_events_call_at_once() {
    let database = menu_database(2003);
    let first = vec![wait(1), menu(), count(1), count(2), erase()];
    let mut second = vec![wait(1), count(3)];
    second.extend(shop());
    second.extend([count(4), erase()]);
    let third = vec![wait(1), count(5), count(6), count(7), erase()];
    let over = vec![wait(20), command(C::GAME_OVER, &[]), count(8), erase()];
    for order in [[0, 1, 2], [1, 0, 2], [2, 1, 0]] {
        let events = [&first, &second, &third];
        let mut events: Vec<_> = order.map(|place| (PARALLEL, events[place].clone())).into();
        events.push((PARALLEL, over.clone()));
        compare_with_original(&Case {
            frames: 400,
            keys: answers,
            ..calls("at-once", &database, events)
        });
    }
    // Common events, then the events of the map
    let mut case_database = database.clone();
    case_database.commonevents = vec![common_event(
        1,
        CommonEvent::TRIGGER_PARALLEL,
        0,
        vec![wait(3), menu(), count(1), wait(30)],
    )];
    let mut opens = vec![wait(3)];
    opens.extend(shop());
    opens.push(erase());
    let title = vec![wait(30), command(C::RETURNTO_TITLE_SCREEN, &[])];
    compare_with_original(&Case {
        frames: 500,
        keys: answers,
        ..calls(
            "common-at-once",
            &case_database,
            vec![(PARALLEL, opens), (PARALLEL, title)],
        )
    });
}

/// The key for the menu when an event wants a scene, and what an event forbids: the menu
/// and saving. The Save entry is gray then.
#[test]
fn menu_key_and_access() {
    for (ldb_id, options) in ENGINES {
        let mut database = menu_database(ldb_id);
        database.system.menu_commands = vec![1, 2, 3, 4, 5];
        let access = |code, allowed| command(code, &[allowed]);
        let mut script = vec![access(C::CHANGE_MAIN_MENU_ACCESS, 0), wait(5)];
        script.extend([
            access(C::CHANGE_MAIN_MENU_ACCESS, 1),
            access(C::CHANGE_SAVE_ACCESS, 0),
            wait(10),
            access(C::CHANGE_SAVE_ACCESS, 1),
            wait(10),
        ]);
        script.extend(shop());
        script.push(erase());
        compare_with_original(&Case {
            frames: 420,
            options,
            // The menu key all the time, and in a menu the way to Save
            keys: |frame| match frame % 48 {
                10 => vec![Button::Cancel],
                18 => vec![Button::Down],
                24 => vec![Button::Down],
                30 => vec![Button::Down],
                36 => vec![Button::Decision],
                42 => vec![Button::Cancel],
                _ => vec![],
            },
            ..calls("menu-access", &database, vec![(PARALLEL, script)])
        });
    }
}

/// An inn of a parallel event writes over a message, and another event wants the menu while
/// the party sleeps.
#[test]
fn inn_of_a_parallel_event() {
    let database = menu_database(2003);
    let talk = vec![message("Long talk"), wait(100)];
    let mut sleep = vec![wait(3), command(C::CHANGE_GOLD, &[0, 0, 50])];
    sleep.extend(inn(10));
    sleep.extend(inn(0));
    sleep.push(erase());
    let menus = vec![wait(12), menu(), wait(9), menu(), erase()];
    let game = compare_with_original(&Case {
        frames: 700,
        keys: answers,
        ..calls(
            "parallel-inn",
            &database,
            vec![(PARALLEL, talk), (PARALLEL, sleep), (PARALLEL, menus)],
        )
    });
    assert_eq!(game.variables.get(13), 2, "slept twice");
}

/// Back to the title from a parallel event, a new game, and the end of the program, which
/// waits for a message
#[test]
fn to_the_title_and_out() {
    let database = menu_database(2003);
    let back = vec![wait(5), command(C::RETURNTO_TITLE_SCREEN, &[]), count(1)];
    let talk = vec![message("Bye"), erase()];
    let end = vec![wait(1), command(C::EXIT_GAME, &[]), count(2)];
    for (name, events) in [
        ("to-title", vec![(PARALLEL, back)]),
        ("exit", vec![(PARALLEL, talk), (PARALLEL, end)]),
    ] {
        compare_with_original(&Case {
            frames: 400,
            title: true,
            options: &["--engine", "rpg2k3e"],
            keys: |frame| match frame % 40 {
                30 => vec![Button::Decision],
                _ => vec![],
            },
            ..calls(name, &database, events)
        });
    }
}

/// Cancel leaves most scenes. Where it only takes a letter of a name, "Done" follows.
fn leaves_every_scene(frame: i32) -> Vec<Button> {
    match frame % 48 {
        10 => vec![Button::Cancel],
        24 => vec![Button::Left],
        30 => vec![Button::Up],
        36 => vec![Button::Decision],
        _ => vec![],
    }
}

/// Commands for scenes of different kinds in one frame, each of them first and last once
#[test]
fn every_scene_at_once() {
    let database = menu_database(2003);
    let calls_once =
        |command: EventCommand, variable| vec![wait(1), command, count(variable), erase()];
    let save = calls_once(command(C::OPEN_SAVE_MENU, &[]), 1);
    let name = calls_once(command(C::ENTER_HERO_NAME, &[1, 0, 1]), 2);
    let load = calls_once(command(C::OPEN_LOAD_MENU, &[]), 3);
    let opens = calls_once(menu(), 4);
    let events = [save, name, load, opens];
    for order in [[0, 1, 2, 3], [3, 0, 1, 2], [2, 3, 0, 1], [1, 2, 3, 0]] {
        let events = order.map(|place| (PARALLEL, events[place].clone()));
        let game = compare_with_original(&Case {
            frames: 250,
            options: &["--engine", "rpg2k3e"],
            keys: leaves_every_scene,
            ..calls("every-scene", &database, events.into())
        });
        let counts = [1, 2, 3, 4].map(|id| game.variables.get(id));
        assert_eq!(counts, [1; 4], "{order:?}");
    }
}
