//! Games with one patch each, compared with the original. Those with keys need an original
//! that was built with a keyboard.

use super::*;
use crate::engine::input::Button;
use crate::engine::scene_battle::testing::{Start, battle, battle_database, fight, mash, page};
use crate::engine::testing::*;
use crate::lcf::{BattleCommands, CommonEvent, Database, Event, EventCommand, EventPage};

const POWER_MODE: &[&str] = &["--patch-powermode"];

fn copy(to: i32, from: i32) -> EventCommand {
    command(EventCommand::CONTROL_VARS, &[0, to, to, 0, 1, from, 0])
}

fn set_range(first: i32, last: i32, value: i32) -> EventCommand {
    let parameters = [1, first, last, 0, 0, value, 0];
    command(EventCommand::CONTROL_VARS, &parameters)
}

/// An event that shows itself if a variable is high enough
fn event_for(id: i32, variable_id: i32, value: i32) -> Event {
    let mut event = event(id, id, 9, EventPage::TRIGGER_ACTION, Vec::new());
    let condition = &mut event.pages[0].condition;
    condition.flags.variable = true;
    condition.variable_id = variable_id;
    condition.variable_value = value;
    event
}

/// One event that runs all the time and then the frames with these keys
fn play(name: &str, commands: Vec<EventCommand>, frames: i32, raw_input: &str) -> Game {
    let database = database();
    let events = vec![
        event(1, 1, 1, EventPage::TRIGGER_PARALLEL, commands),
        event_for(2, 2, 100),
        event_for(3, 5, 1),
        event_for(4, 6, 500_000),
    ];
    compare_with_original(&Case {
        frames,
        raw_input,
        options: POWER_MODE,
        ..Case::new(name, &database, vec![map_with(events)])
    })
}

#[test]
fn power_mode_calculates() {
    const TOO_LARGE: i32 = -9_999_999;
    let sums = [
        // Sine and cosine
        (1, [30, 1], [866_025, 499_999]),
        (1, [-45, 1], [707_106, -707_106]),
        (1, [90, 1], [0, 1_000_000]),
        (1, [9_999_999, 1], [156_434, -987_688]),
        // Tangent
        (2, [45, 1], [45, 999_999]),
        (2, [-60, 1], [-60, -1_732_050]),
        (2, [89, 1], [89, 9_999_999]),
        (2, [90, 1], [90, TOO_LARGE]),
        // Square root: the whole part and the rest
        (3, [2, 1], [1, 414_213]),
        (3, [1_000_001, 1], [1000, 488]),
        (3, [0, 1], [0, 0]),
        (3, [-1, 1], [TOO_LARGE, TOO_LARGE]),
        // Quotient
        (4, [10, 4], [2, 500_000]),
        (4, [-10, 4], [-2, -500_000]),
        (4, [7, 9_999_999], [0, 0]),
        (4, [1, 0], [TOO_LARGE, 0]),
        (4, [-1, 0], [TOO_LARGE, 0]),
        (4, [0, 0], [TOO_LARGE, TOO_LARGE]),
        (5, [3, 4], [3, 4]),
        (0, [3, 4], [3, 4]),
    ];
    let mut commands = Vec::new();
    for (place, (code, [one, two], _)) in (0..).zip(sums) {
        commands.extend([
            set_variable(5, one),
            set_variable(6, two),
            set_variable(7, code),
            copy(20 + 2 * place, 5),
            copy(21 + 2 * place, 6),
        ]);
    }
    commands.push(wait(2));
    // All of them at once: the results are there before the code is
    commands.extend([set_variable(5, 1), set_range(1, 7, 2), wait(1)]);
    commands.push(set_range(6, 9, 1));
    let game = play("powermode-sums", commands, 60, "");
    for (place, (code, values, results)) in (0..).zip(sums) {
        let found = [20, 21].map(|first| game.variables.get(first + 2 * place));
        assert_eq!(found, results, "{code} with {values:?}");
    }
}

