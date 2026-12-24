//! The scenes for items and skills: the lists, the choice of an actor and the teleports.

use super::drawing_map::screen_of_size;
use super::scene_menu::{ENGINES, images, menu_case, menu_database, party, presses};
use super::*;
use crate::engine::scene::SceneKind;
use crate::lcf::{Animation, Attribute, Item, Learning, Skill, Sound};
use Button::{Cancel, Decision, Down, Left, PageDown, Right, Up};

const POISON: i32 = 2;
const SLEEP: i32 = 3;

// Items
const SWORD: i32 = 1;
const POTION: i32 = 2;
const TONIC: i32 = 3;
const MAIL: i32 = 4;
const PANACEA: i32 = 5;
const PHOENIX: i32 = 6;
const BOOK: i32 = 7;
const SEED: i32 = 8;
const LAMP: i32 = 9;
const HORN: i32 = 10;
const WAND: i32 = 11;
const BELL: i32 = 12;
const JUNK: i32 = 13;
const ORB: i32 = 14;
const ROPE: i32 = 15;
const BUTTON: i32 = 16;
const ROYAL: i32 = 17;
const ANKH: i32 = 18;

// Skills
const HEAL: i32 = 1;
const HEAL_ALL: i32 = 2;
const WARP: i32 = 6;
const ESCAPE: i32 = 7;
const SIGNAL: i32 = 8;
const SKILLS: i32 = 16;

fn skills(rpg2k3: bool) -> Vec<Skill> {
    let heal = |scope, power| Skill {
        scope,
        power,
        affect_hp: true,
        animation_id: 1,
        sp_cost: 4,
        ..Default::default()
    };
    let states = |set: &[bool]| Skill {
        scope: Skill::SCOPE_ALLY,
        state_effects: set.to_vec(),
        sp_cost: 3,
        animation_id: 1,
        ..Default::default()
    };
    let of_type = |kind| Skill {
        r#type: kind,
        occasion_field: true,
        sp_cost: 5,
        ..Default::default()
    };
    let mut skills = vec![
        Skill {
            variance: 4,
            magical_rate: 9,
            physical_rate: 3,
            ..heal(Skill::SCOPE_ALLY, 25)
        },
        Skill {
            sp_type: Skill::SP_TYPE_PERCENT,
            sp_percent: 15,
            variance: 2,
            ..heal(Skill::SCOPE_PARTY, 15)
        },
        Skill {
            affect_sp: true,
            // No animation: a warning
            animation_id: 0,
            ..heal(Skill::SCOPE_SELF, 7)
        },
        states(&[false, true]),
        Skill {
            power: 40,
            ..states(&[true])
        },
        of_type(Skill::TYPE_TELEPORT),
        of_type(Skill::TYPE_ESCAPE),
        Skill {
            switch_id: 6,
            ..of_type(Skill::TYPE_SWITCH)
        },
        // 9: a switch only for battles
        Skill {
            occasion_field: false,
            occasion_battle: true,
            ..of_type(Skill::TYPE_SWITCH)
        },
        // 10: against enemies
        heal(Skill::SCOPE_ENEMY, 10),
        // 11: too expensive
        Skill {
            sp_cost: 999,
            ..heal(Skill::SCOPE_ALLY, 10)
        },
        // 12: inflicts poison
        Skill {
            reverse_state_effect: true,
            ..states(&[false, true])
        },
        // 13: needs a weapon with the first attribute
        Skill {
            attribute_effects: vec![true],
            affect_attr_defence: false,
            ..heal(Skill::SCOPE_ALLY, 30)
        },
        // 14: the second attribute does damage to who has the best rank for it
        Skill {
            attribute_effects: vec![false, true],
            affect_attr_defence: true,
            affect_sp: true,
            ..heal(Skill::SCOPE_ALLY, 30)
        },
        // 15: takes HP too
        Skill {
            easyrpg_hp_cost: 90,
            ..heal(Skill::SCOPE_ALLY, 12)
        },
        // 16: only sleep, which ends with a battle, so only an item can use it
        states(&[false, false, true]),
    ];
    for (id, skill) in (1..).zip(&mut skills) {
        skill.id = id;
        skill.name = format!("Skill{id}");
        if id == 3 || id == 10 {
            skill.name.push_str(" with a very long name indeed");
        }
        skill.description = format!("What skill {id} does");
        if !rpg2k3 {
            skill.sp_type = Skill::SP_TYPE_COST;
        }
    }
    assert_eq!(skills.len() as i32, SKILLS);
    skills
}

