//! Commands for characters, the system and other scenes.

use super::*;
use std::io::Write;

use EventCommand as C;
use EventPage as P;

/// The commands with a frame after each, so that the trace shows what every one does
fn slowly(commands: Vec<EventCommand>) -> Vec<EventCommand> {
    let wait = || command(C::WAIT, &[0]);
    let mut slow: Vec<_> = commands.into_iter().flat_map(|c| [c, wait()]).collect();
    slow.push(command(C::ERASE_EVENT, &[]));
    slow
}

/// Event 1 at 19, 14 runs these once
fn script(commands: Vec<EventCommand>) -> Event {
    event(1, 19, 14, P::TRIGGER_AUTO_START, slowly(commands))
}

fn named(code: i32, name: &str, parameters: &[i32]) -> EventCommand {
    text_command(code, 0, name, parameters)
}

fn set_variable(id: i32, value: i32) -> EventCommand {
    command(C::CONTROL_VARS, &[0, id, id, 0, 0, value, 0])
}

fn database_of(ldb_id: i32) -> Database {
    let mut database = database();
    database.system.ldb_id = ldb_id;
    database
}

/// Every command that changes what the system remembers
#[test]
fn system_commands() {
    let music = |name: &str| lcf::Music {
        name: name.into(),
        ..Default::default()
    };
    let sound = |name: &str| lcf::Sound {
        name: name.into(),
        ..Default::default()
    };
    let mut database = database();
    let system = &mut database.system;
    system.battle_music = music("fight");
    system.inn_music = music("sleep");
    system.cursor_se = sound("tick");
    system.item_se = sound("drink");
    system.transition_out = 3;
    system.transition_in = 4;

    let mut commands = vec![
        // With values that are out of range
        named(C::PLAY_BGM, "song", &[20000, 150, 5, -3]),
        command(C::MEMORIZE_BGM, &[]),
        named(C::PLAY_BGM, "song", &[5, 40, 120, 30]),
        command(C::FADE_OUT_BGM, &[500]),
        named(C::PLAY_BGM, "song", &[5, 40, 120, 30]),
        named(C::PLAY_BGM, "(OFF)", &[0, 100, 100, 50]),
        command(C::PLAY_MEMORIZED_BGM, &[]),
        named(C::PLAY_BGM, "(none)", &[0, 100, 100, 50]),
        named(C::PLAY_BGM, "", &[0, 100, 100, 50]),
        named(C::PLAY_SOUND, "boom", &[50, 100, 50]),
        named(C::PLAY_SOUND, "(OFF)", &[50, 100, 50]),
    ];
    for context in -1..8 {
        let name = format!("bgm{context}");
        commands.push(named(
            C::CHANGE_SYSTEM_BGM,
            &name,
            &[context, 1, 90, 110, 40],
        ));
    }
    for context in -1..13 {
        let name = format!("se{context}");
        commands.push(named(C::CHANGE_SYSTEM_SFX, &name, &[context, 90, 110, 40]));
    }
    // The values of the database are not saved
    let default = [1, 0, 100, 100, 50];
    commands.push(named(C::CHANGE_SYSTEM_BGM, "fight", &default));
    commands.push(named(C::CHANGE_SYSTEM_BGM, "sleep", &[2, 0, 100, 100, 50]));
    commands.push(named(C::CHANGE_SYSTEM_SFX, "tick", &[0, 100, 100, 50]));
    commands.push(named(C::CHANGE_SYSTEM_SFX, "drink", &[11, 100, 100, 50]));
    commands.push(named(C::CHANGE_SYSTEM_GRAPHICS, "windows", &[1, 1]));
    commands.push(named(C::CHANGE_SYSTEM_GRAPHICS, "", &[0, 0]));
    for which in 0..6 {
        commands.push(command(C::CHANGE_SCREEN_TRANSITIONS, &[which, which + 5]));
    }
    commands.push(command(C::CHANGE_SCREEN_TRANSITIONS, &[0, 3]));
    commands.push(command(C::CHANGE_SCREEN_TRANSITIONS, &[1, 4]));
    for code in [
        C::CHANGE_TELEPORT_ACCESS,
        C::CHANGE_ESCAPE_ACCESS,
        C::CHANGE_SAVE_ACCESS,
        C::CHANGE_MAIN_MENU_ACCESS,
    ] {
        commands.push(command(code, &[0]));
        commands.push(command(code, &[1]));
        commands.push(command(code, &[0]));
    }
    // Commands of RPG Maker 2003 English and of movies, which do nothing here
    commands.push(command(C::OPEN_LOAD_MENU, &[]));
    commands.push(command(C::TOGGLE_ATB_MODE, &[]));
    commands.push(command(C::TOGGLE_FULLSCREEN, &[]));
    commands.push(command(C::OPEN_VIDEO_OPTIONS, &[]));
    commands.push(named(C::PLAY_MOVIE, "film", &[0, 1, 2, 320, 240]));
    commands.push(command(C::END_BATTLE, &[]));
    commands.push(command(C::END_SHOP, &[]));
    commands.push(command(C::ENTER_HERO_NAME, &[99, 0, 0]));
    commands.push(set_variable(1, 1));

    for ldb_id in [2000, 2003] {
        database.system.ldb_id = ldb_id;
        let game = compare_with_original(&Case {
            frames: 200,
            ..Case::new(
                "system",
                &database,
                vec![map_with(vec![script(commands.clone())])],
            )
        });
        assert_eq!(game.variables.get(1), 1);
    }
}

