//! Rules of the steps that need no battle, and battles that are compared with the original.

use super::movement::{between, center, place_on_way};
use super::*;
use crate::engine::input::Button;
use crate::engine::testing::{
    Case, Image, command, compare_with_original, database, event, map_with, wave,
};
use crate::lcf::{
    Animation, AnimationCellData, AnimationFrame, AnimationTiming, Attribute, BattleCommands,
    BattlerAnimationPose, BattlerAnimationWeapon, Database, Enemy, EnemyAction, EventCommand,
    EventPage, Item, Learning, Parameters, Skill, Sound, State as Condition, Troop, TroopMember,
    TroopPage, TroopPageCondition, TroopPageConditionFlags,
};

type Data = BattlerAnimationItemSkill;

#[test]
fn poses_turn_around_with_the_actor() {
    let turned = [
        (
            BattlerAnimation::POSE_ATTACK_RIGHT,
            BattlerAnimation::POSE_ATTACK_LEFT,
        ),
        (
            BattlerAnimation::POSE_WALK_LEFT,
            BattlerAnimation::POSE_WALK_RIGHT,
        ),
    ];
    for (a, b) in turned {
        assert_eq!(adjust_pose_for_direction(a, true), b);
        assert_eq!(adjust_pose_for_direction(b, true), a);
        assert_eq!(adjust_pose_for_direction(a, false), a);
    }
    for pose in [0, 3, 4, 5, 6, 7, 10, 11, 200] {
        assert_eq!(adjust_pose_for_direction(pose, true), pose);
    }
}

#[test]
fn steps_and_jumps() {
    let start = (200, 100);
    let place = |movement, is_flipped, frame| {
        // The end is only for `MOVEMENT_MOVE`
        place_on_way(start, (7, 7), movement, is_flipped, frame)
    };
    assert_eq!(place(Data::MOVEMENT_STEP, false, 2), (198, 100));
    assert_eq!(place(Data::MOVEMENT_STEP, true, 25), (225, 100));
    assert_eq!(place(Data::MOVEMENT_JUMP, false, 0), start);
    // 25 * sin(PI * 2 / 25) / 2 is 3.1, the middle is 12.475 high
    assert_eq!(place(Data::MOVEMENT_JUMP, false, 2), (198, 97));
    assert_eq!(place(Data::MOVEMENT_JUMP, false, 12), (188, 88));
    assert_eq!(place(Data::MOVEMENT_JUMP, true, 25), (225, 100));
}

/// Places of an actor in the original, from its start to the target and back
#[test]
fn ways_as_in_the_original() {
    let start = (216, 110);
    let there = (1..=13).map(|step| (2 * step).min(MOVE_FRAMES));
    let back = (1..=13).map(|step| (MOVE_FRAMES - 2 * step).max(0));
    let frames: Vec<_> = there.chain(back).collect();
    let way = |movement| -> Vec<_> {
        let place = |frame: &i32| place_on_way(start, (84, 60), movement, false, *frame);
        frames.iter().map(place).collect()
    };
    #[rustfmt::skip]
    let jump = [
        (214, 107), (212, 104), (210, 102), (208, 100), (206, 99), (204, 98), (202, 98),
        (200, 99), (198, 101), (196, 103), (194, 106), (192, 109), (191, 110),
        (193, 107), (195, 104), (197, 102), (199, 100), (201, 99), (203, 98), (205, 98),
        (207, 99), (209, 101), (211, 103), (213, 106), (215, 109), (216, 110),
    ];
    assert_eq!(way(Data::MOVEMENT_JUMP), jump);
    assert_eq!(way(Data::MOVEMENT_STEP), jump.map(|(x, _)| (x, 110)));
    #[rustfmt::skip]
    let to_the_enemy = [
        (206, 106), (195, 102), (185, 98), (174, 94), (164, 90), (153, 86), (143, 82),
        (132, 78), (121, 74), (111, 70), (100, 66), (90, 62), (84, 60),
        (95, 64), (106, 68), (116, 72), (127, 76), (137, 80), (148, 84), (158, 88),
        (169, 92), (180, 96), (190, 100), (201, 104), (211, 108), (216, 110),
    ];
    assert_eq!(way(Data::MOVEMENT_MOVE), to_the_enemy);
}