fn items() -> Vec<Item> {
    let item = |kind| Item {
        r#type: kind,
        uses: 1,
        occasion_field2: true,
        ..Default::default()
    };
    let medicine = |recover_hp| Item {
        recover_hp,
        ..item(Item::TYPE_MEDICINE)
    };
    let special = |skill_id| Item {
        skill_id,
        ..item(Item::TYPE_SPECIAL)
    };
    let switch = |switch_id| Item {
        switch_id,
        ..item(Item::TYPE_SWITCH)
    };
    let mut items = vec![
        Item {
            atk_points1: 9,
            attribute_set: vec![true],
            ..item(Item::TYPE_WEAPON)
        },
        medicine(30),
        Item {
            uses: 3,
            recover_hp_rate: 10,
            recover_sp: 9,
            ..medicine(1)
        },
        Item {
            half_sp_cost: true,
            attribute_set: vec![false, true],
            ..item(Item::TYPE_ARMOR)
        },
        Item {
            entire_party: true,
            state_set: vec![false, true, true],
            recover_hp_rate: 20,
            ..medicine(0)
        },
        Item {
            ko_only: true,
            state_set: vec![true],
            recover_hp_rate: 25,
            ..medicine(0)
        },
        Item {
            skill_id: 16,
            ..item(Item::TYPE_BOOK)
        },
        Item {
            max_hp_points: 30,
            max_sp_points: 4,
            atk_points2: 5,
            def_points2: 2,
            spi_points2: 1,
            agi_points2: -3,
            ..item(Item::TYPE_MATERIAL)
        },
        Item {
            uses: 2,
            ..switch(5)
        },
        Item {
            occasion_field2: false,
            occasion_battle: true,
            ..switch(7)
        },
        Item {
            use_skill: true,
            skill_id: HEAL,
            ..item(Item::TYPE_WEAPON)
        },
        Item {
            uses: 0,
            ..special(HEAL_ALL)
        },
        item(Item::TYPE_NORMAL),
        special(WARP),
        special(ESCAPE),
        special(SIGNAL),
        Item {
            actor_set: vec![true, false, false, false, false],
            class_set: vec![true, false, false],
            entire_party: true,
            ..medicine(10)
        },
        // Cures sleep
        special(16),
    ];
    for number in 19..=60 {
        items.push(item(if number % 2 == 0 {
            Item::TYPE_NORMAL
        } else {
            Item::TYPE_ARMOR
        }));
    }
    for (id, item) in (1..).zip(&mut items) {
        item.id = id;
        item.name = format!("Item{id}");
        // Longer than a column: the place to the right wipes what reaches into it
        if id == PANACEA || id == LAMP {
            item.name.push_str(" with a very long name indeed");
        }
        item.description = format!("What item {id} does");
    }
    items
}

fn database_of(ldb_id: i32) -> Database {
    let mut database = menu_database(ldb_id);
    let rpg2k3 = ldb_id == 2003;
    database.system.menu_commands = vec![1, 2, 3, 4, 5];
    database.items = items();
    database.skills = skills(rpg2k3);
    database.attributes = vec![
        Attribute {
            id: 1,
            r#type: Attribute::TYPE_PHYSICAL,
            a_rate: 200,
            b_rate: 150,
            c_rate: 100,
            d_rate: 50,
            e_rate: 0,
            ..Default::default()
        },
        Attribute {
            id: 2,
            r#type: Attribute::TYPE_MAGICAL,
            a_rate: -100,
            b_rate: 300,
            c_rate: -50,
            d_rate: 70,
            e_rate: 0,
            ..Default::default()
        },
    ];
    database.animations = vec![Animation {
        id: 1,
        ..Default::default()
    }];
    for (number, actor) in (1..).zip(&mut database.actors) {
        actor.initial_equipment = Default::default();
        actor.skills = (1..=SKILLS)
            .filter(|id| *id != 16)
            .map(|skill_id| Learning {
                id: skill_id,
                level: 1,
                skill_id,
            })
            .collect();
        // Ranks for the second attribute: A for the first actor, B for the second
        actor.attribute_ranks = vec![2, number % 3];
    }
    database.actors[0].initial_equipment.weapon_id = SWORD as i16;
    database.actors[1].initial_equipment.armor_id = MAIL as i16;
    let terms = &mut database.terms;
    terms.easyrpg_item_number_separator = "\x01".into();
    terms.easyrpg_skill_cost_separator = "\x01".into();
    database
}

