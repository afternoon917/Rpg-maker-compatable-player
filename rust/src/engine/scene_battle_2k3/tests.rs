//! Whole battles that are compared with the original, and what needs no battle.

use super::*;
use crate::engine::algorithm::{Algorithm, Target};
use crate::engine::input::Button;
use crate::engine::scene_battle::SceneAction;
use crate::engine::scene_battle::testing::*;
use crate::engine::testing::{self, command, map_with, text_command};
use crate::lcf::{BattleCommands, EventCommand, SaveSystem, Skill, System};

const TYPES: [(&str, i32); 3] = [
    ("traditional", BattleCommands::BATTLE_TYPE_TRADITIONAL),
    ("alternative", BattleCommands::BATTLE_TYPE_ALTERNATIVE),
    ("gauge", BattleCommands::BATTLE_TYPE_GAUGE),
];

#[test]
fn windows_and_choices_of_each_battle_type() {
    for (name, battle_type) in TYPES {
        let mut database = battle_database(battle_type);
        battle(&format!("windows-{name}"), &database, Start::default());
        let other_keys = |keys| Start {
            keys,
            allow_escape: false,
            ..Default::default()
        };
        battle(&format!("windows-{name}"), &database, other_keys(mash::<2>));
        let commands = &mut database.battlecommands;
        commands.window_size = BattleCommands::WINDOW_SIZE_SMALL;
        commands.transparency = BattleCommands::TRANSPARENCY_TRANSPARENT;
        commands.easyrpg_default_atb_mode = SaveSystem::ATB_MODE_ATB_WAIT;
        battle(&format!("windows-{name}"), &database, other_keys(mash::<3>));
        battle(&format!("windows-{name}"), &database, other_keys(mash::<4>));
    }
}

#[test]
fn sides_that_begin_or_stand_around() {
    let conditions = [
        ("initiative", System::BATTLE_CONDITION_INITIATIVE),
        ("back", System::BATTLE_CONDITION_BACK),
        ("surround", System::BATTLE_CONDITION_SURROUND),
        ("pincers", System::BATTLE_CONDITION_PINCERS),
    ];
    for (name, condition) in conditions {
        for (placement, troop_id, party) in [
            (BattleCommands::PLACEMENT_MANUAL, 1, 4),
            (BattleCommands::PLACEMENT_AUTOMATIC, 1, 4),
            (BattleCommands::PLACEMENT_AUTOMATIC, 3, 1),
        ] {
            let mut database = battle_database(condition % 3);
            database.battlecommands.placement = placement;
            database.system.party.truncate(party);
            let start = Start {
                condition,
                troop_id,
                frames: 500,
                keys: fight,
                ..Default::default()
            };
            battle(&format!("sides-{name}"), &database, start);
        }
    }
    let start = Start {
        first_strike: true,
        frames: 500,
        ..Default::default()
    };
    let database = battle_database(BattleCommands::BATTLE_TYPE_ALTERNATIVE);
    battle("first-strike", &database, start);
}

/// A party that begins can always escape, also after its first action, but enemies behind it take
/// the other advantages away.
#[test]
fn escape_of_a_party_that_begins() {
    let conditions = [
        System::BATTLE_CONDITION_NONE,
        System::BATTLE_CONDITION_BACK,
        System::BATTLE_CONDITION_SURROUND,
    ];
    for ((name, battle_type), condition) in TYPES.into_iter().zip(conditions) {
        let mut database = battle_database(battle_type);
        for (actor, command) in database
            .actors
            .iter_mut()
            .zip([DEFENSE, ATTACK, ESCAPE, ESCAPE])
        {
            actor.battle_commands = vec![command, -1, -1, -1, -1, -1, -1];
            actor.auto_battle = false;
        }
        for enemy in &mut database.enemies {
            enemy.agility = 65;
        }
        let start = Start {
            condition,
            first_strike: true,
            keys: fight,
            frames: 2500,
            ..Default::default()
        };
        let game = battle(&format!("begins-{name}"), &database, start);
        assert_eq!(game.party.data.escapes, 1);
    }
}

