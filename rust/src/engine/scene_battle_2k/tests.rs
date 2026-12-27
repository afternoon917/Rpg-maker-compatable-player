//! Whole battles that are compared with the original, and what needs no battle.

use super::*;
use crate::engine::algorithm::Target;
use crate::engine::input::Button;
use crate::engine::scene_battle::testing::*;
use crate::engine::testing::{self, command, no_keys, text_command};
use crate::lcf::{Database, EventCommand, Skill, Terms};

/// The games that can have these battles
#[derive(Clone, Copy)]
struct Version {
    name: &'static str,
    ldb_id: i32,
    /// The terms are whole sentences.
    is_english: bool,
    /// Actors of 2003 have the commands of 2000.
    has_common_commands: bool,
}

const V2000: Version = Version {
    name: "2000",
    ldb_id: 2000,
    is_english: false,
    has_common_commands: false,
};
const V2000E: Version = Version {
    name: "2000e",
    is_english: true,
    ..V2000
};
const V2003: Version = Version {
    name: "2003",
    ldb_id: 2003,
    ..V2000
};
const V2003E: Version = Version {
    name: "2003e",
    is_english: true,
    has_common_commands: true,
    ..V2003
};
const VERSIONS: [Version; 4] = [V2000, V2000E, V2003, V2003E];

impl Version {
    /// The game of [`battle_database`] with texts for these battles. All actors are chosen for.
    /// Troop 4 has more names than the windows have lines.
    fn database(self) -> Database {
        let mut database = battle_database(0);
        let system = &mut database.system;
        system.ldb_id = self.ldb_id;
        if self.ldb_id == 2003 {
            system.easyrpg_use_rpg2k_battle_system = true;
            system.easyrpg_use_rpg2k_battle_commands = self.has_common_commands;
            system.easyrpg_battle_use_rpg2ke_strings = self.is_english;
        }
        set_texts(&mut database, self.is_english);
        for actor in &mut database.actors {
            actor.auto_battle = false;
            actor.final_level = 50;
        }
        // What the actor calls its skills
        database.actors[1].rename_skill = true;
        database.actors[1].skill_name = "Songs".into();
        if self.ldb_id == 2000 {
            for skill in &mut database.skills {
                skill.r#type = Skill::TYPE_NORMAL;
            }
        }
        let mut many = database.troops[0].clone();
        many.id = 4;
        many.members = (0..3).flat_map(|_| many.members.clone()).collect();
        many.members.truncate(8);
        for (member, id) in many.members.iter_mut().zip(1..) {
            member.id = id;
            member.x = 30 * id;
        }
        database.troops.push(many);
        database
    }

    fn battle(self, name: &str, database: &Database, start: Start) -> Game {
        let options: &[&str] = match self.ldb_id {
            2000 if self.is_english => &["--engine", "rpg2ke"],
            _ => &[],
        };
        let start = Start { options, ..start };
        battle(&format!("{name}-{}", self.name), database, start)
    }
}

