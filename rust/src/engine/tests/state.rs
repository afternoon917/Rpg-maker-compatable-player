//! The party and its actors: the commands, compared with the original.

use super::*;
use crate::lcf::{
    Actor, BattleCommand, Class, Engine, Item, Learning, Parameters, Skill, State, Terms,
};

/// The commands of an autostart event, one in each frame, and then the event is erased.
fn script(commands: &[(i32, &[i32])]) -> Vec<lcf::Map> {
    let mut list = Vec::new();
    for (code, parameters) in commands {
        list.push(command(*code, parameters));
        list.push(command(EventCommand::WAIT, &[0]));
    }
    list.push(command(EventCommand::ERASE_EVENT, &[]));
    let event = event(1, 5, 5, EventPage::TRIGGER_AUTO_START, list);
    vec![map_with(vec![event])]
}

/// The same with a name for each command
fn named(commands: &[(i32, &str, &[i32])]) -> Vec<lcf::Map> {
    let mut maps = script(
        &commands
            .iter()
            .map(|(code, _, parameters)| (*code, *parameters))
            .collect::<Vec<_>>(),
    );
    let list = &mut maps[0].events[0].pages[0].event_commands;
    for (number, (_, name, _)) in commands.iter().enumerate() {
        list[number * 2].string = (*name).into();
    }
    maps
}

/// Curves that differ between the levels, the parameters and the actors
fn curves(seed: i16, levels: i16) -> Parameters {
    let curve = |start: i16, step: i16| (0..levels).map(|level| start + step * level).collect();
    Parameters {
        maxhp: curve(100 + seed, 9),
        maxsp: curve(20 + seed, 3),
        attack: curve(30 + seed, 4),
        defense: curve(40 + seed, 5),
        spirit: curve(50 + seed, 6),
        agility: curve(60 + seed, 2),
    }
}

fn learning(level: i32, skill_id: i32) -> Learning {
    Learning {
        id: level,
        level,
        skill_id,
    }
}

const SWORD: i32 = 1;
const TWO_HANDED: i32 = 2;
const SHIELD: i32 = 3;
const ARMOR: i32 = 4;
const HELMET: i32 = 5;
const RING: i32 = 6;
const MEDICINE: i32 = 7;
const DAGGER: i32 = 8;
/// Only for the first actor and class
const CROWN: i32 = 9;

const POISON: i32 = 2;
const SLEEP: i32 = 3;
const STONE: i32 = 4;
const WEAK: i32 = 5;
const RAGE: i32 = 6;

