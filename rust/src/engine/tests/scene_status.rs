//! The status scene.

use super::scene_menu::{ENGINES, menu_case, menu_database, party, presses};
use super::*;
use crate::engine::scene::SceneKind;

use Button::{Cancel, Decision, Down, Left, Right};

/// RPG Maker 2000 has no command for it: the patch "direct menu" opens it with the menu key.
const DIRECT: &[&str] = &["--patch-direct-menu", "1"];

/// All actors around: states, the back row, classes, no experience for another level and
/// points that are low or gone. The keys for the sides do nothing with a party of one.
#[test]
fn status() {
    for (ldb_id, mut options) in ENGINES {
        let mut database = menu_database(ldb_id);
        database.system.menu_commands = vec![5, 6];
        database.actors[1].class_id = 2;
        database.actors[2].final_level = 3;
        let change = |code, actor, value| command(code, &[1, actor, 1, 0, value, 1]);
        let mut commands = vec![
            party(0, 3),
            party(0, 4),
            // 3 loses all SP, 2 most of its HP, 1 is poisoned
            change(EventCommand::CHANGE_SP, 3, 999),
            change(EventCommand::CHANGE_HP, 2, 100),
            command(EventCommand::CHANGE_CONDITION, &[1, 1, 0, 2, 0]),
            // A title and a face of its own
            text_command(EventCommand::CHANGE_HERO_TITLE, 0, "The second", &[2]),
            text_command(EventCommand::CHANGE_ACTOR_FACE, 0, "faces", &[1, 11]),
        ];
        if ldb_id == 2000 {
            database.terms.easyrpg_status_scene_name = "Called".into();
        }
        commands.push(command(EventCommand::CHANGE_GOLD, &[0, 0, 4_321]));
        if ldb_id == 2000 {
            // The subscreen and the actor
            commands.extend([set_variable(1, 4), set_variable(2, 1)]);
            commands.extend([party(1, 2), party(1, 3), party(1, 4)]);
            options = DIRECT;
        }
        let game = compare_with_original(&Case {
            frames: 220,
            options,
            keys: match ldb_id {
                2000 => |frame| {
                    let keys = [Cancel, Right, Right, Right, Right, Left, Left, Cancel];
                    presses(frame, &keys)
                },
                _ => |frame| {
                    let mut keys = vec![Cancel];
                    // The second one goes to the back first
                    keys.extend([Down, Decision, Down, Decision]);
                    keys.extend([Button::Up, Decision, Decision]);
                    keys.extend([Right, Right, Right, Right, Left, Left, Down, Cancel]);
                    keys.push(Cancel);
                    presses(frame, &keys)
                },
            },
            ..menu_case("status", &database, commands)
        });
        assert_eq!(game.scenes.shown, SceneKind::Map, "{ldb_id}");
    }
}