/// With and without places for the names. Some are too long for a line.
fn set_texts(database: &mut Database, is_english: bool) {
    let text = |short: &str, sentence: &str| match is_english {
        true => sentence.to_owned(),
        false => short.to_owned(),
    };
    let long = "%S loses quite a lot of what it had: %V of its many %U";
    database.terms = Terms {
        encounter: text(
            " is here",
            "A %S is standing in the way and looks quite angry",
        ),
        special_combat: text("You begin", "You are the first who begin"),
        escape_success: text("Away", "You got away"),
        escape_failure: text("No way out", "No way out of here, and nobody helps"),
        victory: text(
            "Victory",
            "The party has won this fight, and it was not easy",
        ),
        exp_received: text("experience", "Each gets %V %U"),
        gold_recieved_a: text("Found", "%V%U for the party"),
        item_recieved: text(" received", "One %S is in the bag"),
        level_up: text("reached", "%S reaches %U %V"),
        skill_learned: text(" learned", "%S learns %O"),
        attacking: text(" attacks", "%S attacks"),
        enemy_critical: text("A hard blow", "%S hits %O hard"),
        actor_critical: text("A good blow", "%S hits %O well"),
        defending: text(" waits", "%S waits"),
        observing: text(" looks", "%S looks around"),
        focus: text(" breathes", "%S breathes deeply"),
        autodestruction: text(" explodes", "%S explodes"),
        enemy_escape: text(" flees", "%S flees"),
        enemy_transform: text(" changes", "%S changes"),
        enemy_damaged: text(" hurt", "%S has %V less %U"),
        enemy_undamaged: text(" is well", "%S is well"),
        actor_damaged: text(" lost", long),
        actor_undamaged: text(" smiles", "%S smiles"),
        skill_failure_a: text(" sees nothing", "%O sees nothing of %S"),
        skill_failure_b: text(" does not mind", "%O does not mind"),
        skill_failure_c: text(" is too fast", "%O is too fast"),
        dodge: text(" steps back", "%O steps back"),
        use_item: text(" used", "%S uses %O"),
        hp_recovery: text(" recovered", "%S has %V more %U"),
        parameter_increase: text(" more", "%U of %S: %V more"),
        parameter_decrease: text(" less", "%U of %S: %V less"),
        enemy_hp_absorbed: text(" stolen", "%S takes %V %U from %O"),
        actor_hp_absorbed: text(" gone", "%S gets %V %U out of %O"),
        resistance_increase: text(" is stronger", "%S resists %O"),
        resistance_decrease: text(" is weaker", "%S fears %O"),
        command_attack: "Attack".into(),
        command_skill: "Skill".into(),
        command_defend: "Defend".into(),
        command_item: "Item".into(),
        health_points: "HP".into(),
        spirit_points: "SP".into(),
        ..database.terms.clone()
    };
    for state in &mut database.states {
        let name = state.name.to_lowercase();
        state.message_actor = text(&format!(" is {name}"), &format!("%S is {name}"));
        state.message_enemy = text(&format!(" gets {name}"), &format!("%S gets {name}"));
        state.message_already = text(&format!(" was {name}"), &format!("%S was {name}"));
        state.message_affected = text(&format!(" stays {name}"), &format!("%S stays {name}"));
        state.message_recovery = text(&format!(" not {name}"), &format!("%S not {name}"));
    }
    for skill in &mut database.skills {
        skill.using_message1 = text(" calls", "%S calls %O");
        if skill.id % 2 == 0 {
            skill.using_message2 = text("and sings", "and %S sings");
        }
    }
}

/// When the options are there, if nobody has pressed a button before. Eight enemies need the most.
const OPTIONS_FRAME: i32 = 320;

/// Presses one after the other as soon as the options are there. `None` waits.
fn press(frame: i32, buttons: &[Option<Button>]) -> Vec<Button> {
    let frame = frame - OPTIONS_FRAME;
    if frame < 0 || frame % 12 != 0 {
        return vec![];
    }
    let button = buttons.get(frame as usize / 12).copied().flatten();
    button.into_iter().collect()
}

const OK: Option<Button> = Some(Button::Decision);
const BACK: Option<Button> = Some(Button::Cancel);
const DOWN: Option<Button> = Some(Button::Down);
const RIGHT: Option<Button> = Some(Button::Right);

fn choose_and_go_back(frame: i32) -> Vec<Button> {
    #[rustfmt::skip]
    let buttons = [
        // Attack, and back to the options
        OK, OK, DOWN, BACK, BACK,
        // Skills: out of the window, from a target, and once more with the old cursor
        OK, DOWN, OK, RIGHT, BACK, OK, OK, BACK, BACK, BACK,
        // Items
        OK, DOWN, DOWN, DOWN, OK, BACK, OK, OK, BACK, BACK, BACK,
        // The first two defend, the third goes back from everything
        OK, DOWN, DOWN, OK, OK, OK, DOWN, OK, BACK, DOWN, DOWN, OK, BACK, BACK, BACK, BACK,
        // Two attack
        OK, OK, OK, OK, DOWN, OK, BACK, BACK, BACK, BACK,
    ];
    press(frame, &buttons)
}

