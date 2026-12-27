//! Places where one patch meets another, and flags that turn patches on and off for an event.

use super::interpreter::parallel;
use super::scene_menu::{menu_case, menu_database, presses};
use super::*;
use crate::engine::scene_battle::testing::*;
use crate::lcf::SavePicture;
use EventCommand as C;
use EventPage as P;

fn flag(name: &str, is_on: bool) -> EventCommand {
    let parameters = [0, i32::from(is_on)];
    text_command(C::EASYRPG_SET_INTERPRETER_FLAG, 0, name, &parameters)
}

/// The flags of an event also decide about the pages of the others that it changes when it
/// ends for this frame.
#[test]
fn flags_hold_until_the_last_refresh() {
    // The second timer counts only with the commands of 2003
    let mut timed = event(2, 5, 5, P::TRIGGER_ACTION, Vec::new());
    let mut page = timed.pages[0].clone();
    page.id = 2;
    page.condition.flags.timer2 = true;
    page.condition.timer2_sec = 5;
    page.condition.flags.variable = true;
    page.condition.variable_id = 1;
    page.condition.variable_value = 0;
    page.character_index = 3;
    timed.pages.push(page);
    let commands = vec![
        command(C::TIMER_OPERATION, &[0, 0, 60, 0, 0, 1]),
        command(C::TIMER_OPERATION, &[1, 0, 0, 0, 0, 1]),
        flag("rpg2k3-cmds", false),
        // It writes the variable in every frame
        command(C::KEY_INPUT_PROC, &[1, 1, 0, 1, 1]),
        wait(5),
    ];
    let game = compare_with_original(&Case {
        frames: 60,
        options: &["--patch-easyrpg"],
        ..Case::new(
            "flags-refresh",
            &database(),
            vec![map_with(vec![parallel(1, commands), timed])],
        )
    });
    let pages = game.event(1).active_page().map(|page| page.data.id);
    assert_eq!((pages, game.party.timer_seconds(1)), (Some(2), 59));
}

/// `Show picture` with the parameters of RPG Maker 2003 1.12 and one frame of a sheet
fn show_sheet(id: i32, x: i32, frame: i32) -> EventCommand {
    let first = [id, 0, x, 60, 0, 100, 0, 1, 100, 100, 100, 100, 0, 0];
    let sheet = [4, 3, 0, frame];
    let layer = [SavePicture::MAP_LAYER_WEATHER, 0, 0];
    let parameters = [&first[..], &[0; 8], &sheet, &[0], &layer].concat();
    text_command(C::SHOW_PICTURE, 0, "sheet", &parameters)
}

/// The event that shows a picture first decides whether its sprite ever knows sheets.
#[test]
fn sheets_stay_with_the_sprite() {
    for (ldb_id, options) in [
        (2000, &["--patch-easyrpg"][..]),
        (2003, &["--patch-easyrpg", "--engine", "rpg2k3e"]),
    ] {
        let with_flag = vec![
            flag("rpg2k3-cmds", ldb_id == 2000),
            show_sheet(1, 60, 2),
            wait(5),
            show_sheet(1, 80, 7),
            wait(5),
            show_sheet(1, 100, 8),
            wait(20),
        ];
        let without = vec![
            wait(3),
            show_sheet(2, 200, 3),
            wait(4),
            show_sheet(1, 100, 5),
            wait(20),
        ];
        compare_with_original(&Case {
            frames: 100,
            pixels: Some(2),
            options,
            files: vec![("Picture/sheet.png", noise(96, 60, 4))],
            ..Case::new(
                &format!("flags-sheets-{ldb_id}"),
                &database_of(ldb_id),
                vec![map_with(vec![parallel(1, with_flag), parallel(2, without)])],
            )
        });
    }
}

