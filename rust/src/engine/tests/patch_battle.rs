//! Battles with the Maniac patch: common events that are called for what happens, and commands
//! for the gauges, the choices and information.

use super::drawing_effects::show;
use super::scene_menu::presses;
use super::*;
use crate::engine::scene_battle::testing::*;
use crate::lcf::{BattleCommands, Item, Skill, State};
use EventCommand as C;

const MANIAC: &[&str] = &["--patch-maniac"];

const TYPES: [(&str, i32); 3] = [
    ("traditional", BattleCommands::BATTLE_TYPE_TRADITIONAL),
    ("alternative", BattleCommands::BATTLE_TYPE_ALTERNATIVE),
    ("gauge", BattleCommands::BATTLE_TYPE_GAUGE),
];

/// Common event `hook + 1` gets the values of this hook in the variables from here on.
fn first_variable(hook: i32) -> i32 {
    100 + 10 * hook
}

/// Where the values of all calls are added
fn first_sum(hook: i32) -> i32 {
    200 + 10 * hook
}

/// Skills that change all values and states, both ways
fn database(battle_type: i32) -> Database {
    let mut database = battle_database(battle_type);
    for (skill, number) in database.skills.iter_mut().zip(0..) {
        skill.affect_sp = number % 2 == 0;
        skill.affect_attack = number % 3 == 0;
        skill.affect_defense = number % 3 == 1;
        skill.affect_spirit = number % 3 == 2;
        skill.affect_agility = number % 2 == 1;
        skill.state_effects = vec![false, true, number % 2 == 0];
        skill.reverse_state_effect = number % 4 == 1;
        skill.absorb_damage = number == 5;
        skill.hit = 90;
    }
    for state in &mut database.states[1..] {
        state.auto_release_prob = 30;
        state.hold_turn = 1;
    }
    database
}

/// The event of each hook counts its calls and adds up what it gets. Then it does `more`.
fn hook_events(more: impl Fn(i32) -> Vec<EventCommand>) -> Vec<CommonEvent> {
    let event = |hook| {
        let sums = (0..6).map(|offset| {
            let (to, from) = (first_sum(hook) + offset, first_variable(hook) + offset);
            command(C::CONTROL_VARS, &[0, to, to, 1, 1, from, 0])
        });
        let mut commands: Vec<_> = sums.collect();
        commands.push(count(first_sum(hook) + 6));
        commands.extend(more(hook));
        common_event(hook + 1, CommonEvent::TRIGGER_CALL, 0, commands)
    };
    (0..5).map(event).collect()
}

fn set_hook(hook: i32, common_event: i32) -> EventCommand {
    let variable = first_variable(hook);
    command(C::MANIAC_CONTROL_BATTLE, &[hook, 0, common_event, variable])
}

fn hooks() -> Vec<EventCommand> {
    (0..5).map(|hook| set_hook(hook, hook + 1)).collect()
}

fn calls(game: &super::super::game::Game) -> Vec<i32> {
    let calls = (0..5).map(|hook| game.variables.get(first_sum(hook) + 6));
    calls.collect()
}

/// Events that only look at what happens, in all kinds of battles
#[test]
fn hooks_that_look_on() {
    for (name, battle_type) in TYPES {
        let mut database = database(battle_type);
        database.commonevents = hook_events(|_| vec![]);
        database.troops[0].pages = vec![page(0, hooks())];
        for (number, keys) in [(1, mash::<5> as Keys), (2, fight)] {
            let start = Start {
                keys,
                options: MANIAC,
                ..Default::default()
            };
            let game = battle(&format!("hooks-{name}-{number}"), &database, start);
            let calls = calls(&game);
            assert!(
                calls[0] > 100 && calls[1..].iter().all(|calls| *calls > 0),
                "{calls:?}"
            );
        }
        // Nothing without the patch
        let game = battle(
            &format!("hooks-{name}-without"),
            &database,
            Start::default(),
        );
        assert_eq!(calls(&game), [0; 5]);
    }
}