fn give(item_id: i32, count: i32) -> EventCommand {
    command(EventCommand::CHANGE_ITEMS, &[0, 0, item_id, 0, count])
}

fn condition(actor_id: i32, state_id: i32) -> EventCommand {
    command(
        EventCommand::CHANGE_CONDITION,
        &[1, actor_id, 0, state_id, 0],
    )
}

/// HP and SP of everybody go down
fn hurt(hp: i32, sp: i32) -> [EventCommand; 2] {
    [
        command(EventCommand::CHANGE_HP, &[0, 0, 1, 0, hp, 0]),
        command(EventCommand::CHANGE_SP, &[0, 0, 1, 0, sp]),
    ]
}

fn kill(actor_id: i32) -> EventCommand {
    command(EventCommand::CHANGE_HP, &[1, actor_id, 1, 0, 9999, 1])
}

/// Sounds that are no sounds: each time one is played its name comes onto the screen.
fn name_sounds(database: &mut Database) -> Vec<(&'static str, Vec<u8>)> {
    let sound = |name: &str| Sound {
        name: name.into(),
        volume: 100,
        tempo: 100,
        balance: 50,
    };
    let system = &mut database.system;
    system.cursor_se = sound("cur");
    system.decision_se = sound("dec");
    system.cancel_se = sound("can");
    system.buzzer_se = sound("buz");
    system.item_se = sound("use");
    for skill in &mut database.skills {
        skill.sound_effect = sound(if skill.id == WARP { "warp" } else { "skill" });
    }
    let junk = |name| (name, b"junk".to_vec());
    vec![
        junk("Sound/cur.wav"),
        junk("Sound/dec.wav"),
        junk("Sound/can.wav"),
        junk("Sound/buz.wav"),
        junk("Sound/use.wav"),
        junk("Sound/skill.wav"),
        junk("Sound/warp.wav"),
    ]
}

/// The list of items: columns, rows, scrolling, what cannot be chosen
#[test]
fn item_list() {
    for (ldb_id, options) in ENGINES {
        let database = database_of(ldb_id);
        let mut commands = vec![party(0, 2)];
        commands.extend([SWORD, POTION, HORN, JUNK, LAMP, ORB, ROPE].map(|id| give(id, 1)));
        commands.extend((19..=60).map(|id| give(id, id)));
        compare_with_original(&Case {
            frames: 500,
            options,
            keys: |frame| {
                // Every kind of entry that cannot be chosen: the sword, a switch for battles,
                // a normal item, teleport and escape without a target
                let mut keys = vec![Cancel, Decision, Decision, Right, Right, Right, Decision];
                keys.extend([Down, Decision, Left, Decision, Down, Decision]);
                // Down until the list scrolls, to the end, around the corners, up again
                keys.extend([Down; 14]);
                keys.extend([Down, Down, Down, Down, Down, Down, Down, Down, Down, Down]);
                keys.extend([Right, Right, Up, Left, Down, Down]);
                keys.extend([Up; 14]);
                keys.extend([Up, Up, Up, Up, Up, Up, Up, Up, Up, Up]);
                keys.extend([Left, Left, Left, PageDown, Cancel, Cancel]);
                presses(frame, &keys)
            },
            ..menu_case("item-list", &database, commands)
        });
    }
}

/// Without items there is one empty place; with one item the cursor cannot move.
#[test]
fn item_list_empty() {
    for (ldb_id, options) in ENGINES {
        let database = database_of(ldb_id);
        compare_with_original(&Case {
            frames: 100,
            options,
            keys: |frame| {
                let keys = [Cancel, Decision, Decision, Down, Right, Cancel, Cancel];
                presses(frame, &keys)
            },
            ..menu_case("item-none", &database, vec![])
        });
    }
}