pub(super) fn party_database(engine: i32) -> Database {
    let mut database = database();
    database.system.ldb_id = engine;
    let levels: i16 = if engine == 2003 { 99 } else { 50 };
    database.actors = (1..=5)
        .map(|id| {
            let mut actor = Actor {
                id,
                name: format!("Hero{id}"),
                title: format!("Title{id}"),
                character_name: "body".into(),
                character_index: id,
                face_name: "face".into(),
                face_index: id,
                initial_level: id,
                parameters: curves(id as i16, levels),
                skills: vec![learning(1, 1), learning(4, 2), learning(8, 3)],
                battle_commands: vec![1, 2, 0, -1, -1, -1, -1],
                ..Default::default()
            };
            actor.setup(if engine == 2003 {
                Engine::Rm2k3
            } else {
                Engine::Rm2k
            });
            actor
        })
        .collect();
    database.actors[0].initial_equipment.weapon_id = SWORD as i16;
    database.actors[0].initial_equipment.armor_id = ARMOR as i16;
    database.actors[1].two_weapon = true;
    database.actors[2].final_level = 20;
    database.actors[3].initial_level = 0;
    database.classes = (1..=2)
        .map(|id| Class {
            id,
            name: format!("Class{id}"),
            two_weapon: id == 2,
            parameters: curves(100 * id as i16, levels),
            exp_base: 20 * id,
            exp_inflation: 25,
            exp_correction: 7,
            skills: vec![learning(1, 4), learning(3, 5)],
            battle_commands: vec![3, 0, -1, -1, -1, -1, -1],
            ..Default::default()
        })
        .collect();
    database.skills = (1..=5)
        .map(|id| Skill {
            id,
            name: format!("Skill {id} {}", "x".repeat(3 * id as usize)),
            ..Default::default()
        })
        .collect();
    let item = |id, kind| Item {
        id,
        r#type: kind,
        atk_points1: id,
        def_points1: 11 * id,
        spi_points1: 7 * id,
        agi_points1: 2 * id,
        ..Default::default()
    };
    database.items = vec![
        item(SWORD, Item::TYPE_WEAPON),
        Item {
            two_handed: true,
            ..item(TWO_HANDED, Item::TYPE_WEAPON)
        },
        item(SHIELD, Item::TYPE_SHIELD),
        Item {
            // In 2003 it inflicts poison, else it has no effect on states here
            state_set: vec![false, true],
            reverse_state_effect: true,
            ..item(ARMOR, Item::TYPE_ARMOR)
        },
        Item {
            state_set: vec![false, false, true],
            reverse_state_effect: true,
            ..item(HELMET, Item::TYPE_HELMET)
        },
        item(RING, Item::TYPE_ACCESSORY),
        Item {
            easyrpg_max_count: 5,
            ..item(MEDICINE, Item::TYPE_MEDICINE)
        },
        item(DAGGER, Item::TYPE_WEAPON),
        Item {
            actor_set: vec![true, false, false, false, false],
            class_set: vec![false, true, false],
            ..item(CROWN, Item::TYPE_HELMET)
        },
    ];
    let state = |id, priority| State {
        id,
        priority,
        r#type: State::PERSISTENCE_PERSISTS,
        affect_type: State::AFFECT_TYPE_NOTHING,
        hp_change_type: State::CHANGE_TYPE_NOTHING,
        sp_change_type: State::CHANGE_TYPE_NOTHING,
        ..Default::default()
    };
    database.states = vec![
        state(1, 100),
        state(POISON, 50),
        State {
            r#type: State::PERSISTENCE_ENDS,
            ..state(SLEEP, 55)
        },
        State {
            easyrpg_immune_states: vec![false, true],
            ..state(STONE, 58)
        },
        state(WEAK, 30),
        State {
            affect_type: State::AFFECT_TYPE_DOUBLE,
            affect_defense: true,
            affect_spirit: true,
            ..state(RAGE, 50)
        },
    ];
    database.battlecommands.commands = (1..=9)
        .map(|id| BattleCommand {
            id,
            ..Default::default()
        })
        .collect();
    database.terms = Terms {
        level: "Level".into(),
        level_up: "was reached by %S at %V!".into(),
        skill_learned: " has been learned".into(),
        ..Default::default()
    };
    database.system.party = vec![1, 2];
    database
}

/// The database as both sides read it: RPG Maker 2000 does not store all fields.
fn from_file(database: &Database) -> Database {
    let encoding = crate::text::Encoding::for_name("1252").unwrap();
    Database::read(&database.write(encoding), encoding).unwrap()
}

/// Closes messages
fn decisions(frame: i32) -> Vec<Button> {
    match frame % 40 {
        20 => vec![Button::Decision],
        _ => vec![],
    }
}

fn both(name: &str, maps: &[lcf::Map], frames: i32, change: fn(&mut Database)) {
    for engine in [2000, 2003] {
        let mut database = party_database(engine);
        change(&mut database);
        let database = from_file(&database);
        let name = format!("{name}_{engine}");
        let game = compare_with_original(&Case {
            frames,
            keys: decisions,
            ..Case::new(&name, &database, maps.to_vec())
        });
        assert_eq!(game.report.error, None);
        // All commands ran, unless the game ended on the way
        let over = name.starts_with("over_");
        if over {
            assert_eq!(scene_at_end(&game), "Gameover", "{name}");
        }
        assert_eq!(game.event(0).data.base.active, over, "{name}");
    }
}

fn unchanged(_database: &mut Database) {}