/// A new level for some, with a new skill, and what the enemies leave
#[test]
fn victory_with_spoils() {
    for (name, battle_type) in TYPES {
        let mut database = battle_database(battle_type);
        database.battlecommands.commands[0].name = "Hit".into();
        let start = || Start {
            troop_id: 2,
            keys: fight,
            ..Default::default()
        };
        let game = battle(&format!("victory-{name}"), &database, start());
        let levels: Vec<_> = (1..=ACTORS)
            .map(|id| game.actors.get(id).unwrap().data.level)
            .collect();
        assert!(levels.iter().all(|level| *level > 1), "{levels:?}");
        assert_eq!(game.party.data.gold, 50);
        // Terms of the English version
        let english = Start {
            options: &["--engine", "rpg2k3e"],
            ..start()
        };
        battle(&format!("victory-{name}"), &database, english);
        database.enemies[2].drop_prob = 100;
        database.terms.victory.clear();
        battle(&format!("victory-{name}"), &database, start());
    }
}

#[test]
fn defeat() {
    for (name, battle_type) in TYPES {
        let mut database = battle_database(battle_type);
        for enemy in &mut database.enemies {
            enemy.attack = 900;
            enemy.agility = 300;
            enemy.actions.truncate(1);
        }
        let start = Start {
            allow_escape: false,
            frames: 2500,
            keys: browse::<4>,
            ..Default::default()
        };
        let game = battle(&format!("defeat-{name}"), &database, start);
        assert_eq!(game.party.data.defeats, 1);
    }
}

/// The options of EasyRPG, also numbers that are none
#[test]
fn options_of_the_battle() {
    let mut database = battle_database(BattleCommands::BATTLE_TYPE_ALTERNATIVE);
    let all: &[&[i16]] = &[
        &[0],
        &[1],
        &[2],
        &[0, 2],
        &[1, 2],
        &[3, 0],
        &[4, 0],
        &[7, 0, 2, 1],
        &[2, 9, 1, 0, 3, 4],
    ];
    for (options, seed) in all.iter().zip(0..) {
        database.system.easyrpg_battle_options = options.to_vec();
        let start = Start {
            keys: if seed % 2 == 0 { mash::<5> } else { fight },
            // Only then a flight is allowed.
            first_strike: seed % 3 != 1,
            frames: 600,
            ..Default::default()
        };
        battle("options", &database, start);
    }
}

/// The original crashes here: it disables an entry that its window does not have.
#[test]
fn more_options_than_the_window_shows() {
    let mut database = battle_database(BattleCommands::BATTLE_TYPE_ALTERNATIVE);
    database.system.easyrpg_battle_options = vec![7, 1, 2];
    let (mut scene, mut game) = scene_of(database, SceneBattle2k3::start);
    scene.set_state(&mut game, State::SelectOption);
    let result = scene.process_scene_action(&mut game);
    assert_eq!(result, SceneAction::ContinueThisFrame);
    let numbers = scene
        .base
        .battle_options
        .iter()
        .map(|option| *option as i32);
    assert_eq!(numbers.collect::<Vec<_>>(), [-1, 1, 2]);
    assert_eq!(scene.base.options_window.list.row_max(), 2);
}

#[test]
fn settings_of_easyrpg() {
    for (name, battle_type) in TYPES {
        let mut database = battle_database(battle_type);
        database.battlecommands.easyrpg_sequential_order = true;
        battle(&format!("settings-{name}"), &database, Start::default());
        database.battlecommands.easyrpg_sequential_order = false;
        database.battlecommands.easyrpg_disable_row_feature = true;
        let start = Start {
            keys: mash::<6>,
            ..Default::default()
        };
        battle(&format!("settings-{name}"), &database, start);
        database.battlecommands.easyrpg_disable_row_feature = false;
        database.battlecommands.easyrpg_enable_battle_row_command = false;
        let start = Start {
            keys: mash::<7>,
            ..Default::default()
        };
        battle(&format!("settings-{name}"), &database, start);
    }
}

/// Some who cannot choose, and a flight that can fail
#[test]
fn states_and_escape() {
    let state =
        |actor_id, state_id| command(EventCommand::CHANGE_CONDITION, &[1, actor_id, 0, state_id]);
    for (name, battle_type) in TYPES {
        let mut database = battle_database(battle_type);
        for actor in &mut database.actors {
            actor.battle_commands[0] = ESCAPE;
        }
        for (allow_escape, seed) in [(true, 0), (false, 1)] {
            let start = Start {
                commands: vec![state(1, CONFUSED), state(3, PARALYZED)],
                allow_escape,
                keys: if seed == 0 { fight } else { mash::<8> },
                ..Default::default()
            };
            battle(&format!("states-{name}"), &database, start);
        }
    }
}

