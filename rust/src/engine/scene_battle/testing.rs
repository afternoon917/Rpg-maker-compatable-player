//! What the tests of both kinds of battles share: a game with some of everything, ways to press
//! buttons, and the comparison with the original.

use super::BattleArgs;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::party;
use crate::engine::testing::{
    Case, Image, command, compare_with_original, database, event, game_with, map_with,
    text_command, wave,
};
use crate::lcf::{
    self, Animation, AnimationCellData, AnimationFrame, BattleCommand, BattleCommands,
    BattlerAnimation, BattlerAnimationPose, Database, Enemy, EnemyAction, EventCommand, EventPage,
    Item, Learning, Parameters, Skill, Sound, State, System, TestBattler, Troop, TroopMember,
    TroopPage, TroopPageCondition, TroopPageConditionFlags,
};

/// The parties of these tests
pub const ACTORS: i32 = 4;

pub const ATTACK: i32 = 1;
pub const SKILL: i32 = 2;
pub const MAGIC: i32 = 3;
pub const DEFENSE: i32 = 4;
pub const ITEM: i32 = 5;
pub const ESCAPE: i32 = 6;
pub const SPECIAL: i32 = 7;
pub const TECHNIQUE: i32 = 8;

pub const DEAD: i32 = State::DEATH_ID;
pub const CONFUSED: i32 = 2;
pub const PARALYZED: i32 = 3;

fn sound(name: &str) -> Sound {
    Sound {
        name: name.into(),
        ..Default::default()
    }
}

/// Four actors who are quite different, against three kinds of enemies. Troop 1 lives long,
/// troop 2 is weak and leaves something, troop 3 is one enemy.
pub fn battle_database(battle_type: i32) -> Database {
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
    let state = |id, name: &str, restriction, color| State {
        id,
        name: name.into(),
        restriction,
        color,
        priority: 50,
        ..Default::default()
    };
    database.states = vec![
        state(DEAD, "Dead", State::RESTRICTION_DO_NOTHING, 5),
        state(CONFUSED, "Confused", State::RESTRICTION_ATTACK_ALLY, 7),
        state(PARALYZED, "Paralyzed", State::RESTRICTION_DO_NOTHING, 9),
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
pub fn noise(width: usize, height: usize, seed: usize) -> Vec<u8> {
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
pub fn fight(frame: i32) -> Vec<Button> {
    match frame % 60 {
        10 | 21 | 33 | 52 => vec![Button::Decision],
        27 | 44 if frame / 60 % 3 != 0 => vec![Button::Down],
        _ => vec![],
    }
}

/// Somebody who tries everything
pub fn mash<const SEED: u32>(frame: i32) -> Vec<Button> {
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
pub fn browse<const SEED: u32>(frame: i32) -> Vec<Button> {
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
pub fn hesitate(frame: i32) -> Vec<Button> {
    match (frame % 8, frame / 8 % 11) {
        (0, 0 | 1 | 3 | 5 | 6 | 7 | 9) => vec![Button::Decision],
        (0, 2 | 8) => vec![Button::Cancel],
        (0, 10) => vec![Button::Down],
        _ => vec![],
    }
}

/// The buttons that are down in a frame
pub type Keys = fn(i32) -> Vec<Button>;

/// How a battle of these tests begins
pub struct Start<'a> {
    pub troop_id: i32,
    pub condition: i32,
    pub first_strike: bool,
    pub allow_escape: bool,
    /// Before the battle
    pub commands: Vec<EventCommand>,
    pub frames: i32,
    pub keys: Keys,
    pub options: &'a [&'a str],
    pub screen: (i32, i32),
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
            screen: (320, 240),
        }
    }
}

/// The battle from a map: state, pictures and sounds of each frame
pub fn battle(name: &str, database: &Database, start: Start) -> Game {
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
        files: files(start.screen),
        ..Case::new(name, database, vec![map])
    });
    assert_eq!(game.report.missing_scene, None);
    game
}

fn files((width, height): (i32, i32)) -> Vec<(&'static str, Vec<u8>)> {
    let ini = format!(
        "[RPG_RT]\nGameTitle=test\nFullPackageFlag=1\nWinW={width}\nWinH={height}\n\
         [EasyRPG]\nEncoding=1252\n"
    );
    vec![
        ("RPG_RT.ini", ini.into()),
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
    ]
}

/// A battle test, which has no map below the battle. The settings are opened over it, and then
/// an event shows a message.
pub fn settings_in_a_battle_test(name: &str, mut database: Database) {
    fn keys(frame: i32) -> Vec<Button> {
        match frame {
            60 => vec![Button::SettingsMenu],
            90 => vec![Button::Cancel],
            100..400 => fight(frame),
            _ => vec![],
        }
    }
    let text = text_command(EventCommand::SHOW_MESSAGE, 0, "Still here", &[]);
    let mut page = page(1, vec![text]);
    page.condition.turn_b = 1;
    database.troops[0].pages = vec![page];
    database.system.battletest_data = (1..=ACTORS)
        .map(|id| TestBattler {
            id,
            level: 1,
            ..Default::default()
        })
        .collect();
    let game = compare_with_original(&Case {
        title: true,
        frames: 900,
        keys,
        pixels: Some(2),
        sound: true,
        options: &["--battle-test", "1"],
        files: files((320, 240)),
        ..Case::new(name, &database, vec![])
    });
    assert!(game.is_battle_running());
    // Without it no message is ever shown
    assert!(game.message.window.is_some());
}

/// A battle against troop 1 at its start, without anything around it
pub fn scene_of<S>(database: Database, start: fn(&mut Game, BattleArgs) -> Option<S>) -> (S, Game) {
    let mut game = game_with(database, map_with(vec![]));
    party::setup_new_game(&mut game);
    let args = BattleArgs {
        troop_id: 1,
        ..Default::default()
    };
    let scene = start(&mut game, args).unwrap();
    (scene, game)
}

/// Events at the start of the turns `every`
pub fn page(every: i32, commands: Vec<EventCommand>) -> TroopPage {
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
