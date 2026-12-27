//! Order of what the scenes do.

use super::*;
use crate::engine::game::Game;
use crate::probe::play::{self, Layers};

/// Plays a game that crashes the original.
fn play_only_here(case: &Case, frames: i32) -> Game {
    let folder = TestFolder::new(case.name);
    write_game(&folder.0, case);
    let path = folder.0.to_str().unwrap();
    let arguments = [&["--project-path", path, "--new-game"], case.options].concat();
    let arguments: Vec<_> = arguments.into_iter().map(String::from).collect();
    let mut game = play::load(&arguments).unwrap_or_else(|(_, error)| panic!("{error}"));
    play::play(&mut game, frames, Layers::default(), |_, _, _, _| {});
    game
}

/// Two maps that send the party to each other before they are visible.
#[test]
fn teleports_without_end() {
    let to = |map_id| {
        let commands = vec![command(EventCommand::TELEPORT, &[map_id, 1, 1])];
        map_with(vec![event(1, 8, 3, EventPage::TRIGGER_PARALLEL, commands)])
    };
    let database = database();
    let case = Case::new("endless", &database, vec![to(2), to(1)]);
    assert!(play_only_here(&case, 200).report.error.is_some());
}

/// A saved game in which the next command loads it
#[test]
fn loads_without_end() {
    let commands = vec![
        command(EventCommand::MANIAC_SAVE, &[0, 1, 0, 0]),
        command(EventCommand::MANIAC_LOAD, &[0, 1]),
    ];
    let trigger = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
    let database = database();
    let case = Case {
        options: &["--patch-maniac"],
        ..Case::new("endless-loads", &database, vec![map])
    };
    assert!(play_only_here(&case, 200).report.error.is_some());
}

/// An event with a copy in its place, which begins anew
#[test]
fn copies_without_end() {
    let clone = &[0, 0, 0, 1, 0, 5, 0, 5, 0, 1, 0, 0];
    let commands = vec![command(EventCommand::EASYRPG_CLONE_MAP_EVENT, clone)];
    let trigger = EventPage::TRIGGER_PARALLEL;
    let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
    let database = database();
    let case = Case {
        options: &["--patch-easyrpg"],
        ..Case::new("endless-copies", &database, vec![map])
    };
    assert!(play_only_here(&case, 200).report.error.is_some());
}

/// Thousands of commands in one frame that the scene does between two parts of an event
#[test]
fn many_operations_in_a_frame() {
    use EventCommand as C;
    let destroy = command(C::EASYRPG_DESTROY_MAP_EVENT, &[0, 77]);
    let teleport = |map_id| command(C::SET_VEHICLE_LOCATION, &[-1, 0, map_id, 5, 5]);
    let loop_of = |mut commands: Vec<EventCommand>, times| {
        commands.push(count(1));
        for command in &mut commands {
            command.indent = 1;
        }
        let leave = [
            command(C::CONDITIONAL_BRANCH, &[1, 1, 0, times, 1, 0]),
            command(C::BREAK_LOOP, &[]),
            command(C::END_BRANCH, &[]),
        ];
        commands.extend((0..).zip(leave).map(|(number, mut command)| {
            command.indent = 1 + number % 2;
            command
        }));
        let begin = vec![set_variable(1, 0), command(C::LOOP, &[])];
        [begin, commands, vec![command(C::END_LOOP, &[])]].concat()
    };
    let database = database();
    let trigger = EventPage::TRIGGER_AUTO_START;
    for (name, commands, times) in [
        ("operations", vec![destroy], 2500),
        ("quick-teleports", vec![teleport(1), teleport(2)], 100),
    ] {
        let commands = [loop_of(commands, times), vec![count(2), wait(1)]].concat();
        let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
        let game = compare_with_original(&Case {
            options: &["--patch-easyrpg"],
            frames: 40,
            ..Case::new(name, &database, vec![map.clone(), map])
        });
        assert_eq!(game.variables.get(1), times, "{name}");
        assert!(game.variables.get(2) > 1, "{name}");
    }
}

/// Two commands for other scenes in one frame, also when the screen is dark already.
#[test]
fn two_scenes_in_a_frame() {
    let battle = command(
        EventCommand::ENEMY_ENCOUNTER,
        &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    let shop = command(EventCommand::OPEN_SHOP, &[0, 0, 0, 0, 1]);
    let teleport = command(EventCommand::TELEPORT, &[2, 5, 5]);
    let game_over = command(EventCommand::GAME_OVER, &[]);
    let title = command(EventCommand::RETURNTO_TITLE_SCREEN, &[]);
    let pairs = [
        ([&battle, &teleport], "Battle"),
        ([&teleport, &battle], "Battle"),
        ([&teleport, &title], "Map"),
        ([&game_over, &shop], "Gameover"),
    ];
    let mut database = database();
    database.troops = vec![Default::default()];
    database.troops[0].id = 1;
    for (number, (pair, scene)) in pairs.into_iter().enumerate() {
        database.system.battle_start_fadeout = number as i32 + 1;
        let mut commands = vec![command(EventCommand::WAIT, &[2])];
        if number % 2 == 1 {
            commands.push(command(EventCommand::ERASE_SCREEN, &[2]));
        }
        commands.extend(pair.map(Clone::clone));
        commands.push(command(EventCommand::ERASE_EVENT, &[]));
        let map = map_with(vec![event(
            1,
            8,
            3,
            EventPage::TRIGGER_AUTO_START,
            commands,
        )]);
        let maps = vec![map, map_with(vec![])];
        let game = compare_with_original(&Case {
            frames: 60,
            ..Case::new(&format!("two-scenes-{number}"), &database, maps)
        });
        assert_eq!(scene_at_end(&game), scene, "{number}");
    }
}

/// `RPG_RT.ini` can set the size of the screen: 217 is not a multiple of the 4 pixels of a
/// block. The original crashes if the map scrolls on a screen without lines.
#[test]
fn sizes_of_the_screen() {
    let commands = vec![
        command(EventCommand::PAN_SCREEN, &[2, 1, 4, 6, 1]),
        command(EventCommand::ERASE_SCREEN, &[1]),
        command(EventCommand::SHOW_SCREEN, &[1]),
        command(EventCommand::ERASE_SCREEN, &[2]),
        command(EventCommand::SHOW_SCREEN, &[3]),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    let trigger = EventPage::TRIGGER_AUTO_START;
    let map = map_of_size(70, 60, vec![event(1, 8, 3, trigger, commands)]);
    let database = database();
    let case = |width, height| {
        let ini = format!("[RPG_RT]\nWinW={width}\nWinH={height}\n[EasyRPG]\nEncoding=1252\n");
        Case {
            files: vec![("RPG_RT.ini", ini.into_bytes())],
            ..Case::new("sizes", &database, vec![map.clone()])
        }
    };
    assert_eq!(compare_with_original(&case(217, 720)).report.error, None);
    assert_eq!(compare_with_original(&case(853, 480)).report.error, None);
    assert!(
        compare_with_original(&case(-300, 240))
            .report
            .error
            .is_some()
    );
    assert_eq!(play_only_here(&case(320, 0), 200).report.error, None);
    let game = play_only_here(&case(i32::MAX, i32::MAX), 200);
    assert!(game.report.error.is_some());
}