#[test]
fn teleport_and_escape_targets() {
    let add = |map_id, x, switch_id| {
        let switch_on = i32::from(switch_id != 0);
        command(
            C::TELEPORT_TARGETS,
            &[0, map_id, x, x + 1, switch_on, switch_id],
        )
    };
    let commands = vec![
        command(C::ESCAPE_TARGET, &[2, 3, 4, 1, 7]),
        add(3, 1, 0),
        add(1, 2, 5),
        add(2, 3, 0),
        add(2, 4, 6),
        command(C::TELEPORT_TARGETS, &[1, 1, 0, 0, 0, 0]),
        command(C::TELEPORT_TARGETS, &[1, 9, 0, 0, 0, 0]),
        command(C::ESCAPE_TARGET, &[5, 6, 7, 0, 0]),
        add(1, 8, 0),
    ];
    let game = compare_with_original(&Case::new(
        "targets",
        &database(),
        vec![map_with(vec![script(commands)])],
    ));
    let maps: Vec<i32> = game.targets.teleports.iter().map(|t| t.map_id).collect();
    assert_eq!(maps, [1, 2, 3]);
}

/// Events that stay, walk and turn, and the party, a boat and a ship on map 1; an airship
/// on map 2
fn characters_case<'a>(
    name: &'a str,
    database: &'a Database,
    commands: Vec<EventCommand>,
) -> Case<'a> {
    let mut walker = event(2, 5, 5, P::TRIGGER_ACTION, Vec::new());
    walker.pages[0].move_type = P::MOVE_TYPE_RANDOM;
    walker.pages[0].move_frequency = 7;
    let still = event(3, 8, 3, P::TRIGGER_ACTION, Vec::new());
    let map = map_with(vec![script(commands), walker, still]);
    let other = map_with(vec![event(1, 1, 1, P::TRIGGER_ACTION, Vec::new())]);
    let mut case = Case {
        frames: 600,
        ..Case::new(name, database, vec![map, other])
    };
    let start = &mut case.tree.start;
    (start.party_x, start.party_y) = (10, 7);
    (start.boat_map_id, start.boat_x, start.boat_y) = (1, 3, 9);
    (start.ship_map_id, start.ship_x, start.ship_y) = (1, 12, 9);
    (start.airship_map_id, start.airship_x, start.airship_y) = (2, 6, 6);
    case
}