/// Every key alone, then many at once, while the mouse moves
#[test]
fn power_mode_asks_for_keys_and_the_mouse() {
    let mut raw_input = String::new();
    let mut hash = 7_u32;
    for (frame, key) in (1..).step_by(2).zip(Key::ALL.iter().chain(Key::ALL)) {
        hash = hash.wrapping_mul(2_654_435_761).rotate_left(9) ^ frame;
        let (x, y) = (hash % 400, hash >> 8 & 0xff);
        raw_input += &format!("{frame} {x},{y} {}", key.name());
        for shift in (0..frame / 200).map(|number| number * 5) {
            let key = Key::ALL[(hash >> shift) as usize % Key::COUNT];
            raw_input += &format!(" {}", key.name());
        }
        raw_input += "\n";
    }
    let frames = 4 * Key::COUNT as i32;

    let mut commands = Vec::new();
    // Any key, then some that are asked for, and codes that no key has
    for (place, code) in (0..).zip([0, 0x41, 0x10, 0x11, 0x12, 0xA1, 0x0D, 0x26, 0, 1, 0xff]) {
        commands.extend([set_variable(4, code), copy(20 + place, 4)]);
    }
    for (place, code) in (40..).zip([256, -1, 9_999_999]) {
        commands.extend([set_variable(4, code), copy(place, 4)]);
    }
    // The position only comes with the second variable
    commands.extend([set_variable(2, -1), copy(50, 2), set_variable(3, 0)]);
    commands.push(command(EventCommand::MEMORIZE_LOCATION, &[51, 3, 52]));
    let game = play("powermode-keys", commands, frames, &raw_input);
    assert_eq!(game.variables.get(50), -1);
}

/// The mouse moves in every frame. The first one of a scene still has the place before it.
#[test]
fn power_mode_and_the_mouse_in_the_first_frame() {
    let raw_input: String = (1..600)
        .map(|frame| format!("{frame} {frame},{}\n", 1000 - frame))
        .collect();
    let commands = (0..4).flat_map(|number| {
        let place = 20 + 2 * number;
        [
            set_variable(3, 0),
            copy(place, 2),
            copy(place + 1, 3),
            wait(number),
        ]
    });
    let game = play("powermode-mouse", commands.collect(), 60, &raw_input);
    assert_eq!(game.variables.get(20) + game.variables.get(21), 1000);
}

#[test]
fn power_mode_ends_the_game() {
    // Without a savegame nothing is loaded
    let commands = vec![
        set_variable(1, 255),
        copy(20, 1),
        wait(3),
        set_variable(1, 254),
        copy(21, 1),
        wait(1),
        set_variable(22, 1),
    ];
    let game = play("powermode-exit", commands, 200, "");
    assert_eq!([20, 21, 22].map(|id| game.variables.get(id)), [0; 3]);
    assert!(game.frames < 150);
}

#[test]
fn power_mode_opens_the_savegames() {
    let mut database = database();
    // The original needs its arrows
    database.system.system_name = "system".into();
    let image = Image::new(160, 80, &[[0; 3], [90, 0, 0], [0, 60, 250]], |x, y| {
        1 + (x / 5 + y / 3) % 2
    });
    let commands = vec![
        copy(20, 1),
        wait(5),
        set_variable(1, 255),
        copy(21, 1),
        set_variable(22, 7),
    ];
    let map = map_with(vec![event(1, 1, 1, EventPage::TRIGGER_PARALLEL, commands)]);
    let system = ("System/system.png", image.png());
    let case = Case {
        frames: 500,
        options: POWER_MODE,
        keys: |frame| match frame {
            100 => vec![Button::Cancel],
            190 => vec![Button::Decision],
            _ => vec![],
        },
        files: vec![system.clone()],
        ..Case::new("powermode-load", &database, vec![map])
    };
    let save = save_at(&case, &[20]).remove(0);
    let game = compare_with_original(&Case {
        files: vec![("Save01.lsd", save), system],
        ..case
    });
    // The event stops at once
    assert_eq!([1, 21, 22].map(|id| game.variables.get(id)), [1, 0, 0]);
}