/// Medicine for one and for all: what it heals, when it does nothing, the last one
#[test]
fn medicine() {
    for (ldb_id, options) in ENGINES {
        let database = database_of(ldb_id);
        let mut commands = vec![party(0, 2), party(0, 3)];
        commands.extend([POTION, PANACEA, PHOENIX, ROYAL].map(|id| give(id, 2)));
        commands.push(give(TONIC, 1));
        commands.extend(hurt(75, 30));
        commands.extend([condition(1, POISON), condition(2, SLEEP), kill(3)]);
        let game = compare_with_original(&Case {
            frames: 310,
            options,
            keys: |frame| {
                // Royal medicine for all, which only the first actor may take
                let mut keys = vec![Cancel, Decision, Down, Down, Decision, Decision];
                keys.extend([Cancel, Up, Up]);
                // Potion: two on the first actor, then none is left; not on the dead one
                keys.extend([Decision, Decision, Decision, Decision]);
                keys.extend([Down, Decision, Down, Decision, Cancel]);
                // The list has lost the potion: the tonic with three uses
                keys.extend([Decision, Decision, Down, Decision, Up, Decision, Decision]);
                keys.extend([Decision, Cancel]);
                // Panacea for all, twice, and once more
                keys.extend([Decision, Down, Decision, Decision, Decision, Cancel]);
                // Phoenix: not for the living, then for the dead one
                keys.extend([Decision, Decision, Down, Down, Decision, Decision, Cancel]);
                keys.extend([Cancel, Cancel]);
                presses(frame, &keys)
            },
            ..menu_case("medicine", &database, commands)
        });
        let count = |id| game.party.item_count(id);
        let counts = [POTION, TONIC, PANACEA, PHOENIX, ROYAL].map(count);
        assert_eq!(counts, [0, 0, 0, 1, 1]);
    }
}

/// Books, seeds, equipment with a skill, items with a skill, also with their sounds
#[test]
fn books_seeds_and_skills_of_items() {
    for (ldb_id, options) in ENGINES {
        let mut database = database_of(ldb_id);
        let sounds = name_sounds(&mut database);
        let mut commands = vec![party(0, 2), party(0, 3)];
        commands.extend([BOOK, BELL, ANKH].map(|id| give(id, 2)));
        commands.extend([give(SEED, 2), give(WAND, 1)]);
        commands.extend(hurt(75, 30));
        commands.extend([condition(2, SLEEP), condition(3, SLEEP), kill(3)]);
        let mut case = menu_case("book-seed", &database, commands);
        case.files.extend(sounds);
        case.options = options;
        case.frames = 300;
        case.keys = |frame| {
            // Book (7): learned once, not twice, not by the dead
            let mut keys = vec![Cancel, Decision, Decision, Decision, Decision, Down];
            keys.extend([Down, Decision, Cancel]);
            // Seed (8): two, and the third time none is left
            keys.extend([
                Right, Decision, Decision, Down, Decision, Down, Decision, Cancel,
            ]);
            // Wand (11), which is where the seed was: the best one who can act uses the skill
            keys.extend([Decision, Decision, Decision, Down, Down, Decision, Cancel]);
            // Bell (12): all
            keys.extend([Left, Down, Decision, Decision, Decision, Cancel]);
            // Ankh (18): wakes up
            keys.extend([Right, Decision, Down, Decision, Decision, Cancel]);
            keys.extend([Cancel, Cancel]);
            presses(frame, &keys)
        };
        let game = compare_with_original(&case);
        assert_eq!(game.party.item_count(BOOK), 1);
        assert_eq!(game.party.item_count(SEED), 0);
        let first = &game.actors.list[0].data;
        assert!(first.skills.contains(&16) && first.hp_mod == 30);
        // Only 2003 has items that are equipment with a skill, here to wake the second one up
        if ldb_id == 2003 {
            assert_eq!(game.party.item_count(ANKH), 1);
        }
    }
}

/// Where a skill can take the party: three maps with names
fn places<'a>(name: &'a str, database: &'a Database, commands: Vec<EventCommand>) -> Case<'a> {
    let mut case = menu_case(name, database, commands);
    case.maps.extend([map_with(vec![]), map_with(vec![])]);
    for (info, name) in case
        .tree
        .maps
        .iter_mut()
        .skip(1)
        .zip(["Home", "Town", "Far"])
    {
        info.name = name.into();
        if name == "Town" {
            info.name.push_str(" with a very long name indeed");
        }
    }
    // A target that is an area leads to the map that has the area
    case.tree.maps[4].r#type = crate::lcf::TreeMap::MAP_TYPE_AREA;
    case.tree.maps[4].parent_map = 2;
    case.tree.maps[4].name = "Area".into();
    case
}