#[test]
fn flash_and_movement() {
    let flash = |id, wait| command(C::FLASH_SPRITE, &[id, 31, 20, 10, 25, 3, wait]);
    let route = |id, repeat, moves: &[i32]| {
        let parameters = [&[id, 8, repeat, 1], moves].concat();
        command(C::MOVE_EVENT, &parameters)
    };
    let steps = [MoveCommand::MOVE_LEFT, MoveCommand::MOVE_DOWN];
    let proceed = || command(C::PROCEED_WITH_MOVEMENT, &[]);
    let commands = vec![
        flash(10001, 0),
        flash(2, 1),
        flash(10002, 0),
        flash(10005, 1),
        flash(99, 1),
        command(C::FLASH_SPRITE, &[3, 1, 2, 3, 4, 0, 1]),
        route(3, 0, &steps),
        route(10001, 0, &steps),
        proceed(),
        set_variable(1, 1),
        route(3, 1, &steps),
        route(2, 1, &steps),
        command(C::WAIT, &[3]),
        command(C::HALT_ALL_MOVEMENT, &[]),
        proceed(),
        set_variable(1, 2),
        command(C::PLAYER_VISIBILITY, &[0]),
        route(
            10001,
            0,
            &[MoveCommand::WALK_EVERYWHERE_ON, MoveCommand::WAIT],
        ),
        command(C::PLAYER_VISIBILITY, &[1]),
        command(C::WAIT, &[5]),
    ];
    for ldb_id in [2000, 2003] {
        let database = database_of(ldb_id);
        let case = characters_case("movement", &database, commands.clone());
        let game = compare_with_original(&case);
        assert_eq!(game.variables.get(1), 2);
    }
}

#[test]
fn locations_and_vehicles() {
    let place = |id, x, y, direction| command(C::CHANGE_EVENT_LOCATION, &[id, 0, x, y, direction]);
    let trade = |a, b| command(C::TRADE_EVENT_LOCATIONS, &[a, b]);
    let graphic = |vehicle, index| named(C::CHANGE_VEHICLE_GRAPHIC, "horse", &[vehicle, index]);
    let commands = vec![
        graphic(0, 1),
        graphic(1, 2),
        graphic(2, 3),
        graphic(3, 4),
        place(2, 7, 7, 1),
        place(3, 9, 4, 2),
        place(3, 9, 5, 3),
        place(3, 9, 6, 4),
        place(3, 9, 7, 0),
        set_variable(2, 4),
        set_variable(3, 6),
        command(C::CHANGE_EVENT_LOCATION, &[3, 1, 2, 3, 1]),
        command(C::CHANGE_EVENT_LOCATION, &[99, 0, 1, 1, 0]),
        place(10001, 4, 4, 2),
        place(10002, 13, 2, 3),
        place(10004, 2, 2, 1),
        trade(2, 3),
        trade(10001, 3),
        trade(10005, 10001),
        trade(10002, 2),
        trade(10003, 10001),
        trade(99, 2),
        trade(3, 99),
        // A vehicle that is elsewhere goes there with the other one
        trade(10004, 3),
        trade(3, 10004),
        command(C::SET_VEHICLE_LOCATION, &[2, 0, 1, 10, 8]),
        command(C::CHANGE_EVENT_LOCATION, &[10001, 0, 10, 8, 0]),
        command(C::ENTER_EXIT_VEHICLE, &[]),
        // While it boards, the party goes through everything
        command(C::PLAYER_VISIBILITY, &[1]),
        command(C::WAIT, &[20]),
        // The airship follows the party
        trade(10001, 10003),
        trade(2, 10001),
        trade(10004, 2),
        command(C::SET_VEHICLE_LOCATION, &[2, 0, 1, 3, 3]),
        command(C::WAIT, &[5]),
        command(C::ENTER_EXIT_VEHICLE, &[]),
        command(C::WAIT, &[20]),
        set_variable(1, 1),
    ];
    for ldb_id in [2000, 2003] {
        let database = database_of(ldb_id);
        let case = characters_case("locations", &database, commands.clone());
        let game = compare_with_original(&case);
        assert_eq!(game.variables.get(1), 1);
    }
}