fn choose_first(frame: i32) -> Vec<Button> {
    press(frame, &[OK])
}

fn choose_second(frame: i32) -> Vec<Button> {
    press(frame, &[DOWN, OK])
}

fn choose_third(frame: i32) -> Vec<Button> {
    press(frame, &[DOWN, DOWN, OK])
}

/// Closes messages.
fn read(frame: i32) -> Vec<Button> {
    match frame > OPTIONS_FRAME && frame % 25 == 0 {
        true => vec![Button::Decision],
        false => vec![],
    }
}

fn then_read(frame: i32, first: Keys) -> Vec<Button> {
    match frame < OPTIONS_FRAME + 60 {
        true => first(frame),
        false => read(frame),
    }
}

/// The texts at the start go on faster. Then nobody chooses.
fn hurry(frame: i32) -> Vec<Button> {
    match frame {
        ..90 => vec![Button::Decision],
        _ => vec![],
    }
}

#[test]
fn enemies_introduce_themselves() {
    for version in VERSIONS {
        let mut database = version.database();
        for (troop_id, first_strike, keys) in [
            (4, true, no_keys as Keys),
            (4, false, hurry),
            (1, false, no_keys),
            (3, true, hurry),
        ] {
            let start = Start {
                troop_id,
                first_strike,
                keys,
                frames: OPTIONS_FRAME + 20,
                ..Default::default()
            };
            version.battle("enemies", &database, start);
        }
        // Nobody is there to say something, or there is nothing to say.
        database.terms.encounter.clear();
        database.terms.special_combat.clear();
        for member in &mut database.troops[0].members {
            member.invisible = true;
        }
        for troop_id in [1, 4] {
            let start = Start {
                troop_id,
                first_strike: true,
                keys: no_keys,
                frames: OPTIONS_FRAME,
                ..Default::default()
            };
            version.battle("enemies", &database, start);
        }
    }
}

#[test]
fn every_way_back() {
    for version in VERSIONS {
        for (troop_id, screen) in [(4, (320, 240)), (1, (416, 240)), (4, (400, 300))] {
            let database = version.database();
            let start = Start {
                troop_id,
                screen,
                keys: choose_and_go_back,
                frames: OPTIONS_FRAME + 12 * 58,
                ..Default::default()
            };
            let game = version.battle("back", &database, start);
            // Nobody has done anything.
            assert_eq!(game.party.data.turns, 0);
        }
    }
}

/// The options of EasyRPG that end a battle at once
#[test]
fn spoils() {
    for version in VERSIONS {
        let mut database = version.database();
        database.system.easyrpg_battle_options = vec![3];
        let start = |troop_id| Start {
            troop_id,
            keys: |frame| then_read(frame, choose_first),
            frames: 1400,
            ..Default::default()
        };
        let game = version.battle("spoils", &database, start(2));
        assert_eq!((game.party.data.victories, game.party.data.gold), (1, 50));
        assert!(game.actors.get(1).unwrap().data.level > 1);
        // Nothing, and no text for the victory
        database.terms.victory.clear();
        version.battle("spoils", &database, start(3));
        // More than fits into the window
        for enemy in &mut database.enemies {
            (enemy.exp, enemy.gold) = (5000, 999_999);
            (enemy.drop_id, enemy.drop_prob) = (3, 100);
        }
        let game = version.battle("spoils", &database, start(4));
        assert_eq!(game.party.data.victories, 1);
    }
}