/// An event chooses the battle of 2000 or of 2003 with a flag, but the flag does not hold for
/// anything else in the battle.
#[test]
fn battles_that_a_flag_chooses() {
    for is_of_2000 in [false, true] {
        let mut database = battle_database(0);
        database.system.easyrpg_use_rpg2k_battle_system = !is_of_2000;
        let page = page(
            1,
            vec![
                command(C::CHANGE_HP, &[0, 0, 1, 0, 7, 0]),
                command(C::CHANGE_MONSTER_HP, &[0, 1, 0, 5, 0]),
                command(C::CHANGE_PARTY_MEMBERS, &[1, 0, 4]),
                text_command(C::SHOW_MESSAGE, 0, "Message", &[]),
                command(C::CHANGE_PARTY_MEMBERS, &[0, 0, 4]),
            ],
        );
        database.troops[0].pages = vec![page];
        for (number, keys) in [(1, fight as Keys), (2, mash::<4>)] {
            let start = Start {
                commands: vec![flag("rpg2k-battle", is_of_2000)],
                frames: 1000,
                keys,
                options: &["--patch-easyrpg"],
                ..Default::default()
            };
            let name = format!("flags-battle-{is_of_2000}-{number}");
            battle(&name, &database, start);
        }
    }
}

/// When a hook of the battle has run its event in the middle of another one, that one has no
/// flags until it waits.
#[test]
fn a_hook_ends_the_flags() {
    let mut database = battle_database(0);
    let trigger = lcf::CommonEvent::TRIGGER_CALL;
    database.commonevents = vec![common_event(1, trigger, 0, vec![count(40)])];
    let text = |id| {
        let parameters = [0, id, id, 0, 0, 0, 0, 0];
        text_command(C::MANIAC_CONTROL_STRINGS, 0, "text", &parameters)
    };
    let without_hook = [flag("maniac", false), text(1)];
    let with_hook = [
        // The hook for states and a state for the first monster
        command(C::MANIAC_CONTROL_BATTLE, &[3, 0, 1, 30]),
        command(C::CHANGE_MONSTER_CONDITION, &[0, 0, 2]),
        flag("maniac", false),
        text(2),
        wait(1),
        text(3),
    ];
    let pages = [without_hook.to_vec(), with_hook.to_vec()];
    for (number, commands) in pages.into_iter().enumerate() {
        database.troops[0].pages = vec![page(1, commands)];
        let start = Start {
            frames: 200,
            options: &["--patch-easyrpg", "--patch-maniac"],
            ..Default::default()
        };
        let game = battle(&format!("flags-hook-{number}"), &database, start);
        let is_written = [1, 2, 3].map(|id| !game.strings.get(id).is_empty());
        assert_eq!(is_written, [false, number == 1, false]);
    }
}

/// Four keys that are held give the buttons their keys back after three seconds, also when a
/// patch has changed how many frames a second has.
#[test]
fn seconds_of_the_settings() {
    let database = menu_database(2003);
    for fps in [30, 100] {
        let speed = command(C::MANIAC_SET_GAME_OPTION, &[0, 1, fps, 0]);
        compare_with_original(&Case {
            frames: 500,
            options: &["--patch-maniac"],
            config: Some(""),
            keys: |frame| presses(frame, &[Button::SettingsMenu]),
            raw_input: "250 0,0 F1 F2 F3 F4\n",
            ..menu_case(&format!("settings-reset-{fps}"), &database, vec![speed])
        });
    }
}

/// The music of the inn ends after ten seconds at the latest, also when a patch has changed how
/// many frames a second has.
#[test]
fn seconds_of_the_inn() {
    let mut database = database();
    database.system.inn_music.name = "music".into();
    for fps in [20, 60] {
        let commands = vec![
            command(C::MANIAC_SET_GAME_OPTION, &[0, 1, fps, 0]),
            // The first frame with the new speed is longer
            wait(1),
            command(C::SHOW_INN, &[0, 0, 0]),
            wait(1),
        ];
        compare_with_original(&Case {
            frames: 700,
            sound: true,
            options: &["--patch-maniac"],
            keys: |frame| presses(frame, &[Button::Decision; 6]),
            files: vec![("Music/music.wav", wave(8000, 1, 8000 * 20))],
            ..Case::new(
                &format!("inn-{fps}"),
                &database,
                vec![map_with(vec![event(
                    1,
                    5,
                    5,
                    P::TRIGGER_AUTO_START,
                    commands,
                )])],
            )
        });
    }
}