/// Teleport and escape targets, and whether both are allowed
fn targets() -> Vec<EventCommand> {
    let teleport = |map, x, switch| {
        command(
            EventCommand::TELEPORT_TARGETS,
            &[0, map, x, 7, i32::from(switch > 0), switch],
        )
    };
    vec![
        teleport(2, 4, 0),
        teleport(3, 5, 8),
        teleport(4, 9, 0),
        command(EventCommand::ESCAPE_TARGET, &[3, 2, 3, 1, 9]),
    ]
}

/// Map and position
type Place = (i32, i32, i32);
type Keys = fn(i32) -> Vec<Button>;

/// Switches, teleports and escapes from the list of items: each leads to the map at once
#[test]
fn items_that_leave_the_menu() {
    // Where the party is then
    let choices: [(i32, Place, Keys); 4] = [
        (LAMP, (1, 0, 0), |frame| {
            // Two uses
            let keys = [Cancel, Decision, Decision, Cancel, Decision, Decision];
            presses(frame, &keys)
        }),
        (BUTTON, (1, 0, 0), |frame| {
            presses(frame, &[Cancel, Decision, Decision])
        }),
        (ORB, (3, 5, 7), |frame| {
            // Back from the places, then to the third one
            let keys = [
                Cancel, Decision, Decision, Down, Cancel, Decision, Right, Down,
            ];
            presses(frame, &[&keys[..], &[Left, Right, Decision]].concat())
        }),
        (ROPE, (3, 2, 3), |frame| {
            presses(frame, &[Cancel, Decision, Decision])
        }),
    ];
    // Each with one of the engines
    for ((item_id, place, keys), (ldb_id, options)) in
        choices.into_iter().zip(ENGINES.into_iter().cycle())
    {
        let mut database = database_of(ldb_id);
        let sounds = name_sounds(&mut database);
        let mut commands = vec![give(item_id, 1)];
        commands.extend(targets());
        let mut case = places("item-leave", &database, commands);
        case.files.extend(sounds);
        case.options = options;
        case.frames = 200;
        case.keys = keys;
        let game = compare_with_original(&case);
        assert_eq!(game.scenes.shown, SceneKind::Map, "{item_id}");
        let at = &game.player.data.base;
        assert_eq!(
            (at.map_id, at.position_x, at.position_y),
            place,
            "{item_id}"
        );
    }
}

/// Escape and teleport cannot be chosen without a target, when forbidden or in the air.
#[test]
fn ways_out_that_are_closed() {
    let database = database_of(2003);
    for (number, forbidden) in (0..).zip([true, false]) {
        let mut commands = vec![give(ORB, 1), give(ROPE, 1)];
        if forbidden {
            commands.extend(targets());
            for code in [
                EventCommand::CHANGE_TELEPORT_ACCESS,
                EventCommand::CHANGE_ESCAPE_ACCESS,
            ] {
                commands.push(command(code, &[0]));
            }
        }
        // The airship under the party, which gets in
        if number == 1 {
            commands.extend(targets());
            commands.push(command(
                EventCommand::SET_VEHICLE_LOCATION,
                &[2, 0, 1, 0, 0],
            ));
            commands.push(command(EventCommand::ENTER_EXIT_VEHICLE, &[]));
            commands.push(wait(20));
        }
        let mut case = places("way-closed", &database, commands);
        case.frames = 250;
        case.keys = |frame| {
            let keys = [Cancel, Decision, Decision, Right, Decision, Cancel, Cancel];
            presses(frame - 150, &keys)
        };
        let game = compare_with_original(&case);
        assert_eq!(game.player.data.aboard, number == 1);
    }
}