/// Japanese games have particles between names and numbers.
#[test]
fn japanese_sentences() {
    let mut database = V2000.database();
    for (skill, number) in database.skills.iter_mut().zip(0..) {
        skill.affect_sp = number % 2 == 0;
        skill.affect_attack = number % 3 == 0;
        skill.affect_defense = number % 3 == 1;
        skill.affect_spirit = number % 3 == 2;
        skill.affect_agility = number % 2 == 1;
        skill.affect_attr_defence = true;
        skill.absorb_damage = number % 3 == 1;
        skill.hit = 90;
    }
    for (troop_id, keys) in [
        (1, mash::<1> as Keys),
        (2, mash::<2>),
        (1, mash::<3>),
        (2, fight),
    ] {
        let start = Start {
            troop_id,
            keys,
            frames: 2500,
            options: &["--encoding", "932"],
            ..Default::default()
        };
        battle("japanese", &database, start);
    }
}

#[test]
fn defeat_by_choice() {
    for version in VERSIONS {
        let mut database = version.database();
        database.system.easyrpg_battle_options = vec![2, 4];
        let start = Start {
            keys: |frame| then_read(frame, choose_second),
            commands: vec![command(EventCommand::MESSAGE_OPTIONS, &[1, 0, 1, 0])],
            frames: 700,
            ..Default::default()
        };
        let game = version.battle("defeat", &database, start);
        assert_eq!(game.party.data.defeats, 1);
    }
}

/// The first strike lets every escape succeed.
#[test]
fn escape_at_the_first_strike() {
    for version in VERSIONS {
        let database = version.database();
        for allow_escape in [true, false] {
            let start = Start {
                allow_escape,
                first_strike: true,
                keys: choose_third,
                frames: OPTIONS_FRAME + 250,
                ..Default::default()
            };
            let game = version.battle("escape", &database, start);
            assert_eq!(game.party.data.escapes, i32::from(allow_escape));
        }
    }
}

/// Events in the turn 0, before somebody can choose
#[test]
fn events_before_the_first_turn() {
    let member = |is_removed, id| command(EventCommand::CHANGE_PARTY_MEMBERS, &[is_removed, 0, id]);
    let kill = |id| command(EventCommand::CHANGE_HP, &[1, id, 1, 0, 9999, 1]);
    let say = |text| text_command(EventCommand::SHOW_MESSAGE, 0, text, &[]);
    let flee = |who| command(EventCommand::FORCE_FLEE, &[who, 0, 0]);
    let events: [(&str, Vec<EventCommand>); 9] = [
        ("party", vec![member(1, 1), testing::wait(5), member(0, 1)]),
        ("message", vec![say("Now it begins"), kill(1)]),
        ("leave", vec![kill(2), member(1, 3)]),
        ("flee", vec![flee(0)]),
        ("enemies-flee", vec![flee(1)]),
        ("end", vec![command(EventCommand::TERMINATE_BATTLE, &[])]),
        ("over", vec![command(EventCommand::GAME_OVER, &[])]),
        ("defeat", (1..=ACTORS).map(kill).collect()),
        ("nobody", (1..=ACTORS).map(|id| member(1, id)).collect()),
    ];
    for ((name, commands), number) in events.into_iter().zip(0..) {
        let version = VERSIONS[number % 4];
        let mut database = version.database();
        let mut pages = vec![page(0, commands)];
        pages[0].condition.turn_b = 0;
        database.troops[0].pages = pages;
        let start = Start {
            keys: read_without_choice,
            frames: 700,
            ..Default::default()
        };
        version.battle(&format!("event-{name}"), &database, start);
    }
}

/// Closes messages, but goes back from each choice.
fn read_without_choice(frame: i32) -> Vec<Button> {
    match frame % 40 {
        0 => vec![Button::Decision],
        20 => vec![Button::Cancel],
        _ => vec![],
    }
}

