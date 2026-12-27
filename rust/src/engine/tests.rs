//! Tests of several parts together.

mod battlers;
mod battlers_random;
mod characters;
mod command_limit;
mod damaged;
mod drawing;
mod drawing_effects;
mod drawing_map;
mod drawing_windows;
mod dynrpg;
mod dynrpg_drawing;
mod events;
mod expressions;
mod flow;
mod fonts;
mod interpreter;
mod maniac_pictures;
mod map_screen;
mod messages;
mod patch_battle;
mod patch_system;
mod rtp;
mod saves;
mod scene_calls;
mod scene_debug;
mod scene_equip;
mod scene_item;
mod scene_menu;
mod scene_name;
mod scene_order;
mod scene_settings;
mod scene_shop;
mod scene_status;
mod scenes;
mod seams;
mod sound;
mod state;
mod strings;
mod translations;
mod world;

use super::game::CharId;
use super::input::Button;
use super::testing::*;
use crate::lcf::{self, CommonEvent, Database, Event, EventCommand, EventPage, MoveCommand};

/// The interpreter of an event changes a variable, waits, moves another event and erases
/// the event it belongs to.
#[test]
fn parallel_event_moves_another_one_and_erases_itself() {
    let commands = vec![
        set_variable(1, 7),
        wait(1),
        command(
            EventCommand::MOVE_EVENT,
            &[2, 8, 0, 1, MoveCommand::MOVE_RIGHT, MoveCommand::MOVE_DOWN],
        ),
        command(EventCommand::ERASE_EVENT, &[]),
        set_variable(2, 1),
    ];
    let events = vec![
        event(1, 3, 3, EventPage::TRIGGER_PARALLEL, commands),
        event(2, 5, 5, EventPage::TRIGGER_ACTION, Vec::new()),
    ];
    let game = compare_with_original(&Case {
        frames: 80,
        ..Case::new("parallel_event", &database(), vec![map_with(events)])
    });
    assert_eq!([1, 2].map(|id| game.variables.get(id)), [7, 0]);
    assert!(!game.event(0).data.base.active, "erased");
    let moved = game.character(CharId::Event(1));
    assert_eq!((moved.position_x, moved.position_y), (6, 6));
    assert!(!moved.move_route_overwrite);
}

/// Movement of many events that get in each other's way: random numbers, jumps, speeds,
/// pages that change with a switch, a foreground event and a parallel common event.
#[test]
fn crowd_is_like_in_the_original() {
    let mut events = Vec::new();
    let types = [
        EventPage::MOVE_TYPE_RANDOM,
        EventPage::MOVE_TYPE_VERTICAL,
        EventPage::MOVE_TYPE_HORIZONTAL,
        EventPage::MOVE_TYPE_TOWARD,
        EventPage::MOVE_TYPE_AWAY,
        EventPage::MOVE_TYPE_CUSTOM,
    ];
    for id in 1..=36 {
        let (x, y) = (3 + id % 6 * 2, 2 + id / 6 * 2);
        let mut event = event(id, x, y, EventPage::TRIGGER_ACTION, Vec::new());
        let page = &mut event.pages[0];
        page.move_type = types[id as usize % types.len()];
        page.move_frequency = 3 + id % 6;
        page.move_speed = 1 + id % 6;
        page.animation_type = id % 6;
        page.layer = id % 3;
        page.move_route.repeat = id % 4 != 0;
        page.move_route.skippable = id % 5 != 0;
        page.move_route.move_commands = [
            MoveCommand::MOVE_RANDOM,
            MoveCommand::BEGIN_JUMP,
            MoveCommand::MOVE_RIGHT,
            MoveCommand::MOVE_DOWNRIGHT,
            MoveCommand::END_JUMP,
            MoveCommand::WAIT,
            MoveCommand::TURN_90_DEGREE_RANDOM,
            MoveCommand::MOVE_FORWARD,
            MoveCommand::MOVE_TOWARDS_HERO,
            MoveCommand::FACE_AWAY_FROM_HERO,
            MoveCommand::INCREASE_MOVEMENT_SPEED,
            MoveCommand::MOVE_UPLEFT,
        ]
        .map(move_command)
        .to_vec();
        if id % 3 == 0 {
            let mut second = event.pages[0].clone();
            second.id = 2;
            second.condition.flags.switch_a = true;
            second.condition.switch_a_id = 1;
            second.move_type = EventPage::MOVE_TYPE_RANDOM;
            second.character_direction = 1;
            event.pages.push(second);
        }
        events.push(event);
    }
    let start = vec![
        command(EventCommand::WAIT, &[8]),
        command(EventCommand::CONTROL_SWITCHES, &[0, 1, 1, 0]),
        command(EventCommand::MOVE_EVENT, &[10001, 6, 1, 1, 8, 8, 10]),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    events.push(event(40, 19, 14, EventPage::TRIGGER_AUTO_START, start));

    let mut database = database();
    database.commonevents = vec![CommonEvent {
        id: 1,
        trigger: EventPage::TRIGGER_PARALLEL,
        event_commands: vec![
            // Variable 2 gets a random number from 1 to 100, variable 1 their sum
            command(EventCommand::CONTROL_VARS, &[0, 2, 2, 0, 3, 1, 100]),
            command(EventCommand::CONTROL_VARS, &[0, 1, 1, 1, 1, 2, 0]),
            command(EventCommand::WAIT, &[2]),
        ],
        ..Default::default()
    }];
    let map = map_with(events);
    let game = compare_with_original(&Case {
        frames: 1000,
        ..Case::new("crowd", &database, vec![map.clone()])
    });
    assert!(game.switches.get(1));
    database.system.ldb_id = 2000;
    compare_with_original(&Case {
        frames: 1000,
        ..Case::new("crowd_2000", &database, vec![map])
    });
}

/// The player walks through a crowd on a larger map: scrolling, bumping, touching events
/// and talking to them, encounters are off.
#[test]
fn walk_is_like_in_the_original() {
    let triggers = [
        EventPage::TRIGGER_ACTION,
        EventPage::TRIGGER_TOUCHED,
        EventPage::TRIGGER_COLLISION,
    ];
    let mut events = Vec::new();
    for id in 1..=30 {
        let (x, y) = (id * 7 % 39, id * 11 % 29);
        let commands = vec![count(id), wait(1)];
        let mut event = event(id, x, y, triggers[id as usize % 3], commands);
        event.pages[0].move_type = id % 3;
        event.pages[0].layer = id % 2;
        event.pages[0].move_frequency = 6;
        events.push(event);
    }
    let map = map_of_size(40, 30, events);
    let keys = |frame: i32| {
        let directions = [
            Button::Right,
            Button::Down,
            Button::Right,
            Button::Down,
            Button::Left,
            Button::Up,
        ];
        let mut buttons = vec![directions[(frame / 130) as usize % 6]];
        if frame % 40 < 5 {
            buttons.push(directions[(frame / 40) as usize % 6]);
        }
        if frame % 16 == 0 {
            buttons.push(Button::Decision);
        }
        buttons
    };
    let game = compare_with_original(&Case {
        frames: 3000,
        keys,
        ..Case::new("walk", &database(), vec![map])
    });
    let talked: i32 = (1..=30).map(|id| game.variables.get(id)).sum();
    assert!(talked > 3, "{talked} events were met");
}