/// Each actor can do only one thing. Things that are chosen twice can be gone at the second time.
#[test]
fn items_and_skills_in_detail() {
    let only = [
        ("items", [ITEM, ITEM, ITEM, ITEM]),
        ("skills", [SKILL, MAGIC, TECHNIQUE, SKILL]),
    ];
    for ((name, commands), seed) in only.into_iter().zip(0..) {
        for (kind, battle_type) in TYPES {
            let mut database = battle_database(battle_type);
            for (actor, command) in database.actors.iter_mut().zip(commands) {
                actor.battle_commands = vec![command, 0, -1, -1, -1, -1, -1];
                actor.auto_battle = false;
            }
            // The computer does not choose either
            database.system.easyrpg_battle_options = vec![0];
            // For two uses of some skills
            for skill in &mut database.skills {
                skill.sp_cost = 40;
            }
            let start = Start {
                commands: vec![
                    // One potion is enough for one of them
                    command(EventCommand::CHANGE_ITEMS, &[1, 0, 2, 0, 4]),
                    // Also in the bag and not only in the hands
                    command(EventCommand::CHANGE_ITEMS, &[0, 0, 1, 0, 1]),
                ],
                keys: if seed == 0 { browse::<1> } else { browse::<2> },
                frames: 2500,
                ..Default::default()
            };
            battle(&format!("only-{name}-{kind}"), &database, start);
        }
    }
}

#[test]
fn back_from_the_choice_of_a_target() {
    for (name, battle_type) in TYPES {
        let mut database = battle_database(battle_type);
        for (actor, command) in database
            .actors
            .iter_mut()
            .zip([ITEM, TECHNIQUE, ITEM, SKILL])
        {
            actor.battle_commands = vec![command, SKILL, -1, -1, -1, -1, -1];
            actor.auto_battle = false;
        }
        database.items[0].use_skill = false;
        database.skills[0].scope = Skill::SCOPE_ALLY;
        let start = Start {
            keys: hesitate,
            allow_escape: false,
            ..Default::default()
        };
        battle(&format!("hesitate-{name}"), &database, start);
    }
}

/// Enemies who paralyze and confuse those who have already chosen
#[test]
fn states_come_and_go() {
    for (name, battle_type) in TYPES {
        let mut database = battle_database(battle_type);
        database.skills[0].state_effects = vec![false, true, true];
        database.skills[0].hit = 60;
        for state in &mut database.states[1..] {
            state.hold_turn = 1;
            state.auto_release_prob = 50;
        }
        for enemy in &mut database.enemies {
            enemy.actions.remove(0);
            enemy.agility = 90;
        }
        let start = Start {
            keys: browse::<3>,
            ..Default::default()
        };
        battle(&format!("paralyzed-{name}"), &database, start);
    }
}

#[test]
fn events_change_the_battle() {
    let member = |is_removed, id| command(EventCommand::CHANGE_PARTY_MEMBERS, &[is_removed, 0, id]);
    let hp = |actor_id, is_less, value| {
        command(
            EventCommand::CHANGE_HP,
            &[1, actor_id, is_less, 0, value, 1],
        )
    };
    let battle_command = |actor_id, is_new, id| {
        let change = EventCommand::CHANGE_BATTLE_COMMANDS;
        command(change, &[1, actor_id, id, is_new])
    };
    let say = |text| text_command(EventCommand::SHOW_MESSAGE, 0, text, &[]);
    let events: [(&str, Vec<EventCommand>); 8] = [
        ("party", vec![member(1, 1), testing::wait(5), member(0, 1)]),
        ("hp", vec![hp(2, 1, 30), hp(3, 0, 12), hp(1, 1, 9999)]),
        ("message", vec![say("Now it begins"), hp(1, 1, 5)]),
        ("flee", vec![command(EventCommand::FORCE_FLEE, &[0, 0, 0])]),
        (
            "enemies-flee",
            vec![command(EventCommand::FORCE_FLEE, &[1, 0, 0])],
        ),
        ("end", vec![command(EventCommand::TERMINATE_BATTLE, &[])]),
        ("over", vec![command(EventCommand::GAME_OVER, &[])]),
        (
            "commands",
            vec![battle_command(1, 0, ATTACK), battle_command(1, 1, ITEM)],
        ),
    ];
    for ((name, commands), (_, battle_type)) in events.into_iter().zip(TYPES.repeat(3)) {
        let mut database = battle_database(battle_type);
        database.troops[0].pages = vec![page(3, commands)];
        battle(&format!("events-{name}"), &database, Start::default());
    }
}

