//! Whole battles that are compared with the original, and what needs no battle.

use super::*;
use crate::engine::testing::{
    self, Case, Image, command, compare_with_original, database, event, map_with, text_command,
    wave,
};
use crate::lcf::{
    Animation, AnimationCellData, AnimationFrame, BattleCommand, BattlerAnimation,
    BattlerAnimationPose, Database, Enemy, EnemyAction, EventCommand, EventPage, Item, Learning,
    Parameters, Skill, Sound, Troop, TroopMember, TroopPage, TroopPageCondition,
    TroopPageConditionFlags,
};

/// The parties of these tests
const ACTORS: i32 = 4;

const ATTACK: i32 = 1;
const SKILL: i32 = 2;
const MAGIC: i32 = 3;
const DEFENSE: i32 = 4;
const ITEM: i32 = 5;
const ESCAPE: i32 = 6;
const SPECIAL: i32 = 7;
const TECHNIQUE: i32 = 8;

const DEAD: i32 = BattlerState::DEATH_ID;
const CONFUSED: i32 = 2;
const PARALYZED: i32 = 3;

fn sound(name: &str) -> Sound {
    Sound {
        name: name.into(),
        ..Default::default()
    }
}

/// Four actors who are quite different, against three kinds of enemies. Troop 1 lives long,
/// troop 2 is weak and leaves something, troop 3 is one enemy.
fn battle_database(battle_type: i32) -> Database {
    let mut database = database();
    let system = &mut database.system;
    system.system_name = "system".into();
    system.system2_name = "system2".into();
    system.party = (1..=ACTORS as i16).collect();
    system.battletest_background = "back".into();
    system.enemy_attack_se = sound("sound1");
    system.actor_damaged_se = sound("sound1");
    system.enemy_death_se = sound("sound2");
    system.escape_se = sound("sound2");
    system.decision_se = sound("sound3");
    system.cancel_se = sound("sound4");
    system.buzzer_se = sound("sound5");
    system.cursor_se = sound("sound6");
    let terms = &mut database.terms;
    terms.battle_fight = "Fight".into();
    terms.battle_auto = "Auto".into();
    terms.battle_escape = "Run".into();
    terms.battle_start = "They come".into();
    terms.special_combat = "First!".into();
    terms.easyrpg_battle2k3_special_combat_back = "Behind!".into();
    terms.escape_failure = "No way out".into();
    terms.victory = "Victory".into();
    terms.defeat = "Defeat".into();
    terms.exp_received = "experience".into();
    terms.gold_recieved_a = "Found".into();
    terms.gold_recieved_b = ".".into();
    terms.item_recieved = "received".into();
    terms.gold = "G".into();
    terms.level = "Level".into();
    terms.level_up = "reached".into();
    terms.skill_learned = "learned".into();
    terms.hp_short = "HP".into();
    terms.sp_short = "SP".into();
    terms.normal_status = "Normal".into();
    terms.miss = "Miss".into();

    database.actors = (1..=ACTORS).map(actor).collect();
    database.skills = skills();
    database.items = items();
    let state = |id, name: &str, restriction, color| BattlerState {
        id,
        name: name.into(),
        restriction,
        color,
        priority: 50,
        ..Default::default()
    };
    database.states = vec![
        state(DEAD, "Dead", BattlerState::RESTRICTION_DO_NOTHING, 5),
        state(
            CONFUSED,
            "Confused",
            BattlerState::RESTRICTION_ATTACK_ALLY,
            7,
        ),
        state(
            PARALYZED,
            "Paralyzed",
            BattlerState::RESTRICTION_DO_NOTHING,
            9,
        ),
    ];
    let command = |id, kind, name: &str| BattleCommand {
        id,
        r#type: kind,
        name: name.into(),
    };
    database.battlecommands = BattleCommands {
        battle_type,
        placement: BattleCommands::PLACEMENT_MANUAL,
        commands: vec![
            command(ATTACK, BattleCommand::TYPE_ATTACK, "Attack"),
            command(SKILL, BattleCommand::TYPE_SKILL, "Skill"),
            command(MAGIC, BattleCommand::TYPE_SUBSKILL, "Magic"),
            command(DEFENSE, BattleCommand::TYPE_DEFENSE, "Defense"),
            command(ITEM, BattleCommand::TYPE_ITEM, "Item"),
            command(ESCAPE, BattleCommand::TYPE_ESCAPE, "Escape"),
            command(SPECIAL, BattleCommand::TYPE_SPECIAL, "Special"),
            command(TECHNIQUE, BattleCommand::TYPE_SUBSKILL, "Technique"),
        ],
        ..Default::default()
    };
    let pose = |id| BattlerAnimationPose {
        id,
        battler_name: "hero".into(),
        battler_index: (id - 1) % 8,
        ..Default::default()
    };
    database.battleranimations = vec![BattlerAnimation {
        id: 1,
        speed: 10,
        poses: (1..=12).map(pose).collect(),
        ..Default::default()
    }];
    database.animations = vec![animation()];
    database.enemies = enemies();
    let troop = |id, members: &[(i32, i32, i32)]| Troop {
        id,
        members: (1..)
            .zip(members)
            .map(|(id, &(enemy_id, x, y))| TroopMember {
                id,
                enemy_id,
                x,
                y,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    database.troops = vec![
        troop(1, &[(1, 60, 60), (2, 110, 100), (1, 50, 130)]),
        troop(2, &[(3, 90, 70), (3, 70, 120)]),
        troop(3, &[(1, 100, 90)]),
    ];
    database
}

fn actor(id: i32) -> lcf::Actor {
    let mut actor = lcf::Actor {
        id,
        name: ["Alex", "Brian With A Long Name", "Carol", "Dai"][id as usize - 1].into(),
        face_name: "faces".into(),
        face_index: 3 * id,
        battle_commands: match id {
            // Places without a command are in the middle
            1 => vec![ATTACK, 0, SKILL, DEFENSE, ITEM, -1, -1],
            2 => vec![ATTACK, MAGIC, TECHNIQUE, ESCAPE, -1, -1, -1],
            3 => vec![SPECIAL, ITEM, MAGIC, 99, ATTACK, -1, -1],
            _ => vec![ATTACK, DEFENSE, 0, -1, -1, -1, -1],
        },
        battle_x: 200 + 20 * id,
        battle_y: 60 + 28 * id,
        auto_battle: id == 4,
        ..Default::default()
    };
    actor.setup(lcf::Engine::Rm2k3);
    actor.exp_base = 20;
    actor.exp_inflation = 5;
    let curve = |value: i32| (0..99).map(|level| (value + level) as i16).collect();
    actor.parameters = Parameters {
        maxhp: curve(200 + 50 * id),
        maxsp: curve(70 * id),
        attack: curve(40 + 10 * id),
        defense: curve(20),
        spirit: curve(40),
        agility: curve(70 - 10 * id),
    };
    let skill = |(level, skill_id)| Learning {
        id: skill_id,
        level,
        skill_id,
    };
    let skills = [(1, 1), (1, 2), (1, 3), (1, 4), (1, 5), (2, 6)];
    actor.skills = skills.map(skill).into();
    actor.initial_equipment.weapon_id = 1;
    actor
}

fn skills() -> Vec<Skill> {
    let skill = |id, kind, scope, name: &str| Skill {
        id,
        r#type: kind,
        scope,
        name: name.into(),
        description: format!("About {name}"),
        occasion_battle: true,
        affect_hp: true,
        power: 30,
        sp_cost: id,
        animation_id: 1,
        ..Default::default()
    };
    const MAGIC_TYPE: i32 = Skill::TYPE_SUBSKILL;
    const TECHNIQUE_TYPE: i32 = Skill::TYPE_SUBSKILL + 1;
    vec![
        skill(1, Skill::TYPE_NORMAL, Skill::SCOPE_ENEMY, "Fire"),
        skill(2, Skill::TYPE_NORMAL, Skill::SCOPE_ALLY, "Heal"),
        skill(3, MAGIC_TYPE, Skill::SCOPE_ENEMIES, "Storm"),
        skill(4, MAGIC_TYPE, Skill::SCOPE_PARTY, "Rest"),
        skill(5, TECHNIQUE_TYPE, Skill::SCOPE_SELF, "Calm"),
        skill(6, TECHNIQUE_TYPE, Skill::SCOPE_ENEMY, "Blow"),
    ]
}

fn items() -> Vec<Item> {
    let item = |id, kind, name: &str| Item {
        id,
        r#type: kind,
        name: name.into(),
        description: format!("The {name}"),
        price: 10 * id,
        ..Default::default()
    };
    vec![
        // A weapon with a skill can be used out of the hand
        Item {
            use_skill: true,
            skill_id: 1,
            hit: 90,
            animation_id: 1,
            ..item(1, Item::TYPE_WEAPON, "Wand")
        },
        Item {
            recover_hp: 60,
            uses: 1,
            ..item(2, Item::TYPE_MEDICINE, "Potion")
        },
        Item {
            entire_party: true,
            recover_sp_rate: 20,
            uses: 2,
            ..item(3, Item::TYPE_MEDICINE, "Tent")
        },
        Item {
            skill_id: 1,
            uses: 1,
            ..item(4, Item::TYPE_SPECIAL, "Scroll")
        },
        item(5, Item::TYPE_NORMAL, "Stone"),
        Item {
            switch_id: 4,
            occasion_battle: true,
            ..item(6, Item::TYPE_SWITCH, "Whistle")
        },
    ]
}

fn animation() -> Animation {
    let frames = (1..=5).map(|frame| AnimationFrame {
        id: frame,
        cells: vec![AnimationCellData {
            id: 1,
            cell_id: frame,
            ..Default::default()
        }],
    });
    Animation {
        id: 1,
        animation_name: "cells".into(),
        frames: frames.collect(),
        ..Default::default()
    }
}

fn enemies() -> Vec<Enemy> {
    let action = |kind, basic, skill_id| EnemyAction {
        kind,
        basic,
        skill_id,
        ..Default::default()
    };
    let slow = Enemy {
        id: 1,
        name: "Golem".into(),
        battler_name: "monster".into(),
        max_hp: 900,
        max_sp: 100,
        attack: 60,
        defense: 25,
        spirit: 20,
        agility: 30,
        actions: vec![
            action(EnemyAction::KIND_BASIC, EnemyAction::BASIC_ATTACK, 1),
            action(EnemyAction::KIND_SKILL, 0, 1),
        ],
        ..Default::default()
    };
    let fast = Enemy {
        id: 2,
        name: "Bat".into(),
        max_hp: 150,
        agility: 90,
        levitate: true,
        ..slow.clone()
    };
    let weak = Enemy {
        id: 3,
        name: "Worm".into(),
        max_hp: 40,
        attack: 5,
        exp: 70,
        gold: 25,
        drop_id: 2,
        drop_prob: 60,
        ..slow.clone()
    };
    vec![slow, fast, weak]
}

/// A picture with other pixels everywhere
fn noise(width: usize, height: usize, seed: usize) -> Vec<u8> {
    let palette: Vec<[u8; 3]> = (0..64_u8)
        .map(|index| [index * 4, 255 - index * 3, index.wrapping_mul(37)])
        .collect();
    let picture = Image::new(width, height, &palette, |x, y| {
        let hash = (x * 7919 + y * 104_729 + seed).wrapping_mul(2_654_435_761) >> 7;
        if hash.is_multiple_of(3) { 0 } else { hash % 64 }
    });
    picture.png()
}

/// Mostly the same choice, sometimes another one
fn fight(frame: i32) -> Vec<Button> {
    match frame % 60 {
        10 | 21 | 33 | 52 => vec![Button::Decision],
        27 | 44 if frame / 60 % 3 != 0 => vec![Button::Down],
        _ => vec![],
    }
}

/// Somebody who tries everything
fn mash<const SEED: u32>(frame: i32) -> Vec<Button> {
    let hash = (frame as u32 / 7).wrapping_mul(2_654_435_761) ^ SEED.wrapping_mul(40_503);
    let hash = (hash ^ (hash >> 15)).wrapping_mul(0x2C1B_3C6D);
    let is_first = frame % 7 == 0;
    match (hash >> 20) % 20 {
        0..=6 if is_first => vec![Button::Decision],
        7 | 8 if is_first => vec![Button::Cancel],
        9..=11 if is_first => vec![Button::Down],
        12 if is_first => vec![Button::Up],
        13 if is_first => vec![Button::Right],
        14 if is_first => vec![Button::Left],
        15 => vec![Button::Shift],
        16 => vec![Button::Decision],
        _ => vec![],
    }
}

/// Somebody who chooses slowly and often goes back
fn browse<const SEED: u32>(frame: i32) -> Vec<Button> {
    if frame % 9 != 0 {
        return vec![];
    }
    let hash = (frame as u32 / 9 + SEED * 1000).wrapping_mul(2_654_435_761);
    match (hash ^ (hash >> 13)) >> 9 & 15 {
        0..=8 => vec![Button::Decision],
        9 | 10 => vec![Button::Cancel],
        11..=13 => vec![Button::Down],
        _ => vec![Button::Right],
    }
}

/// Somebody who goes back from the choice of a target
fn hesitate(frame: i32) -> Vec<Button> {
    match (frame % 8, frame / 8 % 11) {
        (0, 0 | 1 | 3 | 5 | 6 | 7 | 9) => vec![Button::Decision],
        (0, 2 | 8) => vec![Button::Cancel],
        (0, 10) => vec![Button::Down],
        _ => vec![],
    }
}

/// How a battle of these tests begins
struct Start<'a> {
    troop_id: i32,
    condition: i32,
    first_strike: bool,
    allow_escape: bool,
    /// Before the battle
    commands: Vec<EventCommand>,
    frames: i32,
    keys: fn(i32) -> Vec<Button>,
    options: &'a [&'a str],
}

impl Default for Start<'_> {
    fn default() -> Self {
        Self {
            troop_id: 1,
            condition: System::BATTLE_CONDITION_NONE,
            first_strike: false,
            allow_escape: true,
            commands: vec![],
            frames: 1200,
            keys: mash::<1>,
            options: &[],
        }
    }
}