/// Trading places with a vehicle on another map takes the party there
#[test]
fn trade_to_another_map() {
    for (name, ids) in [
        ("trade_away", [10001, 10004]),
        ("trade_back", [10004, 10001]),
    ] {
        let database = database();
        let commands = vec![command(C::TRADE_EVENT_LOCATIONS, &ids)];
        let game = compare_with_original(&characters_case(name, &database, commands));
        assert_eq!(game.map_id(), 2);
    }
}

/// The original goes on with freed memory here, so there is nothing to compare with
#[test]
fn trade_from_the_interpreter_of_an_event() {
    let ids = [10001, 10004];
    let commands = vec![command(C::TRADE_EVENT_LOCATIONS, &ids), count(1)];
    let parallel = event(1, 0, 0, P::TRIGGER_PARALLEL, commands);
    let mut game = game(vec![parallel]);
    let airship = &mut game.map.vehicles[2].data.base;
    (airship.map_id, airship.position_x) = (2, 6);
    let mut suspended = None;
    crate::engine::map::update(&mut game, &mut suspended, false);
    let op = suspended.map(|context| context.op);
    assert_eq!(
        op,
        Some(crate::engine::async_op::AsyncOp::QuickTeleport {
            map_id: 2,
            x: 6,
            y: 0
        })
    );
    assert_eq!(game.map_id(), 1);
    assert_eq!(game.map.vehicles[2].data.base.map_id, 1);
}

fn troops(database: &mut Database) {
    database.troops = vec![lcf::Troop {
        id: 1,
        ..Default::default()
    }];
}

/// A system graphic: the original crashes in the save menu of a game without one
fn system_graphic(database: &mut Database) -> (&'static str, Vec<u8>) {
    let (width, height) = (160u32, 80u32);
    let row = [&[0u8][..], &[64; 160 * 3]].concat();
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
    for _ in 0..height {
        zlib.write_all(&row).unwrap();
    }
    let header = [width.to_be_bytes(), height.to_be_bytes()].concat();
    let chunks = [
        (b"IHDR", [header, vec![8, 2, 0, 0, 0]].concat()),
        (b"IDAT", zlib.finish().unwrap()),
        (b"IEND", Vec::new()),
    ];
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in chunks {
        let checked = [&kind[..], &data].concat();
        let mut crc = flate2::Crc::new();
        crc.update(&checked);
        png.extend((data.len() as u32).to_be_bytes());
        png.extend(&checked);
        png.extend(crc.sum().to_be_bytes());
    }
    database.system.system_name = "window".into();
    ("System/window.png", png)
}

/// Plays a script that asks for a scene, and tells which one
fn scene_of(case: Case, commands: Vec<EventCommand>) -> Option<&'static str> {
    let mut walker = event(2, 5, 5, P::TRIGGER_ACTION, Vec::new());
    walker.pages[0].move_type = P::MOVE_TYPE_RANDOM;
    walker.pages[0].move_frequency = 8;
    let map = map_with(vec![script(commands), walker]);
    let game = compare_with_original(&Case {
        maps: vec![map],
        ..case
    });
    game.report.missing_scene
}