/// Somebody who plays: all kinds of actions, with all kinds of ways back
#[test]
fn whole_battles() {
    let all_keys: [(&str, Keys); 6] = [
        ("mash", mash::<1>),
        ("mash", mash::<2>),
        ("browse", browse::<1>),
        ("browse", browse::<2>),
        ("hesitate", hesitate),
        ("fight", fight),
    ];
    for version in VERSIONS {
        for ((name, keys), number) in all_keys.into_iter().zip(0..) {
            let database = version.database();
            let start = Start {
                troop_id: if number % 2 == 0 { 1 } else { 4 },
                allow_escape: number % 3 != 0,
                keys,
                frames: 3500,
                ..Default::default()
            };
            version.battle(name, &database, start);
        }
    }
}

/// The second option, and actors who always choose alone
#[test]
fn automatic_battles() {
    for version in VERSIONS {
        let mut database = version.database();
        for (number, keys) in [(0, slow_second as Keys), (1, fight)] {
            for (actor, id) in database.actors.iter_mut().zip(0..) {
                actor.auto_battle = number == 1 && id % 2 == 0;
            }
            let start = Start {
                allow_escape: false,
                keys,
                frames: 3000,
                ..Default::default()
            };
            let game = version.battle("auto", &database, start);
            assert!(game.party.data.turns > 0);
        }
    }
}

/// The second option again and again
fn slow_second(frame: i32) -> Vec<Button> {
    match frame % 100 {
        // Goes to the first one if it is somewhere else, for example in a list of commands
        10 | 20 | 30 => vec![Button::Cancel],
        50 => vec![Button::Down],
        60 => vec![Button::Decision],
        _ => vec![],
    }
}

/// The third option again and again. The cursor stays there.
fn always_third(frame: i32) -> Vec<Button> {
    match frame - OPTIONS_FRAME {
        0 | 12 => vec![Button::Down],
        time if time > 12 && time % 15 == 0 => vec![Button::Decision],
        _ => vec![],
    }
}

/// It gets easier each time.
#[test]
fn escape_after_a_failure() {
    for version in VERSIONS {
        let mut database = version.database();
        for enemy in &mut database.enemies {
            enemy.agility = 65;
        }
        let start = Start {
            keys: always_third,
            frames: 4000,
            ..Default::default()
        };
        let game = version.battle("escape-again", &database, start);
        let data = &game.party.data;
        assert!(data.turns > 0 && data.escapes == 1, "{} turns", data.turns);
    }
}

#[test]
fn victory_and_defeat() {
    for version in VERSIONS {
        let mut database = version.database();
        let start = |troop_id| Start {
            troop_id,
            keys: fight,
            frames: 3000,
            ..Default::default()
        };
        let game = version.battle("victory", &database, start(2));
        assert_eq!((game.party.data.victories, game.party.data.gold), (1, 50));
        for enemy in &mut database.enemies {
            (enemy.attack, enemy.agility) = (900, 300);
            enemy.actions.truncate(1);
        }
        let game = version.battle("defeat", &database, start(1));
        assert_eq!(game.party.data.defeats, 1);
    }
}

/// The message of a victory hides the last text of the battle at once, whatever the game wants.
#[test]
fn messages_are_never_transparent() {
    for version in VERSIONS {
        let start = Start {
            troop_id: 2,
            commands: vec![command(EventCommand::MESSAGE_OPTIONS, &[1, 1, 1, 0])],
            keys: fight,
            frames: 3000,
            ..Default::default()
        };
        let game = version.battle("transparent", &version.database(), start);
        assert_eq!(game.party.data.victories, 1);
    }
}

/// Each actor can do only one thing. Things that are chosen twice can be gone at the second time.
#[test]
fn items_and_skills_in_detail() {
    fn items(frame: i32) -> Vec<Button> {
        only::<3>(frame)
    }
    fn skills(frame: i32) -> Vec<Button> {
        only::<1>(frame)
    }
    for version in [V2000, V2000E, V2003E] {
        for (name, keys) in [("items", items as Keys), ("skills", skills)] {
            let mut database = version.database();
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
                keys,
                frames: 4000,
                ..Default::default()
            };
            version.battle(&format!("only-{name}"), &database, start);
        }
    }
}