const GOLD: i32 = EventCommand::CHANGE_GOLD;
const ITEMS: i32 = EventCommand::CHANGE_ITEMS;
const MEMBERS: i32 = EventCommand::CHANGE_PARTY_MEMBERS;
const TIMER: i32 = EventCommand::TIMER_OPERATION;
const EXP: i32 = EventCommand::CHANGE_EXP;
const LEVEL: i32 = EventCommand::CHANGE_LEVEL;
const PARAMETERS: i32 = EventCommand::CHANGE_PARAMETERS;
const SKILLS: i32 = EventCommand::CHANGE_SKILLS;
const EQUIPMENT: i32 = EventCommand::CHANGE_EQUIPMENT;
const HP: i32 = EventCommand::CHANGE_HP;
const SP: i32 = EventCommand::CHANGE_SP;
const CONDITION: i32 = EventCommand::CHANGE_CONDITION;
const HEAL: i32 = EventCommand::FULL_HEAL;
const ATTACK: i32 = EventCommand::SIMULATED_ATTACK;
const VARIABLE: i32 = EventCommand::CONTROL_VARS;

#[test]
fn gold_items_members_and_timers() {
    let maps = script(&[
        (VARIABLE, &[0, 1, 1, 0, 0, 3, 0]),
        (GOLD, &[0, 0, 500]),
        (GOLD, &[0, 1, 1]),
        (GOLD, &[1, 0, 100]),
        (GOLD, &[1, 0, 900_000]),
        (GOLD, &[0, 0, 2_000_000]),
        (ITEMS, &[0, 0, MEDICINE, 0, 3]),
        (ITEMS, &[0, 0, MEDICINE, 0, 4]),
        (ITEMS, &[0, 0, SWORD, 0, 120]),
        (ITEMS, &[0, 1, 1, 1, 1]),
        (ITEMS, &[1, 0, SWORD, 0, 98]),
        (ITEMS, &[1, 0, SWORD, 0, 1]),
        (ITEMS, &[0, 0, RING, 0, -1]),
        (ITEMS, &[1, 0, RING, 0, -1]),
        (ITEMS, &[0, 0, 200, 0, 1]),
        (ITEMS, &[1, 0, MEDICINE, 0, 2]),
        (MEMBERS, &[0, 0, 3]),
        (MEMBERS, &[0, 0, 3]),
        (MEMBERS, &[0, 1, 1]),
        (MEMBERS, &[0, 0, 4]),
        (MEMBERS, &[0, 0, 5]),
        (MEMBERS, &[1, 0, 1]),
        (MEMBERS, &[0, 0, 99]),
        (MEMBERS, &[1, 0, 2]),
        (MEMBERS, &[1, 0, 2]),
        (TIMER, &[0, 0, 2, 0, 0, 0]),
        (TIMER, &[1, 0, 0, 1, 0, 0]),
        (TIMER, &[0, 1, 1, 0, 0, 1]),
        (TIMER, &[1, 0, 0, 0, 1, 1]),
        (TIMER, &[0, 0, 9, 0, 0, 2]),
        (EventCommand::WAIT, &[13]),
        (TIMER, &[2, 0, 0, 0, 0, 1]),
        (EventCommand::WAIT, &[30]),
    ]);
    both("gold_items", &maps, 420, unchanged);
}

#[test]
fn experience_and_levels() {
    let maps = script(&[
        // For all, with a message
        (EXP, &[0, 0, 0, 0, 400, 1]),
        (EXP, &[1, 2, 0, 0, 5000, 1]),
        (EXP, &[1, 2, 1, 0, 4500, 0]),
        (EXP, &[1, 1, 0, 0, 1, 1]),
        (EXP, &[1, 3, 0, 0, 9_999_999, 0]),
        (EXP, &[1, 3, 1, 0, 9_999_999, 0]),
        (EXP, &[1, 77, 0, 0, 1, 0]),
        (VARIABLE, &[0, 1, 1, 0, 0, 4, 0]),
        (LEVEL, &[2, 1, 0, 0, 2, 1]),
        (LEVEL, &[0, 0, 0, 0, 3, 1]),
        (LEVEL, &[0, 0, 1, 0, 2, 1]),
        (LEVEL, &[1, 3, 0, 0, 200, 1]),
        (LEVEL, &[1, 3, 1, 0, 200, 0]),
        (LEVEL, &[1, 4, 0, 0, 0, 0]),
        (EXP, &[1, 4, 0, 0, 10, 0]),
        (LEVEL, &[1, 5, 1, 0, 1, 1]),
    ]);
    both("experience", &maps, 900, unchanged);
    // The other formula
    both("experience_custom", &maps, 900, |database| {
        database.system.easyrpg_alternative_exp =
            if database.system.ldb_id == 2003 { 1 } else { 2 };
    });
    // Too much for a number in the last levels
    both("experience_too_large", &maps, 900, |database| {
        database.system.easyrpg_alternative_exp = 1;
        for (actor, level) in database.actors.iter_mut().zip([92, 70, 80, 90, 99]) {
            (actor.initial_level, actor.final_level) = (level, 99);
            actor.exp_base = 5;
            actor.exp_inflation = 5;
            actor.exp_correction = 10;
        }
    });
}