/// The frame that enters the scene is the last one that is compared
#[test]
fn commands_that_enter_scenes() {
    for ldb_id in [2000, 2003] {
        let mut database = database_of(ldb_id);
        troops(&mut database);
        // The mode of the terrain, the handlers and the first strike
        let battle =
            |mode, escape| command(C::ENEMY_ENCOUNTER, &[0, 1, mode, escape, 1, 0, 0, 0, 1, 0]);
        for mode in 0..3 {
            let commands = vec![count(1), battle(mode, mode), count(1)];
            assert_eq!(
                scene_of(Case::new("battle", &database, vec![]), commands),
                Some("Battle")
            );
        }
        let shop = command(C::OPEN_SHOP, &[0, 0, 1, 0, 1]);
        assert_eq!(
            scene_of(Case::new("shop", &database, vec![]), vec![shop]),
            Some("Shop")
        );
        let save = command(C::OPEN_SAVE_MENU, &[]);
        let graphic = system_graphic(&mut database);
        let case = Case {
            files: vec![graphic],
            ..Case::new("save", &database, vec![])
        };
        assert_eq!(scene_of(case, vec![save]), Some("Save"));
        let menu = command(C::OPEN_MAIN_MENU, &[]);
        assert_eq!(
            scene_of(Case::new("menu", &database, vec![]), vec![menu]),
            Some("Menu")
        );
        let over = command(C::GAME_OVER, &[]);
        assert_eq!(
            scene_of(Case::new("over", &database, vec![]), vec![over]),
            Some("Gameover")
        );
    }
}

/// The commands that only RPG Maker 2003 English has
#[test]
fn english_commands() {
    let database = database_of(2003);
    let english = |name| Case {
        options: &["--engine", "rpg2k3e"],
        ..Case::new(name, &database, vec![])
    };
    let load = command(C::OPEN_LOAD_MENU, &[]);
    let video = command(C::OPEN_VIDEO_OPTIONS, &[]);
    let toggles = [
        command(C::TOGGLE_ATB_MODE, &[]),
        command(C::TOGGLE_ATB_MODE, &[]),
        command(C::TOGGLE_ATB_MODE, &[]),
        command(C::TOGGLE_FULLSCREEN, &[]),
    ];
    let commands = [toggles.to_vec(), vec![video]].concat();
    assert_eq!(scene_of(english("video"), commands), Some("Settings"));
    let mut files = database.clone();
    let graphic = system_graphic(&mut files);
    let case = Case {
        database: &files,
        files: vec![graphic],
        ..english("load")
    };
    assert_eq!(scene_of(case, vec![load]), Some("Load"));
}