/// Goes to one of the commands, chooses something there and a target.
fn only<const COMMAND: i32>(frame: i32) -> Vec<Button> {
    let (step, round) = (frame % 160 / 10, frame / 160);
    if frame % 10 != 0 {
        return vec![];
    }
    match step {
        1 => vec![Button::Decision],
        step if (3..3 + COMMAND).contains(&step) => vec![Button::Down],
        7 | 12 | 14 => vec![Button::Decision],
        8 if round & 1 != 0 => vec![Button::Right],
        9 if round & 2 != 0 => vec![Button::Down],
        10 if round & 4 != 0 => vec![Button::Down],
        13 if round % 3 == 0 => vec![Button::Down],
        _ => vec![],
    }
}

/// Some who cannot choose, or nobody can. Then the turns go on without the options.
#[test]
fn states_that_keep_from_choosing() {
    let state =
        |actor_id, state_id| command(EventCommand::CHANGE_CONDITION, &[1, actor_id, 0, state_id]);
    for version in VERSIONS {
        for (name, states) in [
            ("some", vec![state(1, CONFUSED), state(3, PARALYZED)]),
            ("last", vec![state(4, PARALYZED), state(3, DEAD)]),
            ("all", (1..=ACTORS).map(|id| state(id, PARALYZED)).collect()),
        ] {
            let mut database = version.database();
            for state in &mut database.states[1..] {
                state.hold_turn = 3;
                state.auto_release_prob = 30;
            }
            let start = Start {
                commands: states,
                keys: browse::<3>,
                frames: 3000,
                ..Default::default()
            };
            version.battle(&format!("states-{name}"), &database, start);
        }
    }
}

/// Enemies who paralyze and confuse those who have already chosen
#[test]
fn states_come_and_go() {
    for version in VERSIONS {
        let mut database = version.database();
        database.skills[0].state_effects = vec![false, true, true];
        database.skills[0].hit = 60;
        for state in &mut database.states[1..] {
            state.hold_turn = 1;
            state.auto_release_prob = 50;
        }
        for enemy in &mut database.enemies {
            enemy.actions.remove(0);
        }
        let start = Start {
            keys: browse::<4>,
            frames: 4000,
            ..Default::default()
        };
        version.battle("paralyzed", &database, start);
    }
}

/// All kinds of commands of 2003. The window leaves the flight and the holes out, but the choice
/// counts them.
#[test]
fn commands_of_2003() {
    let commands = [
        [SPECIAL, MAGIC, TECHNIQUE, -1, -1, -1, -1],
        [ESCAPE, ATTACK, 0, ITEM, -1, -1, -1],
        [0, SKILL, DEFENSE, -1, -1, -1, -1],
        [MAGIC, 99, SPECIAL, ATTACK, -1, -1, -1],
    ];
    let mut database = V2003.database();
    for (actor, commands) in database.actors.iter_mut().zip(commands) {
        actor.battle_commands = commands.into();
    }
    for keys in [mash::<3>, mash::<4>, browse::<5>, browse::<6>] {
        let start = Start {
            keys,
            frames: 3000,
            ..Default::default()
        };
        V2003.battle("commands", &database, start);
    }
}