/// The battle from a map: state, pictures and sounds of each frame
fn battle(name: &str, database: &Database, start: Start) -> Game {
    let mut commands = vec![
        command(EventCommand::CHANGE_ITEMS, &[0, 0, 2, 0, 5]),
        command(EventCommand::CHANGE_ITEMS, &[0, 0, 3, 0, 2]),
        command(EventCommand::CHANGE_ITEMS, &[0, 0, 4, 0, 3]),
        command(EventCommand::CHANGE_ITEMS, &[0, 0, 5, 0, 1]),
        command(EventCommand::CHANGE_ITEMS, &[0, 0, 6, 0, 1]),
    ];
    commands.extend(start.commands);
    let escape = if start.allow_escape { 2 } else { 0 };
    let first_strike = i32::from(start.first_strike);
    // The branch for the defeat is there, so the game goes on
    let parameters = [
        0,
        start.troop_id,
        1,
        escape,
        1,
        first_strike,
        start.condition,
        0,
        1,
        0,
    ];
    let encounter = EventCommand::ENEMY_ENCOUNTER;
    commands.push(text_command(encounter, 0, "back", &parameters));
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let trigger = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 5, 5, trigger, commands)]);
    let game = compare_with_original(&Case {
        frames: start.frames,
        keys: start.keys,
        pixels: Some(2),
        sound: true,
        options: start.options,
        files: vec![
            ("System/system.png", noise(160, 80, 1)),
            ("System2/system2.png", noise(80, 96, 7)),
            ("BattleCharSet/hero.png", noise(144, 384, 2)),
            ("Monster/monster.png", noise(48, 40, 4)),
            ("Battle/cells.png", noise(480, 96, 5)),
            ("Backdrop/back.png", noise(320, 240, 8)),
            ("FaceSet/faces.png", noise(192, 192, 6)),
            ("Sound/sound1.wav", wave(22050, 1, 2000)),
            ("Sound/sound2.wav", wave(22050, 1, 2200)),
            ("Sound/sound3.wav", wave(22050, 1, 2400)),
            ("Sound/sound4.wav", wave(22050, 1, 2600)),
            ("Sound/sound5.wav", wave(22050, 1, 2800)),
            ("Sound/sound6.wav", wave(22050, 1, 3000)),
        ],
        ..Case::new(name, database, vec![map])
    });
    assert_eq!(game.report.missing_scene, None);
    game
}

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
    let (mut scene, mut game) = scene_of(database);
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