/// Without a battle or a shop the branches after them: an unknown troop counts as a victory
#[test]
fn branches_of_battles_and_shops() {
    let branch = |code, variable| [command(code, &[]), count_in(1, variable)];
    let mut commands = vec![command(C::ENEMY_ENCOUNTER, &[0, 5, 0, 2, 1, 0])];
    commands.extend(branch(C::VICTORY_HANDLER, 1));
    commands.extend(branch(C::ESCAPE_HANDLER, 2));
    commands.extend(branch(C::DEFEAT_HANDLER, 3));
    commands.push(command(C::END_BATTLE, &[]));
    // The same without a battle: no branch runs
    commands.extend(branch(C::VICTORY_HANDLER, 4));
    commands.extend(branch(C::ESCAPE_HANDLER, 5));
    commands.extend(branch(C::DEFEAT_HANDLER, 6));
    commands.push(command(C::END_BATTLE, &[]));
    commands.extend(branch(C::TRANSACTION, 7));
    commands.extend(branch(C::NO_TRANSACTION, 8));
    commands.push(command(C::END_SHOP, &[]));
    commands.push(count(9));
    // Without the handler in between, the next one that there is comes
    commands.extend(branch(C::VICTORY_HANDLER, 10));
    commands.extend(branch(C::DEFEAT_HANDLER, 11));
    commands.push(command(C::END_BATTLE, &[]));
    commands.extend(branch(C::ESCAPE_HANDLER, 12));
    commands.push(command(C::END_BATTLE, &[]));
    commands.extend(branch(C::TRANSACTION, 13));
    commands.push(command(C::END_SHOP, &[]));
    commands.push(count(14));
    let map = map_with(vec![event(1, 3, 3, P::TRIGGER_AUTO_START, {
        commands.push(command(C::ERASE_EVENT, &[]));
        commands
    })]);
    let game = compare_with_original(&Case::new("branches", &database(), vec![map]));
    let counts: Vec<i32> = (1..=14).map(|id| game.variables.get(id)).collect();
    assert_eq!(counts, [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
}

/// Scenes wait until a message of a parallel event is gone
#[test]
fn scenes_wait_for_messages() {
    let mut database = database();
    troops(&mut database);
    let movie = named(C::PLAY_MOVIE, "film", &[0, 1, 2, 320, 240]);
    let name = command(C::ENTER_HERO_NAME, &[99, 0, 0]);
    let menu = command(C::OPEN_MAIN_MENU, &[]);
    let cases = [
        (
            "Battle",
            vec![command(C::ENEMY_ENCOUNTER, &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0])],
        ),
        ("Shop", vec![command(C::OPEN_SHOP, &[0, 0, 1, 0, 1])]),
        ("Menu", vec![menu.clone()]),
        ("Save", vec![command(C::OPEN_SAVE_MENU, &[])]),
        ("Gameover", vec![command(C::GAME_OVER, &[])]),
        // These wait too and go on in the same frame
        ("Menu", vec![movie, menu.clone()]),
        ("Menu", vec![name, menu]),
    ];
    for (scene, opens) in cases {
        let talk = vec![
            named(C::SHOW_MESSAGE, "Wait for me", &[]),
            command(C::ERASE_EVENT, &[]),
        ];
        let after = [vec![command(C::WAIT, &[1])], opens].concat();
        let map = map_with(vec![
            event(1, 19, 14, P::TRIGGER_PARALLEL, talk),
            event(2, 18, 14, P::TRIGGER_AUTO_START, after),
        ]);
        let graphic = system_graphic(&mut database);
        let game = compare_with_original(&Case {
            frames: 400,
            keys: taps,
            files: vec![graphic],
            ..Case::new("waiting", &database, vec![map])
        });
        assert_eq!(game.report.missing_scene, Some(scene));
    }
}

/// The key for the menu, while an event has forbidden it and then allows it
#[test]
fn menu_key() {
    let access = |allowed| command(C::CHANGE_MAIN_MENU_ACCESS, &[allowed]);
    let commands = vec![access(0), command(C::WAIT, &[20]), access(1)];
    let parallel = event(1, 19, 14, P::TRIGGER_PARALLEL, {
        let mut commands = commands;
        commands.push(command(C::ERASE_EVENT, &[]));
        commands
    });
    let keys = |frame: i32| match frame % 30 {
        10 => vec![Button::Cancel],
        _ => Vec::new(),
    };
    let game = compare_with_original(&Case {
        frames: 300,
        keys,
        ..Case::new("menu_key", &database(), vec![map_with(vec![parallel])])
    });
    assert_eq!(game.report.missing_scene, Some("Menu"));
}

/// What a game can ask about the music when there is no sound: the frames that a file has
/// played stand for its time
#[test]
fn questions_about_music() {
    let ticks = |variable| command(C::CONTROL_VARS, &[0, variable, variable, 0, 7, 8, 0]);
    let wait = |tenths| command(C::WAIT, &[tenths]);
    // Adds 1 to `variable` when the music has played once, to the next one when not
    let ask = |variable| {
        [
            command(C::CONDITIONAL_BRANCH, &[9, 0, 0, 0, 0, 1]),
            count_in(1, variable),
            command(C::ELSE_BRANCH, &[]),
            count_in(1, variable + 1),
            command(C::END_BRANCH, &[]),
        ]
    };
    let play = |name| named(C::PLAY_BGM, name, &[0, 100, 100, 50]);
    let mut commands = vec![ticks(1)];
    commands.extend(ask(11));
    // No file: nothing plays
    commands.extend([
        play("missing"),
        wait(70),
        ticks(2),
        play("song"),
        ticks(3),
        wait(48),
    ]);
    commands.extend(ask(13));
    commands.extend([ticks(4), wait(5)]);
    commands.extend(ask(15));
    // Fading music still plays, and the same name starts it again
    commands.extend([command(C::FADE_OUT_BGM, &[100]), wait(10), ticks(5)]);
    commands.extend([play("song"), ticks(6), wait(20), play("song"), ticks(7)]);
    commands.extend([play("(OFF)"), ticks(8), play("(x)"), wait(10), ticks(9)]);
    commands.extend([command(C::MEMORIZE_BGM, &[]), play("song")]);
    commands.extend([command(C::PLAY_MEMORIZED_BGM, &[]), ticks(10)]);
    commands.push(command(C::ERASE_EVENT, &[]));
    let map = map_with(vec![event(1, 3, 3, P::TRIGGER_AUTO_START, commands)]);
    let game = compare_with_original(&Case {
        frames: 1000,
        files: ["Music/song.wav", "Music/(x).wav"]
            .map(|path| (path, b"RIFF".to_vec()))
            .to_vec(),
        ..Case::new("music", &database(), vec![map])
    });
    let values: Vec<i32> = (1..=10).map(|id| game.variables.get(id)).collect();
    assert_eq!(values, [0, 0, 0, 4, 6, 0, 2, 0, 1, 0]);
    let asked: Vec<i32> = (11..=16).map(|id| game.variables.get(id)).collect();
    assert_eq!(asked, [0, 1, 0, 1, 1, 0]);
}

/// Pages that appear when a timer is down to a number of seconds
#[test]
fn pages_of_timers() {
    let timer = |parameters: [i32; 6]| command(C::TIMER_OPERATION, &parameters);
    let commands = vec![
        timer([0, 0, 4, 0, 0, 0]),
        timer([1, 0, 0, 1, 0, 0]),
        timer([0, 0, 3, 0, 0, 1]),
        timer([1, 0, 0, 0, 0, 1]),
        command(C::WAIT, &[60]),
    ];
    let watcher = |id, second: bool| {
        let mut watcher = event(id, id, 5, P::TRIGGER_ACTION, Vec::new());
        let mut page = event(id, id, 5, P::TRIGGER_PARALLEL, vec![count(id), wait_long()]);
        let mut page = page.pages.remove(0);
        page.id = 2;
        page.condition.flags.timer = !second;
        page.condition.flags.timer2 = second;
        (page.condition.timer_sec, page.condition.timer2_sec) = (2, 1);
        watcher.pages.push(page);
        watcher
    };
    for ldb_id in [2000, 2003] {
        let map = map_with(vec![
            script(commands.clone()),
            watcher(2, false),
            watcher(3, true),
        ]);
        let game = compare_with_original(&Case {
            frames: 400,
            ..Case::new("timer_pages", &database_of(ldb_id), vec![map])
        });
        assert!(game.variables.get(2) > 0);
        assert!(game.variables.get(3) > 0);
    }
}

fn wait_long() -> EventCommand {
    command(C::WAIT, &[100])
}

/// Scenes that need an actor
#[test]
fn name_input() {
    for ldb_id in [2000, 2003] {
        let mut database = database_of(ldb_id);
        database.actors = vec![lcf::Actor {
            id: 1,
            initial_level: 1,
            final_level: 50,
            ..Default::default()
        }];
        database.system.party = vec![1];
        let name = command(C::ENTER_HERO_NAME, &[1, 0, 1]);
        assert_eq!(
            scene_of(Case::new("name", &database, vec![]), vec![name]),
            Some("Name")
        );
    }
}

#[cfg(test)]
mod without_original {
    use super::*;
    use crate::engine::interpreter::commands_scene::request_main_menu;

    /// The patch "direct menu" takes the subscreen from a variable
    #[test]
    fn direct_menu_patch() {
        let mut game = game(Vec::new());
        game.env.config.patch_direct_menu = 1;
        game.variables.range_mut(1, 1).fill(1);
        assert!(request_main_menu(&mut game));
        // No scene on the stack keeps the request; an invalid actor is refused
        game.variables.range_mut(1, 1).fill(2);
        game.variables.range_mut(2, 1).fill(-99);
        assert!(!request_main_menu(&mut game));
        game.variables.range_mut(2, 1).fill(1);
        assert!(!request_main_menu(&mut game), "an empty party");
    }
}