#[test]
fn parameters_hp_and_conditions() {
    let mut commands: Vec<(i32, &[i32])> = vec![
        (PARAMETERS, &[0, 0, 0, 0, 0, 500]),
        (PARAMETERS, &[0, 0, 0, 1, 0, 40]),
        (PARAMETERS, &[0, 0, 0, 2, 0, 1200]),
        (PARAMETERS, &[0, 0, 0, 3, 0, 30]),
        (PARAMETERS, &[0, 0, 1, 4, 0, 9999]),
        (PARAMETERS, &[0, 0, 0, 5, 0, 17]),
        (PARAMETERS, &[0, 0, 0, 6, 0, 17]),
        (HP, &[0, 0, 0, 0, 99999, 0]),
        (HP, &[0, 0, 1, 0, 50, 0]),
        (PARAMETERS, &[1, 1, 1, 0, 0, 550]),
        (SP, &[0, 0, 1, 0, 25]),
        (SP, &[0, 0, 1, 0, 9999]),
        (SP, &[0, 0, 0, 0, 7]),
        (HP, &[1, 2, 1, 0, 99999, 0]),
        (HP, &[1, 1, 1, 0, 99999, 1]),
        (HP, &[1, 1, 0, 0, 50, 0]),
        (HEAL, &[1, 1]),
    ];
    for state in [
        &[0, 0, 0, POISON],
        &[0, 0, 0, SLEEP],
        &[0, 0, 0, WEAK],
        &[0, 0, 0, STONE],
        &[0, 0, 0, POISON],
        &[0, 0, 0, RAGE],
        &[0, 0, 1, STONE],
        &[0, 0, 1, POISON],
        &[0, 0, 0, 77],
    ] {
        commands.push((CONDITION, state));
    }
    let rest: [(i32, &[i32]); 6] = [
        // Death by the command, and coming back by its end
        (CONDITION, &[1, 2, 0, 1]),
        (CONDITION, &[1, 2, 1, 1]),
        (CONDITION, &[1, 2, 0, 1]),
        (HEAL, &[1, 2]),
        (SKILLS, &[0, 0, 0, 0, 4]),
        (SKILLS, &[0, 0, 1, 0, 1]),
    ];
    commands.extend(rest);
    commands.extend([
        (SKILLS, &[1, 1, 0, 0, 99] as &[i32]),
        (SKILLS, &[1, 1, 0, 0, 2]),
        (SKILLS, &[1, 1, 0, 0, 2]),
        (HEAL, &[0, 0]),
    ]);
    both("parameters", &script(&commands), 200, unchanged);
}