/// Another scene over the battle, after which the battle goes on
#[test]
fn settings_during_a_battle() {
    let mut database = battle_database(BattleCommands::BATTLE_TYPE_ALTERNATIVE);
    let options = command(EventCommand::OPEN_VIDEO_OPTIONS, &[]);
    database.troops[0].pages = vec![page(2, vec![options])];
    let start = Start {
        options: &["--engine", "rpg2k3e"],
        keys: browse::<5>,
        frames: 1500,
        ..Default::default()
    };
    battle("settings-scene", &database, start);
}

#[test]
fn settings_during_a_battle_test() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    settings_in_a_battle_test("settings-test", database);
}

/// The warnings on the screen count how often the original asks.
#[test]
fn actors_without_an_animation() {
    let mut database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    for actor in &mut database.actors[1..3] {
        actor.battler_animation = 99;
    }
    let start = Start {
        keys: fight,
        frames: 400,
        ..Default::default()
    };
    battle("no-animation", &database, start);
}

/// A setting of EasyRPG lets a bag have 255 of an item, and one more is in the hand.
#[test]
fn a_full_bag_and_a_weapon_that_is_an_item() {
    let mut database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    database.system.easyrpg_max_item_count = 255;
    database.system.easyrpg_battle_options = vec![0];
    for actor in &mut database.actors {
        actor.battle_commands = vec![ITEM, -1, -1, -1, -1, -1, -1];
    }
    let start = Start {
        commands: vec![command(EventCommand::CHANGE_ITEMS, &[0, 0, 1, 0, 255])],
        keys: browse::<1>,
        frames: 700,
        ..Default::default()
    };
    battle("full-bag", &database, start);
}

/// Settings of EasyRPG allow a maximum below 0.
#[test]
fn sp_below_0() {
    let mut database = battle_database(BattleCommands::BATTLE_TYPE_GAUGE);
    for max_sp in [-10, -7, i32::MIN, i32::MIN + 5] {
        database.system.easyrpg_max_actor_sp = max_sp;
        let start = Start {
            commands: vec![command(EventCommand::CHANGE_SP, &[0, 0, 0, 0, 5])],
            keys: fight,
            frames: 200,
            ..Default::default()
        };
        battle("sp-below-0", &database, start);
    }
}

/// A clock that ends the battle, and one that also runs in it but was already at its end
#[test]
fn timers() {
    let timer = |action, seconds| {
        command(
            EventCommand::TIMER_OPERATION,
            &[action, 0, seconds, 1, 1, 0],
        )
    };
    let database = battle_database(BattleCommands::BATTLE_TYPE_GAUGE);
    for seconds in [0, 5] {
        let start = Start {
            commands: vec![timer(0, seconds), timer(1, 0)],
            frames: 700,
            ..Default::default()
        };
        battle("timer", &database, start);
    }
}

/// The window with items also shows what the actor wears. It is not in the bag afterwards.
#[test]
fn equipment_is_only_shown() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    let (mut scene, mut game) = scene_of(database, SceneBattle2k3::start);
    game.party.add_item(&game.env, 2, 3);
    let before = game.party.data.clone();
    scene.base.show_items(&game, 1);
    assert_eq!(game.party.data, before);
    let window = &mut scene.base.item_window;
    let shown = [0, 1].map(|index| {
        window.list.index = index;
        window.item_id()
    });
    // The weapon, which has a skill, and the potions
    assert_eq!(shown, [1, 2]);
}

/// Somebody has to stand in front.
#[test]
fn all_go_to_the_front_if_nobody_is_there() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    let (_scene, mut game) = scene_of(database, SceneBattle2k3::start);
    let set_rows = |game: &mut Game, rows: [i32; 4]| {
        for (id, row) in (1..).zip(rows) {
            game.actors.get_mut(id).unwrap().data.row = row;
        }
    };
    let rows = |game: &Game| [1, 2, 3, 4].map(|id| game.actors.get(id).unwrap().data.row);
    set_rows(&mut game, [1, 1, 0, 1]);
    init_actors(&mut game);
    assert_eq!(rows(&game), [1, 1, 0, 1]);
    // The one in front is hidden
    game.battler_data_mut(BattlerId::Actor(3)).hidden = true;
    init_actors(&mut game);
    assert_eq!(rows(&game), [0; 4]);
}