#[test]
fn moves_to_the_target_are_rounded_to_the_start() {
    let place = |frame| {
        let (start, end) = ((200, 100), (57, 111));
        place_on_way(start, end, Data::MOVEMENT_MOVE, false, frame)
    };
    // -143 * 2 / 25 is -11.44, 11 * 2 / 25 is 0.88
    assert_eq!(place(2), (189, 100));
    assert_eq!(place(24), (63, 110));
    assert_eq!(place(25), (57, 111));
}

#[test]
fn weapons_fly_in_equal_parts() {
    let way: Vec<_> = (1..=20)
        .map(|frame| between(100, 57, (frame, 20)))
        .collect();
    assert_eq!(way[..4], [98, 96, 94, 92]);
    assert_eq!(way[19], 57);
}

#[test]
fn middle_of_enemies() {
    assert_eq!(center(&[(10, 5), (21, 6), (30, 8)]), (20, 6));
    assert_eq!(center(&[]), (0, 0));
    // The number of the enemies has no sign
    let sum = (-1_i64) as u64;
    assert_eq!(center(&[(-1, 2), (0, 0)]), ((sum / 2) as i32, 1));
}

/// Commands of a battle
const ATTACK: i32 = 1;
const SKILL: i32 = 2;
const ESCAPE: i32 = 3;