/// Armor of 2003 with states cannot be cured while it is worn.
#[test]
fn equipment() {
    let commands: &[(i32, &[i32])] = &[
        (CONDITION, &[1, 1, 1, POISON]),
        (HEAL, &[1, 1]),
        (ITEMS, &[0, 0, SHIELD, 0, 2]),
        (ITEMS, &[0, 0, DAGGER, 0, 3]),
        (ITEMS, &[0, 0, TWO_HANDED, 0, 1]),
        (EQUIPMENT, &[0, 0, 0, 0, SHIELD]),
        (EQUIPMENT, &[0, 0, 0, 0, TWO_HANDED]),
        (EQUIPMENT, &[0, 0, 0, 0, SHIELD]),
        (EQUIPMENT, &[0, 0, 0, 0, SWORD]),
        (EQUIPMENT, &[0, 0, 0, 0, DAGGER]),
        (EQUIPMENT, &[0, 0, 0, 0, HELMET]),
        (EQUIPMENT, &[0, 0, 0, 0, CROWN]),
        (EQUIPMENT, &[0, 0, 0, 0, RING]),
        (EQUIPMENT, &[0, 0, 0, 0, MEDICINE]),
        (EQUIPMENT, &[0, 0, 0, 0, 77]),
        (EQUIPMENT, &[1, 1, 1, 2]),
        (EQUIPMENT, &[1, 2, 1, 0]),
        (EQUIPMENT, &[1, 2, 0, 0, DAGGER]),
        (EQUIPMENT, &[1, 2, 0, 0, TWO_HANDED]),
        (EQUIPMENT, &[1, 2, 0, 0, SWORD]),
        (HEAL, &[0, 0]),
        (EQUIPMENT, &[0, 0, 1, 5]),
        (EQUIPMENT, &[0, 0, 0, 0, TWO_HANDED]),
        (EQUIPMENT, &[0, 0, 1, 9]),
        (EQUIPMENT, &[0, 0, 1, 1]),
    ];
    both("equipment", &script(commands), 120, unchanged);
    // Who can wear the crown is asked of the class in 2003
    both("equipment_class", &script(commands), 120, |database| {
        database.system.equipment_setting = lcf::System::EQUIPMENT_SETTING_CLASS;
        database.actors[1].class_id = 1;
    });
}

/// The damage goes into a variable and needs a random number for each actor.
#[test]
fn simulated_attack() {
    let commands: &[(i32, &[i32])] = &[
        // Enough HP to stand all this
        (PARAMETERS, &[0, 0, 0, 0, 0, 900]),
        (HEAL, &[0, 0]),
        (ATTACK, &[0, 0, 100, 0, 0, 0, 1, 1]),
        (ATTACK, &[0, 0, 200, 100, 100, 4, 1, 2]),
        (ATTACK, &[0, 0, 0, 0, 0, 4, 1, 3]),
        (HEAL, &[0, 0]),
        (CONDITION, &[0, 0, 0, RAGE]),
        (ATTACK, &[0, 0, 300, 400, 400, 0, 1, 4]),
        (HEAL, &[0, 0]),
        (ATTACK, &[1, 1, 100, 0, 0, 10, 0, 0]),
        (ATTACK, &[1, 2, 9999, 0, 0, 1, 1, 5]),
        (ATTACK, &[1, 2, 9999, 0, 0, 1, 1, 6]),
        // A random number only if there is variance
        (VARIABLE, &[0, 7, 7, 0, 3, 1, 1000]),
    ];
    both("attack", &script(commands), 80, unchanged);
}

#[test]
fn names_and_graphics() {
    let name = EventCommand::CHANGE_HERO_NAME;
    let title = EventCommand::CHANGE_HERO_TITLE;
    let sprite = EventCommand::CHANGE_SPRITE_ASSOCIATION;
    let face = EventCommand::CHANGE_ACTOR_FACE;
    let maps = named(&[
        (name, "Other", &[1]),
        (name, "Hero2", &[2]),
        (name, "x", &[9]),
        (title, "Sir", &[1]),
        (title, "Title2", &[2]),
        (sprite, "tree", &[1, 3, 1]),
        (sprite, "stone", &[2, 2, 0]),
        (sprite, "body", &[1, 1, 0]),
        (sprite, "body", &[9, 1, 0]),
        (face, "mask", &[1, 3]),
        (face, "face", &[2, 2]),
        (face, "mask", &[9, 3]),
        (MEMBERS, "", &[1, 0, 1]),
        (MEMBERS, "", &[1, 0, 2]),
        (MEMBERS, "", &[0, 0, 3]),
    ]);
    both("names", &maps, 80, |database| {
        database.actors[0].transparent = true
    });
}