#[test]
fn who_chooses_can_disappear() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_GAUGE);
    let (mut scene, mut game) = scene_of(database, SceneBattle2k3::start);
    for (state, next) in [
        (State::SelectCommand, State::SelectActor),
        // The action that runs is not disturbed
        (State::Battle, State::Battle),
    ] {
        scene.set_active_actor(&game, 1);
        assert_eq!(scene.base.active_actor, Some(2));
        scene.set_state(&mut game, state);
        // The last step of these states does nothing
        scene.base.substate = 9;
        game.battler_data_mut(BattlerId::Actor(2)).hidden = true;
        scene.process_scene_action(&mut game);
        assert_eq!((scene.base.active_actor, scene.base.state), (None, next));
        game.battler_data_mut(BattlerId::Actor(2)).hidden = false;
    }
}

/// `PrepareBattleAction`: what was chosen may not be possible any more.
#[test]
fn actions_that_are_not_possible_any_more() {
    use crate::engine::algorithm::Kind;
    let database = battle_database(BattleCommands::BATTLE_TYPE_GAUGE);
    let (_scene, mut game) = scene_of(database, SceneBattle2k3::start);
    let actor = BattlerId::Actor(1);
    let db = game.env.db.clone();
    let kind_after = |game: &mut Game, chosen: Algorithm| {
        game.battler_data_mut(actor).set_algorithm(chosen);
        scene_battle::prepare_battle_action(game, actor);
        let algorithm = &game.battler_data(actor).algorithm;
        algorithm.as_ref().unwrap().kind.clone()
    };
    let target = Target::One(BattlerId::Actor(2));
    game.party.add_item(&game.env, 2, 1);
    let potion = Algorithm::item(&game, actor, target, &db.items[1]);
    assert!(matches!(
        kind_after(&mut game, potion.clone()),
        Kind::Item { .. }
    ));
    game.party.add_item(&game.env, 2, -1);
    assert_eq!(kind_after(&mut game, potion), Kind::None);
    let nothing = Algorithm::do_nothing(actor);
    assert_eq!(kind_after(&mut game, nothing.clone()), Kind::DoNothing);

    let (mut battler, env) = game.battler_mut(actor);
    battler.add_state(env, PARALYZED, true);
    assert_eq!(kind_after(&mut game, nothing), Kind::None);
}

#[test]
fn troops_that_do_not_exist() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_GAUGE);
    let mut game = testing::game_with(database, map_with(vec![]));
    for troop_id in [i32::MIN, 0, 4] {
        let args = BattleArgs {
            troop_id,
            ..Default::default()
        };
        assert!(SceneBattle2k3::start(&mut game, args).is_none());
    }
    // The original counts these as won
    assert_eq!(game.party.data.victories, 3);
}

/// Frames until the scene goes on
fn frames_of_wait(scene: &mut SceneBattle2k3, game: &Game) -> i32 {
    (1..200).find(|_| scene.base.check_wait(game)).unwrap()
}

#[test]
fn buttons_change_the_wait() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    let (mut scene, mut game) = scene_of(database, SceneBattle2k3::start);
    assert!(scene.base.check_wait(&game));
    scene.base.set_wait(10, 80);
    assert_eq!(frames_of_wait(&mut scene, &game), 80);
    game.input.update(&[Button::Decision]);
    scene.base.set_wait(10, 80);
    assert_eq!(frames_of_wait(&mut scene, &game), 10);
    // As long as this one is down, nothing goes on
    game.input.update(&[Button::Cancel]);
    scene.base.set_wait(10, 80);
    assert!((0..200).all(|_| !scene.base.check_wait(&game)));
    assert_eq!(scene.base.wait, 80);
}

/// The algorithms that options choose. They come before the database only in a test.
#[test]
fn algorithms_of_the_options() {
    let cases: [(&[&str], i32); 4] = [
        (&["--autobattle-algo", "ATTACK", "--test-play"], 1),
        (
            &["--autobattle-algo", "ATTACK", "--enemyai-algo", "RPG_RT+"],
            1,
        ),
        (
            &["--autobattle-algo", "RPG_RT+", "--enemyai-algo", "RPG_RT+"],
            -1,
        ),
        (&["--enemyai-algo", "nothing", "--test-play"], 1),
    ];
    for (options, number) in cases {
        let mut database = battle_database(BattleCommands::BATTLE_TYPE_GAUGE);
        // Nobody chooses
        database.system.easyrpg_battle_options = vec![1];
        database.system.easyrpg_default_actorai = number;
        database.system.easyrpg_default_enemyai = number;
        let start = Start {
            keys: fight,
            options,
            ..Default::default()
        };
        battle("algorithms", &database, start);
    }
}