/// Two actors with a weapon each against three enemies that live long
fn fight_database() -> Database {
    let mut database = database();
    let named = |name: &str| Sound {
        name: name.into(),
        ..Default::default()
    };
    let system = &mut database.system;
    system.system_name = "system".into();
    system.party = vec![1, 2];
    system.enemy_attack_se = named("sound1");
    system.enemy_damaged_se = named("sound2");
    system.actor_damaged_se = named("sound3");
    system.enemy_death_se = named("sound4");
    system.dodge_se = named("sound5");
    system.escape_se = named("sound6");
    database.terms.miss = "Miss".into();
    database.terms.attack = "Attack".into();

    let curve = |value| vec![value; 99];
    database.actors = (1..=2)
        .map(|id| {
            let mut actor = lcf::Actor {
                id,
                name: format!("Hero{id}"),
                skills: vec![Learning {
                    id: 1,
                    level: 1,
                    skill_id: 1,
                }],
                battle_commands: vec![ATTACK, 0, -1, -1, -1, -1, -1],
                battle_x: 220 + 20 * id,
                battle_y: 80 + 30 * id,
                ..Default::default()
            };
            actor.setup(lcf::Engine::Rm2k3);
            actor.parameters = Parameters {
                maxhp: curve(900),
                maxsp: curve(900),
                attack: curve(60),
                defense: curve(20),
                spirit: curve(40),
                agility: curve(90 - 20 * id as i16),
            };
            actor.initial_equipment.weapon_id = id as i16;
            actor
        })
        .collect();
    database.items = (1..=2)
        .map(|id| Item {
            id,
            name: format!("Weapon{id}"),
            r#type: Item::TYPE_WEAPON,
            hit: 85,
            critical_hit: 30,
            animation_id: id,
            animation_data: vec![Data::default(); 2],
            ..Default::default()
        })
        .collect();
    database.skills = vec![Skill {
        id: 1,
        name: "Fire".into(),
        occasion_battle: true,
        affect_hp: true,
        power: 40,
        hit: 80,
        animation_id: 2,
        battler_animation: 1,
        battler_animation_data: vec![Data::default(); 2],
        ..Default::default()
    }];
    database.states = vec![Condition {
        id: Condition::DEATH_ID,
        name: "Dead".into(),
        restriction: Condition::RESTRICTION_DO_NOTHING,
        priority: 100,
        ..Default::default()
    }];
    let command = |id, kind, name: &str| BattleCommand {
        id,
        r#type: kind,
        name: name.into(),
    };
    database.battlecommands = BattleCommands {
        battle_type: BattleCommands::BATTLE_TYPE_ALTERNATIVE,
        placement: BattleCommands::PLACEMENT_MANUAL,
        commands: vec![
            command(ATTACK, BattleCommand::TYPE_ATTACK, "Attack"),
            command(SKILL, BattleCommand::TYPE_SKILL, "Skill"),
            command(ESCAPE, BattleCommand::TYPE_ESCAPE, "Escape"),
        ],
        ..Default::default()
    };
    database.battleranimations = vec![BattlerAnimation {
        id: 1,
        speed: 5,
        poses: (1..=12)
            .map(|id| BattlerAnimationPose {
                id,
                battler_name: "hero".into(),
                battler_index: (id - 1) % 8,
                ..Default::default()
            })
            .collect(),
        weapons: (1..=2)
            .map(|id| BattlerAnimationWeapon {
                id,
                weapon_name: "weapon".into(),
                weapon_index: id,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }];
    database.animations = (1..=2).map(cell_animation).collect();
    database.enemies = vec![Enemy {
        id: 1,
        name: "Slime".into(),
        battler_name: "monster".into(),
        max_hp: 900,
        max_sp: 900,
        attack: 50,
        defense: 20,
        agility: 45,
        miss: true,
        actions: vec![EnemyAction {
            id: 1,
            ..Default::default()
        }],
        ..Default::default()
    }];
    let members = [(60, 60), (110, 100), (50, 130)].iter().zip(1..);
    database.troops = vec![Troop {
        id: 1,
        members: members
            .map(|((x, y), id)| TroopMember {
                id,
                enemy_id: 1,
                x: *x,
                y: *y,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }];
    database
}

/// Eight frames with one cell each, with a sound and a flash
fn cell_animation(id: i32) -> Animation {
    let frames = (1..=8).map(|frame| AnimationFrame {
        id: frame,
        cells: vec![AnimationCellData {
            id: 1,
            cell_id: frame % 5,
            x: 4 * frame,
            ..Default::default()
        }],
    });
    Animation {
        id,
        animation_name: "cells".into(),
        frames: frames.collect(),
        timings: vec![AnimationTiming {
            id: 1,
            frame: 2,
            flash_scope: id,
            se: Sound {
                name: "sound7".into(),
                ..Default::default()
            },
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Mostly the first command at once, sometimes another command or target
fn fight(frame: i32) -> Vec<Button> {
    match frame % 60 {
        10 | 21 | 33 | 52 => vec![Button::Decision],
        27 | 44 if frame / 60 % 3 != 0 => vec![Button::Down],
        _ => vec![],
    }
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

/// The battle from a map: state, pictures and sounds of each frame
fn battle(name: &str, database: &Database, frames: i32) -> Game {
    battle_with_condition(name, database, frames, lcf::System::BATTLE_CONDITION_NONE)
}

/// `condition` is how both sides stand, a `lcf::System::BATTLE_CONDITION_...`.
fn battle_with_condition(name: &str, database: &Database, frames: i32, condition: i32) -> Game {
    // The branches for flight and defeat are there, so the game goes on
    let commands = vec![
        command(
            EventCommand::ENEMY_ENCOUNTER,
            &[0, 1, 0, 2, 1, 0, condition, 0, 1, 0],
        ),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    let trigger = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 5, 5, trigger, commands)]);
    let game = compare_with_original(&Case {
        frames,
        keys: fight,
        pixels: Some(2),
        sound: true,
        files: vec![
            ("System/system.png", noise(160, 80, 1)),
            ("BattleCharSet/hero.png", noise(144, 384, 2)),
            ("BattleWeapon/weapon.png", noise(192, 512, 3)),
            ("Monster/monster.png", noise(48, 40, 4)),
            ("Battle/cells.png", noise(480, 96, 5)),
            ("Sound/sound1.wav", wave(22050, 1, 2000)),
            ("Sound/sound2.wav", wave(22050, 1, 2200)),
            ("Sound/sound3.wav", wave(22050, 1, 2400)),
            ("Sound/sound4.wav", wave(22050, 1, 2600)),
            ("Sound/sound5.wav", wave(22050, 1, 2800)),
            ("Sound/sound6.wav", wave(22050, 1, 3000)),
            ("Sound/sound7.wav", wave(22050, 1, 3200)),
        ],
        ..Case::new(name, database, vec![map])
    });
    assert_eq!(game.report.missing_scene, None);
    game
}

/// Both weapons with this data, each with another weapon animation
fn with_weapons(change: impl Fn(&mut Data)) -> Database {
    let mut database = fight_database();
    for (item, number) in database.items.iter_mut().zip(0..) {
        for data in &mut item.animation_data {
            data.weapon_animation_id = number;
            change(data);
        }
    }
    database
}

#[test]
fn ways_to_the_target() {
    let ways = [
        ("still", Data::MOVEMENT_NONE),
        ("step", Data::MOVEMENT_STEP),
        ("jump", Data::MOVEMENT_JUMP),
        ("move", Data::MOVEMENT_MOVE),
    ];
    for (name, movement) in ways {
        let database = with_weapons(|data| {
            data.movement = movement;
            data.after_image = Data::AFTERIMAGE_ADD;
        });
        battle(name, &database, 900);
    }
}

#[test]
fn weapons_with_battle_animations() {
    let mut database = with_weapons(|data| {
        data.r#type = Data::ANIM_TYPE_BATTLE;
        data.battle_animation_id = 2;
        data.movement = Data::MOVEMENT_STEP;
    });
    battle("animated", &database, 700);
    for pose in &mut database.battleranimations[0].poses {
        if pose.id % 2 == 0 {
            pose.animation_type = BattlerAnimationPose::ANIM_TYPE_BATTLE;
        }
    }
    battle("animated-poses", &database, 700);
}

#[test]
fn flying_weapons() {
    let all = [
        ("one", false, Item::TARGET_SINGLE),
        ("all-one", true, Item::TARGET_SINGLE),
        ("all-center", true, Item::TARGET_CENTER),
        ("all-each", true, Item::TARGET_SIMULTANEOUS),
        ("all-none", true, Item::TARGET_SEQUENTIAL),
    ];
    for (name, attack_all, ranged_target) in all {
        let mut database = with_weapons(|data| {
            data.ranged = true;
            data.ranged_animation_id = 1;
            data.ranged_speed = 1;
        });
        for item in &mut database.items {
            item.attack_all = attack_all;
            item.ranged_target = ranged_target;
        }
        battle(name, &database, 900);
    }
}

#[test]
fn two_weapons_with_two_ways() {
    let mut database = with_weapons(|_| {});
    let ways = [Data::MOVEMENT_MOVE, Data::MOVEMENT_JUMP];
    for (item, movement) in database.items.iter_mut().zip(ways) {
        for data in &mut item.animation_data {
            data.movement = movement;
        }
    }
    let actor = &mut database.actors[0];
    actor.two_weapon = true;
    actor.initial_equipment.shield_id = 2;
    battle("two-weapons", &database, 900);
    // The first blow kills some of them
    database.enemies[0].max_hp = 60;
    battle("two-weapons-kill", &database, 900);
}

/// A page of the troop with this condition
fn page(flags: TroopPageConditionFlags, commands: Vec<EventCommand>) -> TroopPage {
    TroopPage {
        id: 1,
        condition: TroopPageCondition {
            flags,
            // Every turn
            turn_a: 1,
            ..Default::default()
        },
        event_commands: commands,
    }
}

fn every_turn(commands: Vec<EventCommand>) -> TroopPage {
    let flags = TroopPageConditionFlags {
        turn: true,
        ..Default::default()
    };
    page(flags, commands)
}

#[test]
fn combos() {
    let mut database = with_weapons(|data| data.movement = Data::MOVEMENT_STEP);
    let combo = |actor, times| command(EventCommand::ENABLE_COMBO, &[actor, ATTACK, times]);
    database.troops[0].pages = vec![every_turn(vec![combo(1, 3), combo(2, 2)])];
    battle("combo", &database, 1000);
    // The combo goes on after the death of a target
    database.enemies[0].max_hp = 40;
    battle("combo-kills", &database, 700);
}

/// Actors that only have skills, with this one
fn with_skill(change: impl Fn(&mut Skill)) -> Database {
    let mut database = fight_database();
    for actor in &mut database.actors {
        actor.battle_commands[0] = SKILL;
    }
    change(&mut database.skills[0]);
    database
}

#[test]
fn skills_for_one_and_all() {
    for (name, scope) in [
        ("skill-enemy", Skill::SCOPE_ENEMY),
        ("skill-enemies", Skill::SCOPE_ENEMIES),
        ("skill-self", Skill::SCOPE_SELF),
        ("skill-ally", Skill::SCOPE_ALLY),
        ("skill-party", Skill::SCOPE_PARTY),
    ] {
        let database = with_skill(|skill| {
            skill.scope = scope;
            for data in &mut skill.battler_animation_data {
                data.movement = Data::MOVEMENT_JUMP;
                data.after_image = Data::AFTERIMAGE_ADD;
                data.pose = 4;
            }
        });
        battle(name, &database, 700);
    }
}

/// Actors turn to enemies behind them, and animations with them.
#[test]
fn enemies_on_both_sides() {
    let conditions = [
        ("back", lcf::System::BATTLE_CONDITION_BACK),
        ("surround", lcf::System::BATTLE_CONDITION_SURROUND),
        ("pincers", lcf::System::BATTLE_CONDITION_PINCERS),
    ];
    let ways = [
        Data::MOVEMENT_STEP,
        Data::MOVEMENT_JUMP,
        Data::MOVEMENT_MOVE,
    ];
    for ((name, condition), movement) in conditions.into_iter().zip(ways) {
        let mut database = with_weapons(|data| data.movement = movement);
        database.system.invert_animations = true;
        // The second one is behind the actors
        database.troops[0].members[1].x = 300;
        battle_with_condition(name, &database, 900, condition);
    }
    let mut database = with_weapons(|data| data.ranged = true);
    database.troops[0].members[0].x = 300;
    battle("behind", &database, 700);
}

#[test]
fn reflected_skills() {
    let mut database = with_skill(|_| {});
    database.states.push(Condition {
        id: 2,
        reflect_magic: true,
        ..Default::default()
    });
    let mirror = command(EventCommand::CHANGE_MONSTER_CONDITION, &[0, 0, 2]);
    database.troops[0].pages = vec![every_turn(vec![mirror])];
    for (name, invert_animations) in [("reflected", false), ("reflected-inverted", true)] {
        database.system.invert_animations = invert_animations;
        battle(name, &database, 900);
    }
}

/// Attributes below 0 heal: the blow does it twice, absorbing skills stop to absorb.
#[test]
fn damage_that_heals() {
    let with_attribute = |database: &mut Database| {
        database.attributes = vec![Attribute {
            id: 1,
            // Skills with one of the other kind need a weapon with it
            r#type: Attribute::TYPE_MAGICAL,
            e_rate: -100,
            ..Default::default()
        }];
        database.enemies[0].attribute_ranks = vec![4];
        // So that there is something to heal
        let hurt = (0..3).map(|enemy| {
            let parameters = [enemy, 1, 0, 200, 0];
            command(EventCommand::CHANGE_MONSTER_HP, &parameters)
        });
        database.troops[0].pages = vec![every_turn(hurt.collect())];
    };
    let mut database = with_weapons(|_| {});
    with_attribute(&mut database);
    database.items[0].attribute_set = vec![true];
    battle("healing-blow", &database, 900);
    for (name, heals) in [("absorbed", false), ("absorbed-heals", true)] {
        let mut database = with_skill(|skill| {
            skill.absorb_damage = true;
            skill.attribute_effects = vec![heals];
        });
        with_attribute(&mut database);
        battle(name, &database, 900);
    }
}

#[test]
fn skills_with_switches_start_events() {
    let mut database = with_skill(|skill| {
        skill.r#type = Skill::TYPE_SWITCH;
        skill.switch_id = 3;
    });
    let after_switch = TroopPageConditionFlags {
        switch_a: true,
        ..Default::default()
    };
    let commands = vec![
        command(EventCommand::CHANGE_MONSTER_HP, &[0, 1, 0, 30, 0]),
        command(EventCommand::CONTROL_SWITCHES, &[0, 3, 3, 1]),
    ];
    let mut page = page(after_switch, commands);
    page.condition.switch_a_id = 3;
    database.troops[0].pages = vec![page];
    battle("switches", &database, 700);
}

/// All that enemies do: skills, two attacks, nothing, flight and the end of themselves
#[test]
fn actions_of_enemies() {
    let mut database = with_weapons(|_| {});
    let action = |basic| EnemyAction {
        kind: EnemyAction::KIND_BASIC,
        basic,
        ..Default::default()
    };
    let mut actions = [
        EnemyAction::BASIC_ATTACK,
        EnemyAction::BASIC_DUAL_ATTACK,
        EnemyAction::BASIC_DEFENSE,
        EnemyAction::BASIC_OBSERVE,
        EnemyAction::BASIC_CHARGE,
        EnemyAction::BASIC_NOTHING,
    ]
    .map(action)
    .to_vec();
    actions.push(EnemyAction {
        kind: EnemyAction::KIND_SKILL,
        skill_id: 1,
        ..Default::default()
    });
    database.enemies[0].actions = actions;
    battle("enemies", &database, 1500);
    for (name, basic) in [
        ("destruction", EnemyAction::BASIC_AUTODESTRUCTION),
        ("flight", EnemyAction::BASIC_ESCAPE),
    ] {
        database.enemies[0].actions = vec![action(basic)];
        battle(name, &database, 700);
    }
}

/// Actors and enemies die, also by a state that hurts, and somebody flees.
#[test]
fn death_and_flight() {
    let mut database = with_weapons(|data| data.movement = Data::MOVEMENT_MOVE);
    database.states.push(Condition {
        id: 2,
        r#type: Condition::PERSISTENCE_PERSISTS,
        hp_change_type: Condition::CHANGE_TYPE_LOSE,
        hp_change_max: 10,
        ..Default::default()
    });
    database.states.push(Condition {
        id: 3,
        hp_change_type: Condition::CHANGE_TYPE_GAIN,
        hp_change_val: 7,
        ..Default::default()
    });
    let state = |id| command(EventCommand::CHANGE_MONSTER_CONDITION, &[id - 2, 0, id]);
    let poison = command(EventCommand::CHANGE_CONDITION, &[0, 0, 0, 2]);
    database.troops[0].pages = vec![every_turn(vec![state(2), state(3), poison])];
    database.actors[1].parameters.maxhp = vec![90; 99];
    database.enemies[0].max_hp = 150;
    battle("death", &database, 1500);
    database.actors[0].battle_commands[0] = ESCAPE;
    battle("escape", &database, 900);
}