/// The battle stands still while an event of a hook waits. Events of others are put on top.
#[test]
fn hooks_that_take_time() {
    for (name, battle_type) in TYPES {
        let mut database = database(battle_type);
        database.commonevents = hook_events(|hook| match hook {
            0 => vec![],
            1 => vec![wait(1), count(50)],
            2 => vec![
                command(C::SHOW_BATTLE_ANIMATION_B, &[1, 0, 1, 0]),
                text_command(C::SHOW_MESSAGE, 0, "Now", &[]),
            ],
            3 => vec![wait(0), count(51), wait(2)],
            // This one changes something itself
            _ => vec![
                command(C::CHANGE_MONSTER_HP, &[0, 1, 0, 1, 0]),
                command(C::CHANGE_MONSTER_CONDITION, &[1, 0, 2]),
                command(C::CHANGE_CONDITION, &[1, 1, 0, 3]),
                count(52),
            ],
        });
        let mut start = hooks();
        start.remove(0);
        database.troops[0].pages = vec![page(0, start), page(2, vec![count(53), wait(3)])];
        let start = Start {
            keys: fight,
            options: MANIAC,
            frames: 1500,
            ..Default::default()
        };
        let game = battle(&format!("hooks-time-{name}"), &database, start);
        assert!(game.variables.get(50) > 0, "{:?}", calls(&game));
    }
}

/// Armor that gives two states: the event of the hook comes behind each of them, so the second
/// one is not there yet when it hears of the first one.
#[test]
fn hooks_for_the_states_of_armor() {
    let armor = Item {
        id: 7,
        name: "Curse".into(),
        r#type: Item::TYPE_ARMOR,
        reverse_state_effect: true,
        state_set: vec![false, true, true],
        ..Default::default()
    };
    let indented = |command: EventCommand, indent| EventCommand { indent, ..command };
    for (name, persistence) in [
        ("stays", State::PERSISTENCE_PERSISTS),
        ("ends", State::PERSISTENCE_ENDS),
    ] {
        let mut database = database(BattleCommands::BATTLE_TYPE_GAUGE);
        database.items.push(armor.clone());
        for state in &mut database.states[1..] {
            state.r#type = persistence;
            // Nobody gets them in another way
            state.auto_release_prob = 0;
        }
        for skill in &mut database.skills {
            skill.state_effects = vec![];
        }
        let has_second = command(C::CONDITIONAL_BRANCH, &[5, 1, 6, PARALYZED, 0, 0]);
        database.commonevents = vec![common_event(
            1,
            CommonEvent::TRIGGER_CALL,
            0,
            vec![
                count(50),
                has_second,
                indented(count(51), 1),
                indented(command(C::END, &[]), 1),
                command(C::END_BRANCH, &[]),
            ],
        )];
        let equip = command(C::CHANGE_EQUIPMENT, &[1, 1, 0, 0, 7]);
        // The states cannot be healed while the armor is there
        let take_off = command(C::CHANGE_EQUIPMENT, &[1, 1, 1, 2, 0]);
        let commands = vec![
            set_hook(3, 1),
            equip.clone(),
            wait(1),
            take_off,
            wait(1),
            equip,
            wait(1),
            command(C::FULL_HEAL, &[1, 1]),
        ];
        database.troops[0].pages = vec![page(0, commands.clone())];
        // The battle before ends at once, so the next one begins with the armor and the hook
        let end = vec![command(C::TERMINATE_BATTLE, &[])];
        database.troops[1].pages = vec![page(0, [commands, end].concat())];
        let start = Start {
            commands: vec![command(C::ENEMY_ENCOUNTER, &[0, 2, 1, 2, 1, 0, 0, 0, 1, 0])],
            options: MANIAC,
            ..Default::default()
        };
        let game = battle(&format!("hooks-armor-{name}"), &database, start);
        let [all, with_second] = [50, 51].map(|id| game.variables.get(id));
        assert!(all - with_second >= 2, "{all} {with_second}");
    }
}