/// Events at the start of the turns `every`
fn page(every: i32, commands: Vec<EventCommand>) -> TroopPage {
    TroopPage {
        id: 1,
        condition: TroopPageCondition {
            flags: TroopPageConditionFlags {
                turn: true,
                ..Default::default()
            },
            turn_a: every,
            ..Default::default()
        },
        event_commands: commands,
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

/// A battle at its start, without anything around it
fn scene_of(database: Database) -> (SceneBattle2k3, Game) {
    let mut game = testing::game_with(database, map_with(vec![]));
    party::setup_new_game(&mut game);
    let args = BattleArgs {
        troop_id: 1,
        ..Default::default()
    };
    let scene = SceneBattle2k3::start(&mut game, args).unwrap();
    (scene, game)
}

/// The window with items also shows what the actor wears. It is not in the bag afterwards.
#[test]
fn equipment_is_only_shown() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    let (mut scene, mut game) = scene_of(database);
    game.party.add_item(&game.env, 2, 3);
    let before = game.party.data.clone();
    scene.base.show_items(&mut game, 1);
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
    let (_scene, mut game) = scene_of(database);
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
    let (mut scene, mut game) = scene_of(database);
    for (state, next) in [
        (State::SelectCommand, State::SelectActor),
        // The action that runs is not disturbed
        (State::Battle, State::Battle),
    ] {
        scene.set_active_actor(&game, 1);
        assert_eq!(scene.base.active_actor, Some(2));
        scene.set_state(&mut game, state);
        // The last step of these states does nothing
        scene.scene_action_substate = 9;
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
    let (_scene, mut game) = scene_of(database);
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
    (1..200).find(|_| scene.check_wait(game)).unwrap()
}

#[test]
fn buttons_change_the_wait() {
    let database = battle_database(BattleCommands::BATTLE_TYPE_TRADITIONAL);
    let (mut scene, mut game) = scene_of(database);
    assert!(scene.check_wait(&game));
    scene.set_wait(10, 80);
    assert_eq!(frames_of_wait(&mut scene, &game), 80);
    game.input.update(&[Button::Decision]);
    scene.set_wait(10, 80);
    assert_eq!(frames_of_wait(&mut scene, &game), 10);
    // As long as this one is down, nothing goes on
    game.input.update(&[Button::Cancel]);
    scene.set_wait(10, 80);
    assert!((0..200).all(|_| !scene.check_wait(&game)));
    assert_eq!(scene.battle_action_wait, 80);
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