/// The list of skills: what can be chosen, costs, states that forbid skills, half costs
#[test]
fn skill_list() {
    for (ldb_id, options) in ENGINES {
        let mut database = database_of(ldb_id);
        let weak = &mut database.states[4];
        weak.restrict_magic = true;
        weak.restrict_magic_level = 5;
        let mut commands = vec![party(0, 2), party(0, 3)];
        commands.push(condition(2, 5));
        commands.extend(hurt(20, 0));
        // The third actor has no skills
        let learn = |skill_id| command(EventCommand::CHANGE_SKILLS, &[1, 3, 1, 0, skill_id, 0]);
        commands.extend((1..=15).map(learn));
        compare_with_original(&Case {
            frames: 390,
            options,
            keys: |frame| {
                // Over all skills, each with its help
                let mut keys = vec![Cancel, Down, Decision, Decision];
                keys.extend([Right; 15]);
                // Back up, choosing those that cannot be used
                keys.extend([Up, Up, Decision, Up, Decision, Right, Decision, Up, Up]);
                keys.extend([Decision, Right, Decision, Cancel]);
                // The second one has armor that halves the costs and a state that forbids some
                keys.extend([Decision, Down, Decision, Decision, Down, Down, Down, Down]);
                keys.extend([Down, Down, Decision, Down, Down, Up, Cancel]);
                // The third one without skills
                keys.extend([
                    Decision, Down, Down, Decision, Decision, Right, Down, Cancel,
                ]);
                keys.push(Cancel);
                presses(frame, &keys)
            },
            ..menu_case("skill-list", &database, commands)
        });
    }
}

/// Skills on one, on all and on oneself until the SP are gone
#[test]
fn skills_on_actors() {
    for (ldb_id, options) in ENGINES {
        let mut database = database_of(ldb_id);
        database.skills[0].sp_cost = 14;
        let sounds = name_sounds(&mut database);
        let mut commands = vec![party(0, 2), party(0, 3)];
        commands.extend(hurt(85, 0));
        commands.extend([condition(2, POISON), kill(3)]);
        let mut case = menu_case("skill-use", &database, commands);
        case.files.extend(sounds);
        case.options = options;
        case.frames = 350;
        case.keys = |frame| {
            // The second actor, whose armor halves the costs
            let mut keys = vec![Cancel, Down, Decision, Down, Decision];
            // Heal all, then on oneself, where no other can be chosen
            keys.extend([Right, Decision, Decision, Decision, Cancel]);
            keys.extend([Down, Left, Decision, Down, Decision, Decision, Cancel]);
            // Cure, then Revive (5): not for the living
            keys.extend([Right, Decision, Down, Decision, Decision, Cancel]);
            keys.extend([
                Down, Left, Decision, Decision, Down, Down, Decision, Decision,
            ]);
            // Heal until the SP are gone
            keys.extend([Cancel, Up, Up, Decision, Down, Down, Decision, Up, Decision]);
            keys.extend([Decision, Decision, Up, Decision, Decision, Cancel]);
            keys.extend([Cancel, Cancel, Cancel]);
            presses(frame, &keys)
        };
        let game = compare_with_original(&case);
        // The third one is up again, the second one cured and out of SP
        let [_, second, third] = [0, 1, 2].map(|index| &game.actors.list[index]);
        assert!(third.hp() > 0 && second.data.status.iter().all(|turns| *turns == 0));
        assert_eq!(second.sp(), 5);
    }
}

/// Poison, attributes with damage, HP costs, a skill without an animation
#[test]
fn skills_with_attributes() {
    for (ldb_id, options) in ENGINES {
        let mut database = database_of(ldb_id);
        for skill in &mut database.skills[11..15] {
            skill.sp_cost = 1;
        }
        let mut commands = vec![party(0, 2), party(0, 3)];
        commands.extend(hurt(50, 0));
        let game = compare_with_original(&Case {
            frames: 330,
            options,
            keys: |frame| {
                // To skill 12, which poisons
                let mut keys = vec![Cancel, Down, Decision, Decision];
                keys.extend([Down, Down, Down, Down, Down, Right]);
                keys.extend([Decision, Decision, Decision, Down, Decision, Cancel]);
                // 13 needs the sword, 14 does damage to some
                keys.extend([
                    Down, Left, Decision, Decision, Decision, Down, Decision, Cancel,
                ]);
                keys.extend([Right, Decision, Decision, Decision, Down, Decision, Down]);
                keys.extend([Decision, Cancel]);
                // 15 takes HP until too few are left
                keys.extend([
                    Left, Down, Decision, Down, Down, Decision, Decision, Decision,
                ]);
                keys.extend([Cancel, Cancel, Cancel, Cancel]);
                presses(frame, &keys)
            },
            ..menu_case("skill-attribute", &database, commands)
        });
        // Skill 15 has taken 90 HP once; only 2003 has skills that poison
        let first = &game.actors.list[0];
        let poisoned = first.data.status.get(1).is_some_and(|turns| *turns > 0);
        assert_eq!(poisoned, ldb_id == 2003);
        assert_eq!(first.hp(), 11);
    }
}