/// Numbers of events that do not exist, and hooks that are taken away
#[test]
fn hooks_without_an_event() {
    let mut database = database(BattleCommands::BATTLE_TYPE_GAUGE);
    database.commonevents = hook_events(|_| vec![]);
    let start = vec![
        set_hook(0, 6),
        set_hook(1, 1),
        set_hook(2, -3),
        set_hook(3, 5),
        set_hook(5, 2),
        set_hook(-1, 2),
        set_variable(1, 3),
        command(C::MANIAC_CONTROL_BATTLE, &[4, 1, 1, 0]),
        wait(20),
        set_hook(0, 0),
        set_hook(1, 0),
    ];
    database.troops[0].pages = vec![page(0, start)];
    let start = Start {
        keys: fight,
        options: MANIAC,
        ..Default::default()
    };
    battle("hooks-missing", &database, start);
}

/// Gauges, commands and information in the middle of a battle
#[test]
fn gauges_choices_and_information() {
    let gauge = |parameters: &[i32; 7]| command(C::MANIAC_CONTROL_ATB_GAUGE, parameters);
    let choices = |row, flags| command(C::MANIAC_CHANGE_BATTLE_COMMAND_EX, &[row, flags]);
    let info = |kind, what, id, variable| {
        command(C::MANIAC_GET_BATTLE_INFO, &[kind, what, 0, id, variable])
    };
    let mut look = Vec::new();
    for (index, (kind, id)) in (0..).zip([
        (0, 1),
        (0, 0),
        (0, 77),
        (1, 2),
        (1, 9),
        (3, 0),
        (3, 1),
        (3, 8),
    ]) {
        look.extend((0..5).map(|what| info(kind, what, id, 300 + index * 50 + what * 10)));
    }
    for what in 0..4 {
        look.push(info(2, what, 0, 700 + what));
        look.push(info(4, what, 0, 710 + what));
        look.push(info(5, what, 0, 720 + what));
    }
    let early = vec![
        set_variable(1, 2),
        gauge(&[0, 0, 1, 0, 0, 0, 300_000]),
        gauge(&[1, 0, 1, 0, 1, 0, 50]),
        gauge(&[3, 1, 1, 1, 0, 0, 200_000]),
        gauge(&[4, 0, 0, 1, 1, 0, 20]),
        gauge(&[2, 0, 0, 2, 1, 0, 5]),
        gauge(&[3, 0, 0, 0, 0, 0, 300_000]),
        gauge(&[3, 0, 9, 0, 0, 0, 300_000]),
        gauge(&[5, 0, 1, 0, 0, 0, 300_000]),
        gauge(&[2, 0, 0, 0, 2, 0, 9]),
        gauge(&[2, 0, 0, 3, 0, 0, 9]),
        // More would not fit into an integer, which is not the same on all processors
        gauge(&[0, 0, 3, 1, 1, 0, 700_000]),
        gauge(&[0, 0, 4, 2, 1, 0, 1000]),
        choices(1, 0b11000),
    ];
    let later = [vec![choices(0, 0b00010)], look.clone()].concat();
    for (name, battle_type) in TYPES {
        let mut database = database(battle_type);
        let attribute = |id| lcf::Attribute {
            id,
            ..Default::default()
        };
        database.attributes = (1..=3).map(attribute).collect();
        database.skills[2].affect_attr_defence = true;
        database.skills[2].attribute_effects = vec![true, false, true];
        database.battlecommands.easyrpg_enable_battle_row_command = true;
        let pages = vec![
            page(0, early.clone()),
            page(1, later.clone()),
            page(3, vec![choices(0, 0b00101), wait(1)]),
            page(5, vec![choices(0, 0b11111)]),
        ];
        database.troops[0].pages = pages;
        for (number, keys) in [(1, mash::<8> as Keys), (2, browse::<3>), (3, fight)] {
            let start = Start {
                keys,
                options: MANIAC,
                ..Default::default()
            };
            battle(&format!("gauges-{name}-{number}"), &database, start);
        }
    }
}