/// Pictures turn as variables say, or the other way round if the lower half has another
/// transparency, which is not seen.
#[test]
fn power_mode_turns_pictures() {
    let image = Image::new(40, 30, &[[0; 3], [200, 40, 10], [5, 30, 250]], |x, y| {
        1 + (x / 9 + y / 7) % 2
    });
    let show = |id: i32, bottom: i32, effect: i32| {
        let parameters = [
            id,
            0,
            40 + 60 * (id % 5),
            60 + id,
            0,
            100,
            10,
            1,
            100,
            100,
            100,
            100,
            effect,
            4,
            bottom,
        ];
        text_command(EventCommand::SHOW_PICTURE, 0, "box", &parameters)
    };
    let mut commands = vec![
        // The sign of the lowest byte counts
        show(1, 49, 1),
        show(2, 50, 1),
        show(3, 127, 1),
        show(4, 128, 1),
        show(5, 90, 0),
        show(50, 0, 1),
        show(51, 60, 1),
        show(9, 0, 2),
        wait(3),
        set_variable(8, 10),
        wait(2),
    ];
    for first in [11, 30, -5] {
        for id in 1..=5 {
            commands.push(set_variable(first.max(11) + id - 1, id * 40));
        }
        commands.extend([set_variable(8, first), wait(2)]);
    }
    commands.push(set_variable(79, 700));
    commands.extend([set_variable(8, 30), wait(1)]);
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let database = database();
    for options in [POWER_MODE, &[]] {
        let events = vec![event(
            1,
            1,
            1,
            EventPage::TRIGGER_PARALLEL,
            commands.clone(),
        )];
        compare_with_original(&Case {
            frames: 150,
            pixels: Some(2),
            options,
            files: vec![("Picture/box.png", image.png())],
            ..Case::new("powermode-pictures", &database, vec![map_with(events)])
        });
    }
}

#[test]
fn virtual_keys_have_one_code_each() {
    for (index, (code, key)) in VIRTUAL_KEYS.iter().enumerate() {
        let others = &VIRTUAL_KEYS[index + 1..];
        assert!(
            others
                .iter()
                .all(|other| other.0 != *code && other.1 != *key)
        );
        assert_eq!(key_of_virtual(*code), Some(*key));
        assert_eq!(virtual_key_of(*key), Some(*code));
    }
    assert_eq!(key_of_virtual(0), None);
    // The left button of a mouse
    assert_eq!(key_of_virtual(1), None);
    assert_eq!(virtual_key_of(Key::JOY_A), None);
}