/// Switch, teleport and escape skills, also out of a boat
#[test]
fn skills_that_leave_the_menu() {
    // Where the party is then, and the keys
    let choices: [(Place, Keys); 3] = [
        // Teleport: skill 6
        ((2, 9, 7), |frame| {
            let keys = [
                Cancel, Down, Decision, Decision, Down, Down, Right, Decision,
            ];
            let more = [Cancel, Decision, Down, Decision];
            presses(frame - 180, &[&keys[..], &more].concat())
        }),
        // Escape: skill 7
        ((3, 2, 3), |frame| {
            let keys = [Cancel, Down, Decision, Decision, Down, Down, Down, Decision];
            presses(frame - 180, &keys)
        }),
        // Switch: skill 8
        ((1, 0, 0), |frame| {
            let keys = [
                Cancel, Down, Decision, Decision, Down, Down, Down, Right, Decision,
            ];
            presses(frame - 180, &keys)
        }),
    ];
    // Each with one of the engines
    for (number, ((place, keys), (ldb_id, options))) in choices.into_iter().zip(ENGINES).enumerate()
    {
        let mut database = database_of(ldb_id);
        let sounds = name_sounds(&mut database);
        database.terrains[0].boat_pass = true;
        let mut commands = targets();
        // Into the boat south of the party, before two of the three skills
        if number < 2 {
            commands.push(command(
                EventCommand::SET_VEHICLE_LOCATION,
                &[0, 0, 1, 0, 1],
            ));
            commands.push(command(EventCommand::ENTER_EXIT_VEHICLE, &[]));
            commands.push(wait(20));
        }
        let mut case = places("skill-leave", &database, commands);
        case.files.extend(sounds);
        case.options = options;
        case.frames = 350;
        case.keys = keys;
        let game = compare_with_original(&case);
        assert_eq!(game.scenes.shown, SceneKind::Map, "{number}");
        let at = &game.player.data.base;
        assert_eq!((at.map_id, at.position_x, at.position_y), place, "{number}");
    }
}

/// A menu that a command of the "direct menu" patch opens, also for an actor who is not in the
/// party, and on a larger screen
#[test]
fn opened_by_a_patch_on_a_larger_screen() {
    let database = database_of(2003);
    for (subscreen, actor) in [(1, 0), (2, -4), (2, 2)] {
        let mut commands = vec![party(0, 2)];
        commands.extend([give(POTION, 3), give(PANACEA, 1)]);
        commands.extend(hurt(75, 10));
        commands.extend([set_variable(10, subscreen), set_variable(11, actor)]);
        let mut case = menu_case("direct", &database, commands);
        let resolution = ("EasyRPG.ini", b"[Game]\nFakeResolution=1\n".to_vec());
        case.files.extend([resolution, screen_of_size(416, 288)]);
        case.options = &["--patch-direct-menu", "10"];
        case.frames = 150;
        case.keys = |frame| {
            let keys = [
                Cancel, Decision, Decision, Down, Decision, Cancel, Cancel, Cancel,
            ];
            presses(frame, &keys)
        };
        compare_with_original(&case);
    }
}

/// Without a party the list of items is there, and nothing can take a potion.
#[test]
fn items_without_a_party() {
    let database = database_of(2003);
    let commands = vec![
        party(1, 1),
        party(1, 2),
        give(POTION, 1),
        give(PANACEA, 1),
        set_variable(10, 1),
    ];
    let mut case = menu_case("nobody", &database, commands);
    case.files = images();
    case.options = &["--patch-direct-menu", "10"];
    case.frames = 100;
    case.keys = |frame| {
        let keys = [Cancel, Decision, Cancel, Right, Decision, Cancel, Cancel];
        presses(frame, &keys)
    };
    let game = compare_with_original(&case);
    assert_eq!(game.party.actor_ids().count(), 0);
    assert_eq!(game.party.item_count(POTION), 1);
}