/// The battles of 2000: the hooks of the last battle are still there in the next one.
#[test]
fn hooks_in_battles_of_2000() {
    let mut database = database(0);
    database.system.ldb_id = 2000;
    for skill in &mut database.skills {
        skill.r#type = Skill::TYPE_NORMAL;
    }
    for actor in &mut database.actors {
        actor.auto_battle = false;
        actor.final_level = 50;
    }
    database.terms.attacking = " attacks".into();
    database.commonevents = hook_events(|hook| match hook {
        2 => vec![wait(3)],
        3 => vec![count(50), wait(1), count(51)],
        _ => vec![],
    });
    database.troops[1].pages = vec![page(0, hooks())];
    let encounter = command(C::ENEMY_ENCOUNTER, &[0, 2, 1, 2, 1, 0, 0, 0, 1, 0]);
    for (number, keys) in [(1, fight as Keys), (2, mash::<4>)] {
        let start = Start {
            commands: vec![encounter.clone(), wait(1)],
            frames: 2500,
            keys,
            options: MANIAC,
            ..Default::default()
        };
        let game = battle(&format!("hooks-2000-{number}"), &database, start);
        let calls = calls(&game);
        assert!(calls[2] > 0 && calls[4] > 0, "{calls:?}");
    }
}

/// A saved game is loaded in the debug menu while a battle runs. The battle goes on until the end of
/// that frame, so its hook hears of the armor in the saved game, and its end erases a picture.
#[test]
fn left_for_a_saved_game() {
    fn keys(frame: i32) -> Vec<Button> {
        match frame {
            120 => vec![Button::DebugMenu],
            _ => presses(
                frame - 130,
                &[Button::Down, Button::Decision, Button::Decision],
            ),
        }
    }
    let mut database = database(BattleCommands::BATTLE_TYPE_GAUGE);
    database.commonevents = hook_events(|_| vec![]);
    database.troops[0].pages = vec![page(0, hooks())];
    let armor = Item {
        id: database.items.len() as i32 + 1,
        r#type: Item::TYPE_ARMOR,
        reverse_state_effect: true,
        state_set: vec![false, true, false],
        ..Default::default()
    };
    for actor in &mut database.actors[1..] {
        actor.initial_equipment.armor_id = armor.id as i16;
    }
    database.items.push(armor);
    database.states[1].r#type = State::PERSISTENCE_PERSISTS;
    let picture = |id, flags| {
        let first = [id, 0, 160, 120, 0, 100, 0, 1, 100, 100, 100, 100, 0, 0];
        let last = [1, 1, 0, 1, 0, 7, 0, flags];
        show("mark", &[&first[..], &[0; 8], &last].concat())
    };
    let commands = vec![
        // The debug mode
        command(C::MANIAC_SET_GAME_OPTION, &[0, 1, 0, 2]),
        // One goes at the end of a battle
        picture(1, 2),
        picture(2, 0),
        // Armor gives its states again to those who are loaded
        command(C::CHANGE_CONDITION, &[0, 0, 1, 2]),
        command(C::MANIAC_SAVE, &[0, 1, 0, 0]),
        wait(0),
    ];
    let start = Start {
        commands,
        frames: 200,
        keys,
        options: &["--patch-maniac", "--engine", "rpg2k3e"],
        ..Default::default()
    };
    let game = battle("left-for-a-saved-game", &database, start);
    assert!(game.system.loaded_frame_count > 0);
    let names = [1, 2].map(|id| {
        game.pictures
            .get(id)
            .map(|picture| picture.data.name.as_str())
    });
    assert_eq!(names, [Some(""), Some("mark")]);
}