#[test]
fn events_between_the_actions() {
    let member = |is_removed, id| command(EventCommand::CHANGE_PARTY_MEMBERS, &[is_removed, 0, id]);
    let hp = |actor_id, is_less, value| {
        command(
            EventCommand::CHANGE_HP,
            &[1, actor_id, is_less, 0, value, 1],
        )
    };
    let say = |text| text_command(EventCommand::SHOW_MESSAGE, 0, text, &[]);
    let flee = |who| command(EventCommand::FORCE_FLEE, &[who, 0, 0]);
    let events: [(&str, Vec<EventCommand>); 7] = [
        ("party", vec![member(1, 1), testing::wait(5), member(0, 1)]),
        ("hp", vec![hp(2, 1, 30), hp(3, 0, 12), hp(1, 1, 9999)]),
        ("message", vec![say("Now it begins"), hp(1, 1, 5)]),
        ("flee", vec![flee(0)]),
        ("enemies-flee", vec![flee(1)]),
        ("end", vec![command(EventCommand::TERMINATE_BATTLE, &[])]),
        ("over", vec![command(EventCommand::GAME_OVER, &[])]),
    ];
    for ((name, commands), number) in events.into_iter().zip(0..) {
        for version in [VERSIONS[number % 4], VERSIONS[(number + 1) % 4]] {
            let mut database = version.database();
            database.troops[0].pages = vec![page(2, commands.clone())];
            let start = Start {
                keys: mash::<5>,
                frames: 4000,
                ..Default::default()
            };
            version.battle(&format!("events-{name}"), &database, start);
        }
    }
}

/// Another scene over the battle, after which the battle goes on
#[test]
fn settings_during_a_battle() {
    let mut database = V2003.database();
    let options = command(EventCommand::OPEN_VIDEO_OPTIONS, &[]);
    database.troops[0].pages = vec![page(2, vec![options])];
    let start = Start {
        options: &["--engine", "rpg2k3e"],
        keys: browse::<5>,
        frames: 3000,
        ..Default::default()
    };
    battle("settings-scene-2k", &database, start);
}

#[test]
fn settings_during_a_battle_test() {
    settings_in_a_battle_test("settings-test-2k", V2000.database());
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
    for version in VERSIONS {
        for seconds in [0, 12] {
            let start = Start {
                commands: vec![timer(0, seconds), timer(1, 0)],
                frames: 1200,
                ..Default::default()
            };
            version.battle("timer", &version.database(), start);
        }
    }
}

/// Who attacks first with its weapon does so, whatever its agility is. That is only for attacks.
#[test]
fn preemptive_weapons_come_first() {
    let mut database = V2000.database();
    database.items[0].preemptive = true;
    for actor in &mut database.actors {
        actor.initial_equipment.weapon_id = i16::from(actor.id == 3);
    }
    let (mut scene, mut game) = scene_of(database, SceneBattle2k::start);
    let ids = [1, 2, 3].map(BattlerId::Actor);
    let mut first = |is_attack: bool| {
        scene.base.battle_actions = ids.into();
        for id in ids {
            let target = Target::One(BattlerId::Enemy(0));
            let action = match is_attack {
                true => Algorithm::normal(&game, id, target),
                false => Algorithm::do_nothing(id),
            };
            game.battler_data_mut(id).set_algorithm(action);
        }
        scene.create_execution_order(&mut game);
        scene.base.battle_actions[0]
    };
    assert_eq!(first(true), BattlerId::Actor(3));
    assert_eq!(first(false), BattlerId::Actor(1));
}

/// An event of a game of 2003 can choose the system of its battle. What an event of the battle
/// sets later is only for what it does itself: the scene and its numbers for lost HP stay.
#[test]
fn events_choose_the_system() {
    let flag = |value| {
        let code = EventCommand::EASYRPG_SET_INTERPRETER_FLAG;
        text_command(code, 0, "rpg2k-battle", &[0, value])
    };
    let mut database = battle_database(0);
    database.system.ldb_id = 2003;
    for (name, before, inside) in [("before", 1, 0), ("inside", 0, 1)] {
        let hurt = command(EventCommand::CHANGE_MONSTER_HP, &[0, 1, 0, 3, 0]);
        database.troops[0].pages = vec![page(1, vec![flag(inside), hurt])];
        let start = Start {
            commands: vec![flag(before)],
            frames: 500,
            options: &["--patch-easyrpg"],
            ..Default::default()
        };
        battle(&format!("system-{name}"), &database, start);
    }
}
