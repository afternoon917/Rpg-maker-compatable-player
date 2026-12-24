//! The scene for the order of the party.

use super::scene_menu::{ENGINES, menu_case, menu_database, party, presses};
use super::*;
use crate::engine::scene::SceneKind;

use Button::{Cancel, Decision, Down, Up};

/// Open, leave, open
const OPEN: [Button; 4] = [Cancel, Decision, Cancel, Decision];
/// The new order in the menu, the scene once more and back to the map
const END: [Button; 4] = [Decision, Decision, Cancel, Cancel];

/// The same actor twice and one taken back; "Redo" by the answer and by the key; reversed
fn four_actors(frame: i32) -> Vec<Button> {
    let mut keys = OPEN.to_vec();
    keys.extend([Decision, Decision, Down, Down, Decision, Cancel, Decision]);
    keys.extend([Down, Decision, Up, Up, Decision]);
    keys.extend([Down, Decision]);
    keys.extend([
        Decision, Down, Decision, Down, Decision, Down, Decision, Cancel,
    ]);
    keys.extend([Up, Decision, Up, Decision, Up, Decision, Up, Decision]);
    keys.extend(END);
    presses(frame, &keys)
}

fn two_actors(frame: i32) -> Vec<Button> {
    let mut keys = OPEN.to_vec();
    keys.extend([Decision, Decision, Cancel, Down, Decision, Cancel, Decision]);
    keys.extend([Up, Decision]);
    keys.extend([Down, Decision]);
    keys.extend([Decision, Down, Decision, Cancel]);
    keys.extend([Down, Decision, Up, Decision]);
    keys.extend(END);
    presses(frame, &keys)
}

/// Places are taken and given back, an actor cannot get two, all answers to the question, and
/// the new order in the menu and on the map. Two and four actors.
#[test]
fn order_of_the_party() {
    for (number, &(ldb_id, options)) in ENGINES[1..].iter().enumerate() {
        let mut database = menu_database(ldb_id);
        database.system.menu_commands = vec![7, 5];
        let mut commands = Vec::new();
        if number == 0 {
            commands.extend([party(0, 3), party(0, 5)]);
        } else {
            database.terms.easyrpg_order_scene_confirm = "Done".into();
            database.terms.easyrpg_order_scene_redo = "Again".into();
        }
        let game = compare_with_original(&Case {
            frames: 330,
            options,
            keys: match number {
                0 => four_actors,
                _ => two_actors,
            },
            ..menu_case("order", &database, commands)
        });
        assert_eq!(game.scenes.shown, SceneKind::Map, "{number}");
        let first = [5, 2][number];
        assert_eq!(game.party.actor_ids().next(), Some(first), "{ldb_id}");
    }
}
