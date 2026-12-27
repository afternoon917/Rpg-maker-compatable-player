//! Events that reach the 10000 commands of a frame, and what happens at that moment.

use super::interpreter::Numbers;
use super::maniac_pictures::random_games;
use super::*;
use crate::engine::scene_battle::testing::{Start, battle, battle_database, page};
use EventCommand as C;

/// Commands in one frame
const LIMIT: usize = 10_000;

fn comments(count: usize) -> Vec<C> {
    vec![command(C::COMMENT, &[]); count]
}

/// Events that are exactly as long as a frame allows, one shorter or a little longer: alone, as
/// two that start in the same frame, and next to parallel ones, which count for themselves.
#[test]
fn events_as_long_as_a_frame() {
    for length in LIMIT - 2..=LIMIT + 2 {
        let commands = |variable| [comments(length - 1), vec![count(variable)]].concat();
        let start = |id, variable| {
            let mut commands = commands(variable);
            // Not again in the next frame
            commands[0] = command(C::ERASE_EVENT, &[]);
            event(id, id, 3, EventPage::TRIGGER_AUTO_START, commands)
        };
        let mut database = database();
        let trigger = CommonEvent::TRIGGER_PARALLEL;
        database.commonevents = vec![common_event(1, trigger, 0, commands(1))];
        let events = vec![
            start(1, 2),
            event(2, 2, 3, EventPage::TRIGGER_PARALLEL, commands(3)),
            start(3, 4),
        ];
        let game = compare_with_original(&Case {
            frames: 20,
            ..Case::new(&format!("long-{length}"), &database, vec![map_with(events)])
        });
        assert_eq!([2, 4].map(|id| game.variables.get(id)), [1, 1]);
        let turns = [1, 3].map(|id| game.variables.get(id));
        // The turn that ends the event counts, too
        let is_split = length >= LIMIT;
        assert!(
            turns.iter().all(|turns| is_split == (*turns < 15)),
            "{turns:?}"
        );
    }
}

/// A common event that calls itself: the last depth that is allowed, and one more, which ends
/// the game. With 10 commands for each call the frame is over on the way or at the end.
#[test]
fn events_that_call_themselves() {
    for (depth, before, behind) in [
        (999, 0, 0),
        (1000, 0, 0),
        (999, 0, 4),
        (999, 0, 5),
        (999, 0, 6),
        (1000, 8, 0),
        (700, 20, 20),
    ] {
        let call = |indent| text_command(C::CALL_EVENT, indent, "", &[0, 1]);
        let mut database = database();
        let commands = [
            vec![count(1)],
            comments(before),
            vec![
                command(C::CONDITIONAL_BRANCH, &[1, 1, 0, depth, 2, 0]),
                call(1),
                command(C::END_BRANCH, &[]),
                count(2),
            ],
            comments(behind),
        ];
        database.commonevents = vec![common_event(1, 0, 0, commands.concat())];
        for trigger in [EventPage::TRIGGER_AUTO_START, EventPage::TRIGGER_PARALLEL] {
            let commands = vec![call(0), count(3), command(C::ERASE_EVENT, &[])];
            let map = map_with(vec![event(1, 5, 5, trigger, commands)]);
            let game = compare_with_original(&Case {
                frames: 20,
                ..Case::new("itself", &database, vec![map])
            });
            // The event that calls first is one of the 1000
            assert_eq!(game.report.error.is_some(), depth > 999, "{depth}");
        }
    }
}