#[test]
fn classes_and_battle_commands() {
    let class = EventCommand::CHANGE_CLASS;
    let battle = EventCommand::CHANGE_BATTLE_COMMANDS;
    let commands: &[(i32, &[i32])] = &[
        (LEVEL, &[0, 0, 0, 0, 3, 0]),
        (PARAMETERS, &[0, 0, 0, 2, 0, 25]),
        (battle, &[1, 1, 4, 1]),
        (battle, &[1, 1, 4, 1]),
        (battle, &[1, 1, 1, 0]),
        (battle, &[1, 1, 99, 1]),
        (battle, &[1, 2, 0, 0]),
        (battle, &[1, 2, 5, 1]),
        // All actors, class 1, level kept, skills replaced, values kept
        (class, &[0, 0, 1, 0, 1, 0, 1]),
        (class, &[1, 1, 2, 1, 2, 1, 1]),
        (EXP, &[1, 1, 0, 0, 300, 1]),
        (class, &[1, 1, 1, 0, 0, 2, 1]),
        (class, &[1, 2, 2, 0, 1, 3, 1]),
        (class, &[1, 2, 2, 0, 2, 1, 0]),
        (class, &[1, 2, 0, 1, 2, 0, 1]),
        (class, &[1, 1, 9, 0, 1, 0, 0]),
        (battle, &[0, 0, 6, 1]),
        (battle, &[0, 0, 7, 1]),
        (battle, &[0, 0, 8, 1]),
        (battle, &[0, 0, 9, 1]),
        (battle, &[0, 0, 2, 1]),
        (battle, &[0, 0, 3, 1]),
    ];
    // RPG Maker 2000 has neither of the two commands
    both("classes", &script(commands), 600, |database| {
        database.actors[1].class_id = 2;
    });
}

/// The death of the whole party ends the game; an empty party does not.
#[test]
fn game_over() {
    let empty: &[(i32, &[i32])] = &[
        (MEMBERS, &[1, 0, 1]),
        (MEMBERS, &[1, 0, 2]),
        (HP, &[0, 0, 1, 0, 9999, 1]),
    ];
    both("empty_party", &script(empty), 40, unchanged);
    let endings: [(&str, i32, &[i32]); 4] = [
        ("over_hp", HP, &[0, 0, 1, 0, 99999, 1]),
        ("over_state", CONDITION, &[0, 0, 0, 1]),
        ("over_attack", ATTACK, &[0, 0, 9999, 0, 0, 0, 0, 0]),
        ("over_member", MEMBERS, &[1, 0, 2]),
    ];
    for (name, code, parameters) in endings {
        let commands: &[(i32, &[i32])] = &[
            (HP, &[1, 1, 1, 0, 99999, 1]),
            (code, parameters),
            (GOLD, &[0, 0, 5]),
        ];
        both(name, &script(commands), 60, unchanged);
    }
}

/// Steps with states that hurt and heal after some of them.
fn walk_with_states(name: &str, poison_type: i32, rage_type: i32) {
    let commands: &[(i32, &[i32])] = &[
        (CONDITION, &[0, 0, 0, POISON]),
        (CONDITION, &[1, 1, 0, WEAK]),
        (CONDITION, &[1, 2, 0, RAGE]),
        (HP, &[0, 0, 1, 0, 30, 0]),
        (SP, &[0, 0, 1, 0, 10]),
    ];
    for engine in [2000, 2003] {
        let mut database = party_database(engine);
        let poison = &mut database.states[POISON as usize - 1];
        poison.hp_change_type = poison_type;
        poison.hp_change_map_steps = 2;
        poison.hp_change_map_val = 7;
        poison.sp_change_type = State::CHANGE_TYPE_GAIN;
        poison.sp_change_map_steps = 3;
        poison.sp_change_map_val = 2;
        let rage = &mut database.states[RAGE as usize - 1];
        rage.hp_change_type = State::CHANGE_TYPE_GAIN;
        rage.hp_change_map_steps = 1;
        rage.hp_change_map_val = 1;
        rage.sp_change_type = rage_type;
        rage.sp_change_map_steps = 2;
        rage.sp_change_map_val = 3;
        let name = format!("{name}_{engine}");
        compare_with_original(&Case {
            frames: 400,
            keys: |frame| match (frame / 70) % 2 {
                _ if frame < 30 => vec![],
                0 => vec![Button::Right],
                _ => vec![Button::Left],
            },
            ..Case::new(&name, &from_file(&database), script(commands))
        });
    }
}

#[test]
fn steps_heal() {
    walk_with_states("heal", State::CHANGE_TYPE_GAIN, State::CHANGE_TYPE_NOTHING);
}

/// Losses make the screen flash.
#[test]
fn steps_hurt() {
    walk_with_states("hurt", State::CHANGE_TYPE_LOSE, State::CHANGE_TYPE_LOSE);
}