/// Both kinds of battles
fn databases() -> [(&'static str, Database); 2] {
    let of_2003 = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    let mut of_2000 = of_2003.clone();
    of_2000.system.ldb_id = 2000;
    [("2003", of_2003), ("2000", of_2000)]
}

const MONSCA: &[&str] = &[
    "--patch-monsca",
    "-maxhp",
    "11",
    "-maxsp",
    "12",
    "-atk",
    "13",
    "-def",
    "14",
    "-spi",
    "15",
    "-agi",
    "16",
    "-exp",
    "17",
    "-gold",
    "18",
    "-item",
    "19",
    "-droprate",
    "20",
    "-lvlscale",
    "9",
];

#[test]
fn monsca_scales_enemies() {
    for (name, database) in databases() {
        // Weaker, then stronger ones, with less of the rest
        for (number, values) in [
            [500, 0, 700, 300, 2000, 1500, 0, 0, 0, 0],
            [3000, 1500, 200, 0, 0, 1000, 2000, 3500, 1, 2000],
            [40, 10, 1500, -1000, 500, 2500, 0, 100, -2, 0],
            [0; 10],
        ]
        .into_iter()
        .enumerate()
        {
            let commands = (11..)
                .zip(values)
                .map(|(id, value)| set_variable(id, value));
            let start = Start {
                troop_id: 1 + number as i32 % 2,
                commands: commands.collect(),
                frames: 1500,
                options: MONSCA,
                keys: fight,
                ..Default::default()
            };
            battle(&format!("monsca-{name}"), &database, start);
        }
        let commands = [(11, 300), (13, 400), (17, 500), (18, 90), (20, 900)];
        let mut commands = commands.map(|(id, value)| set_variable(id, value)).to_vec();
        commands.push(command(EventCommand::CONTROL_SWITCHES, &[0, 9, 9, 0]));
        let start = Start {
            troop_id: 2,
            commands,
            options: MONSCA,
            keys: fight,
            ..Default::default()
        };
        battle(&format!("monsca-level-{name}"), &database, start);
    }
}

/// Each enemy has its own variables, and events change them during the battle.
#[test]
fn monsca_plus_follows_the_variables() {
    let options = [MONSCA, &["-plus", "1"]].concat();
    for (name, mut database) in databases() {
        let hurt = |index| command(EventCommand::CHANGE_MONSTER_HP, &[index, 1, 2, 30, 0]);
        let heal = |index| command(EventCommand::CHANGE_MONSTER_HP, &[index, 0, 2, 100, 0]);
        let random = |id| {
            let parameters = [0, id, id, 0, 3, 100, 2500];
            command(EventCommand::CONTROL_VARS, &parameters)
        };
        let commands = (11..24).map(random);
        let commands = commands.chain([
            hurt(0),
            set_variable(13, 1200),
            heal(1),
            // A switch for the level changes everything
            command(EventCommand::CONTROL_SWITCHES, &[0, 9, 9, 2]),
            hurt(2),
            command(EventCommand::CHANGE_MONSTER_MP, &[0, 0, 0, 5000]),
            command(EventCommand::CHANGE_LEVEL, &[0, 0, 0, 0, 1, 0]),
        ]);
        database.troops[0].pages = vec![page(1, commands.collect())];
        let start = Start {
            commands: (11..30)
                .map(|id| set_variable(id, 100 * id - 900))
                .collect(),
            options: &options,
            keys: mash::<3>,
            ..Default::default()
        };
        battle(&format!("monsca-plus-{name}"), &database, start);
    }
}

#[test]
fn explus_gives_each_actor_another_part() {
    for (name, mut database) in databases() {
        let kill = |index| command(EventCommand::CHANGE_MONSTER_HP, &[index, 1, 2, 100, 1]);
        database.troops[1].pages = vec![page(0, vec![kill(0), kill(1)])];
        let commands = [(33, 100), (34, -50), (35, 0), (36, -300)];
        let start = Start {
            troop_id: 2,
            commands: commands.map(|(id, value)| set_variable(id, value)).into(),
            options: &["--patch-explus", "-var", "33"],
            keys: fight,
            ..Default::default()
        };
        let game = battle(&format!("explus-{name}"), &database, start);
        let exp: Vec<i32> = game.actors.list.iter().map(|actor| actor.exp()).collect();
        assert_eq!(game.party.data.victories, 1);
        assert_eq!(exp, [280, 70, 140, 0]);
    }
}

#[test]
fn explusplus_tells_the_place_in_the_party() {
    let mut database = battle_database(0);
    database.system.party = vec![3, 1, 2];
    let is_in_party = |actor_id, kind| {
        let parameters = [5, actor_id, kind, 0, 0, 0];
        command(EventCommand::CONDITIONAL_BRANCH, &parameters)
    };
    let mut commands = vec![set_variable(40, 9)];
    // The name does not count, and an actor who is not there is 0
    for (place, (actor_id, kind)) in
        (50..).zip([(1, 1), (1, 0), (2, 0), (3, 0), (4, 0), (2, 0), (99, 0)])
    {
        commands.push(is_in_party(actor_id, kind));
        commands.push(command(EventCommand::END_BRANCH, &[]));
        commands.push(copy(place, 40));
    }
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let events = vec![event(1, 1, 1, EventPage::TRIGGER_PARALLEL, commands)];
    let mut ini = b"[Patch]\nEXPlus.VarExpBoost=33\nEXPlus.VarActorInParty=40\n".to_vec();
    ini.extend(b"[Game]\nEngine=rpg2k3v105\n");
    let game = compare_with_original(&Case {
        files: vec![("EasyRPG.ini", ini)],
        ..Case::new("explusplus", &database, vec![map_with(events)])
    });
    let places: Vec<i32> = (50..57).map(|id| game.variables.get(id)).collect();
    assert_eq!(places, [9, 2, 3, 1, 0, 3, 3]);
}

#[test]
fn guardrevamp_has_its_own_rates() {
    for (name, mut database) in databases() {
        for actor in &mut database.actors {
            actor.super_guard = actor.id % 2 == 0;
            actor.auto_battle = false;
        }
        for options in [
            &["--patch-guardrevamp"][..],
            &["--patch-guardrevamp", "-normal", "0", "-strong", "150"],
            &["--patch-guardrevamp", "-normal", "80", "-strong", "0"],
        ] {
            let start = Start {
                options,
                keys: mash::<5>,
                ..Default::default()
            };
            battle(&format!("guard-{name}"), &database, start);
        }
    }
}

#[test]
fn rates_of_a_guard() {
    let mut env = game(Vec::new()).env;
    let mut rate = |normal, strong| {
        env.config.patch_guardrevamp_normal = normal;
        env.config.patch_guardrevamp_strong = strong;
        [false, true].map(|is_strong| guarded_damage(&env, 77, is_strong))
    };
    assert_eq!(rate(0, 0), [None; 2]);
    assert_eq!(rate(50, 25), [Some(38), Some(19)]);
    assert_eq!(rate(0, 25), [None, Some(19)]);
    assert_eq!(rate(-50, 25), [Some(-38), Some(19)]);
    assert_eq!(rate(-50, 0), [None; 2]);
}

/// Patches with only one place in the engine each: in common events `this event` is the one of
/// the map that called them, a switch stops the search for pages, and the end of an event
/// becomes a menu.
#[test]
fn patches_with_one_effect() {
    let mut database = database();
    database.system.system_name = "system".into();
    let image = Image::new(160, 80, &[[0; 3], [90, 0, 0], [0, 60, 250]], |x, y| {
        1 + (x / 5 + y / 3) % 2
    });
    let place_of_this_event = command(EventCommand::CONTROL_VARS, &[0, 30, 30, 0, 6, 10005, 1]);
    database.commonevents = vec![CommonEvent {
        id: 1,
        trigger: CommonEvent::TRIGGER_CALL,
        event_commands: vec![place_of_this_event],
        ..Default::default()
    }];
    let anti_lag = &["--patch-antilag-switch", "5"];
    let better_aep = &["--patch-better-aep", "7"];
    for (options, choice, place, is_over) in [
        (&["--patch-common-this"][..], 0, 4, false),
        (&["--no-patch"], 1, 0, false),
        (anti_lag, 2, 0, false),
        (better_aep, 0, 0, false),
        (better_aep, 1, 0, false),
        (better_aep, 2, 0, true),
    ] {
        let commands = vec![
            command(EventCommand::CALL_EVENT, &[0, 1, 0]),
            set_variable(2, 100),
            wait(1),
            command(EventCommand::CONTROL_SWITCHES, &[0, 5, 5, 0]),
            set_variable(5, 1),
            wait(1),
            command(EventCommand::CONTROL_SWITCHES, &[0, 5, 5, 1]),
            wait(1),
            set_variable(7, choice),
            command(EventCommand::END_EVENT_PROCESSING, &[]),
            set_variable(40, 1),
            wait(100),
        ];
        let events = vec![
            event(1, 4, 6, EventPage::TRIGGER_PARALLEL, commands),
            event_for(2, 2, 100),
            event_for(3, 5, 1),
        ];
        let game = compare_with_original(&Case {
            frames: 200,
            options,
            files: vec![("System/system.png", image.png())],
            ..Case::new("one-effect", &database, vec![map_with(events)])
        });
        assert_eq!(game.variables.get(30), place, "{options:?}");
        assert_eq!(game.frames < 150, is_over, "{options:?} {choice}");
    }
}