/// Commands that call, end, erase or change events, wait, stop for the scene or go back
fn turns(numbers: &mut Numbers, callable: i32) -> Vec<C> {
    let mut commands = vec![command(C::LABEL, &[1])];
    let mut indent = 0;
    for _ in 0..numbers.between(3, 16) {
        let id = numbers.between(1, 4);
        let mut next = match numbers.below(24) {
            0..=4 => count(10 + id),
            5 | 6 => command(C::COMMENT, &[]),
            7..=9 if id > callable => command(C::CALL_EVENT, &[0, id]),
            10 if callable == 0 => command(C::CALL_EVENT, &[1, id, numbers.between(1, 2)]),
            11 | 12 => command(C::CONTROL_SWITCHES, &[0, id, id, 2]),
            13 => command(C::ERASE_EVENT, &[]),
            14 => command(C::END_EVENT_PROCESSING, &[]),
            15 => wait(id - 1),
            16 if id == 1 => command(C::JUMP_TO_LABEL, &[1]),
            17 => {
                commands.push(text_command(C::LOOP, indent, "", &[]));
                indent += 1;
                count(20)
            }
            18 if id == 1 => text_command(C::SHOW_MESSAGE, 0, "Text", &[]),
            19 => command(C::KEY_INPUT_PROC, &[30, id % 2, 1, 1, 1, 0, 0, 0, 0, 0]),
            20 | 21 => {
                let kind = numbers.between(1, 5);
                let to = numbers.between(0, 5);
                let change = match kind {
                    // A new event, or one in the place of another, maybe of this one
                    1 | 2 => {
                        let clone = [0, 0, 0, id, 0, 9, 0, 9, 0, to, 0, 0];
                        command(C::EASYRPG_CLONE_MAP_EVENT, &clone)
                    }
                    3 => command(C::EASYRPG_DESTROY_MAP_EVENT, &[0, to]),
                    4 => command(C::SET_VEHICLE_LOCATION, &[-1, 0, 1, 5, 5]),
                    _ => command(C::TELEPORT, &[1, 6, 6, 0]),
                };
                // Without an end the original would hang or have no stack left
                let is_first = command(C::CONDITIONAL_BRANCH, &[1, 40 + kind, 0, 3, 4, 0]);
                commands.push(C { indent, ..is_first });
                for command in [count(40 + kind), change] {
                    let indent = indent + 1;
                    commands.push(C { indent, ..command });
                }
                command(C::END_BRANCH, &[])
            }
            22 if id == 1 => command(C::OPEN_MAIN_MENU, &[]),
            _ => comments(1).remove(0),
        };
        next.indent = indent;
        commands.push(next);
        if indent > 0 && numbers.below(3) > 0 {
            if numbers.below(4) > 0 {
                commands.push(text_command(C::BREAK_LOOP, indent, "", &[]));
            }
            indent -= 1;
            commands.push(text_command(C::END_LOOP, indent, "", &[]));
        }
    }
    for indent in (0..indent).rev() {
        commands.push(text_command(C::BREAK_LOOP, indent + 1, "", &[]));
        commands.push(text_command(C::END_LOOP, indent, "", &[]));
    }
    commands
}

/// All kinds of events with [`turns`], often a few commands before the end of the frame.
#[test]
fn commands_at_the_end_of_a_frame() {
    for seed in random_games() {
        let mut numbers = Numbers(seed as u32);
        let numbers = &mut numbers;
        let mut commands = |callable| {
            let length = match numbers.below(3) {
                0 => 0,
                _ => LIMIT - numbers.below(20) as usize,
            };
            [comments(length), turns(numbers, callable)].concat()
        };
        let mut database = database();
        database.commonevents = (1..=4)
            .map(|id| {
                let trigger = [
                    0,
                    CommonEvent::TRIGGER_PARALLEL,
                    CommonEvent::TRIGGER_AUTOMATIC,
                    0,
                ];
                common_event(id, trigger[id as usize - 1], id % 3, commands(id))
            })
            .collect();
        let events = (1..=4).map(|id| {
            let trigger = match id % 2 {
                0 => EventPage::TRIGGER_AUTO_START,
                _ => EventPage::TRIGGER_PARALLEL,
            };
            let mut event = event(id, 2 * id, 3, trigger, commands(0));
            let mut second = event.pages[0].clone();
            second.id = 2;
            second.condition.flags.switch_a = true;
            second.condition.switch_a_id = id;
            second.event_commands = commands(0);
            event.pages.push(second);
            event
        });
        let map = map_with(events.collect());
        compare_with_original(&Case {
            frames: 40,
            keys: taps,
            options: &["--patch-easyrpg"],
            ..Case::new(&format!("limit-{seed}"), &database, vec![map])
        });
    }
}

/// Events of a troop: the battle can be won by one of their commands, or in the frame after it.
#[test]
fn events_of_a_battle_at_the_end_of_a_frame() {
    let kill = |id| command(C::CHANGE_MONSTER_HP, &[id, 1, 0, 9999, 1]);
    for (number, battle_type) in (0..4).zip([0, 1, 2, 0]) {
        for length in [LIMIT - 2, LIMIT - 1, LIMIT, 5] {
            let mut database = battle_database(battle_type);
            if number == 3 {
                database.system.ldb_id = 2000;
            }
            let commands = [
                comments(length - 1),
                vec![
                    count(1),
                    kill(0),
                    kill(1),
                    count(2),
                    kill(2),
                    count(3),
                    wait(3),
                    count(4),
                ],
            ];
            let pages = vec![page(0, commands.concat()), page(1, commands.concat())];
            database.troops[0].pages = (1..)
                .zip(pages)
                .map(|(id, page)| crate::lcf::TroopPage { id, ..page })
                .collect();
            let start = Start {
                frames: 400,
                ..Default::default()
            };
            battle(&format!("troop-{number}-{length}"), &database, start);
        }
    }
}
