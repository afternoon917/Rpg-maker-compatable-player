//! The equipment scene.

use super::scene_menu::{ENGINES, menu_case, menu_database, party, presses};
use super::*;
use crate::engine::scene::SceneKind;
use crate::lcf::{Item, State, System};

use Button::{Cancel, Decision, Down, Left, PageDown, PageUp, Right, Up};

// Of `party_database`
const HELMET: usize = 5;
const CROWN: usize = 9;
const WEAK: i32 = 5;
const RAGE: i32 = 6;

fn give(item_id: i32, count: i32) -> EventCommand {
    command(EventCommand::CHANGE_ITEMS, &[0, 0, item_id, 0, count])
}

fn condition(actor_id: i32, state_id: i32) -> EventCommand {
    command(
        EventCommand::CHANGE_CONDITION,
        &[1, actor_id, 0, state_id, 0],
    )
}

/// Actor 2 has two weapons, the equipment of 3 is fixed and 4 has a cursing state. Poison and
/// rage change the parameters, the crown is cursed, and there are more weapons than fit into
/// the list.
fn equipment_database(ldb_id: i32) -> Database {
    let mut database = menu_database(ldb_id);
    database.system.menu_commands = vec![3, 5, 7];
    database.actors[2].lock_equipment = true;
    database.actors[2].class_id = 1;
    database.states[1].affect_type = State::AFFECT_TYPE_HALF;
    database.states[1].affect_attack = true;
    database.states[1].affect_agility = true;
    database.states[WEAK as usize - 1].cursed = true;
    database.items[CROWN - 1].cursed = true;
    database.items[HELMET - 1].cursed = false;
    for id in 10..=24 {
        database.items.push(Item {
            id,
            name: format!("Blade {id}"),
            description: format!("Blade number {id}"),
            r#type: Item::TYPE_WEAPON,
            // Less, as much as and more than the sword
            atk_points1: id % 3,
            def_points1: 11 * (id % 2),
            spi_points1: 7,
            agi_points1: 40 * (id % 4),
            ..Default::default()
        });
    }
    database
}

fn commands() -> Vec<EventCommand> {
    let mut commands = vec![party(0, 3), party(0, 4)];
    commands.extend((1..=24).map(|id| give(id, 1 + id % 2)));
    commands.extend([condition(1, 2), condition(2, RAGE), condition(4, WEAK)]);
    commands
}

/// Choosing a slot, the list with its scrolling and the preview, wearing and taking off,
/// weapons for two hands, cursed items, and the other actors
fn walk(frame: i32, to_equip: &[Button]) -> Vec<Button> {
    // Around the slots
    let mut keys = to_equip.to_vec();
    keys.extend([Down, Down, Down, Down, Down, Up, PageDown, PageDown, PageUp]);
    // Along the weapons, to the end of the list and back
    keys.extend([Decision, Right, Down, Left, PageDown]);
    keys.extend([Down; 8]);
    keys.extend([Right, Up, Up, Up, Up, Up, Cancel]);
    // A weapon for two hands, then a shield, which takes it off again
    keys.extend([Decision, Right, Decision]);
    keys.extend([Down, Decision, Decision]);
    keys.extend([Up, Decision, Right, Cancel, Down]);
    // No armor
    keys.extend([Down, Decision, Right, Decision]);
    // The cursed crown, which stays
    keys.extend([Down, Decision, Right, Decision, Decision]);
    // A ring
    keys.extend([Down, Decision, Decision]);
    // Two weapons
    keys.extend([Right, Up, Up, Up, Decision, Right, Decision]);
    keys.extend([Up, Decision, Right, Right, Decision]);
    // Fixed equipment, a cursing state, around the party
    keys.extend([Right, Decision, Down, Right, Decision, Right, Left, Left]);
    keys.extend([Cancel, Cancel]);
    presses(frame, &keys)
}

#[test]
fn equipment() {
    for (ldb_id, options) in ENGINES {
        let mut database = equipment_database(ldb_id);
        if !options.is_empty() {
            database.terms.easyrpg_equipment_arrow = "=>".into();
        }
        let game = compare_with_original(&Case {
            frames: 650,
            options,
            keys: match ldb_id {
                2000 => |frame| walk(frame, &[Cancel, Down, Down, Decision, Decision]),
                _ => |frame| walk(frame, &[Cancel, Decision, Decision]),
            },
            ..menu_case("equipment", &database, commands())
        });
        // RPG Maker 2000 has no states that curse: the last keys stay in the list there
        let end = match ldb_id {
            2000 => SceneKind::Menu,
            _ => SceneKind::Map,
        };
        assert_eq!(game.scenes.shown, end, "{ldb_id}");
    }
}

/// Which items the class may wear, one actor who cannot be left with the keys, and the wide
/// arrow of Japanese games
#[test]
fn equipment_by_class() {
    let mut database = equipment_database(2003);
    database.system.equipment_setting = System::EQUIPMENT_SETTING_CLASS;
    database.items[CROWN - 1].cursed = false;
    let mut commands = commands();
    commands.extend([party(1, 2), party(1, 3), party(1, 4)]);
    let game = compare_with_original(&Case {
        frames: 200,
        encoding: "932",
        keys: |frame| {
            let mut keys = vec![Cancel, Decision, Decision, Right, Left];
            // No crown for an actor without a class
            keys.extend([Down, Down, Down, Decision, Down, Right, Cancel]);
            keys.extend([Up, Up, Up, Decision, Right, Decision, Cancel]);
            presses(frame, &keys)
        },
        ..menu_case("equipment-class", &database, commands)
    });
    assert_eq!(game.scenes.shown, SceneKind::Menu);
}
