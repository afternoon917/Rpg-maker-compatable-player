//! The input of a name and the keyboards of the encodings.

use super::scene_menu::{ENGINES, menu_case, menu_database, party, presses};
use super::*;
use crate::engine::scene::SceneKind;

use Button::{Cancel, Decision, Down, Left, Right, Up};

fn enter_name(actor_id: i32, page: i32, use_default: bool) -> EventCommand {
    command(
        EventCommand::ENTER_HERO_NAME,
        &[actor_id, page, i32::from(use_default)],
    )
}

fn latin_keys(frame: i32) -> Vec<Button> {
    // The default name goes, no further; "Done" brings it back
    let mut keys = vec![Cancel; 6];
    keys.extend([Left, Up, Decision]);
    // Symbols: "$A" signs until the name is full, and one of them half erased
    keys.extend([
        Left, Decision, Down, Decision, Decision, Decision, Decision, Cancel, Cancel,
    ]);
    // Around the empty rows of the symbols, and back to the letters
    keys.extend([
        Up, Up, Up, Down, Down, Down, Right, Right, Left, Up, Decision,
    ]);
    // Around the wide keys and the empty cells of the letters
    keys.extend([Right, Right, Left, Left, Down, Right, Right, Up]);
    // To the space, which is as wide as the row, and more until the name is full
    keys.extend([
        Up, Right, Right, Right, Right, Left, Down, Decision, Right, Left, Decision, Decision,
        Decision,
    ]);
    keys.extend([Up, Left, Down, Decision]);
    // Another actor on the symbols: empty name, a sign, done
    keys.extend([Cancel, Decision, Left, Up, Decision]);
    // A page that does not exist and a name that is too long already
    keys.extend([Decision, Cancel, Cancel, Decision, Left, Up, Decision]);
    // The names in the menu
    keys.extend([Cancel, Cancel]);
    presses(frame, &keys)
}

#[test]
fn name_input() {
    for (number, (ldb_id, options)) in (0..).zip(ENGINES) {
        let mut database = menu_database(ldb_id);
        database.actors[2].name = "A long, long name".into();
        let commands = vec![
            party(0, 3),
            enter_name(1, 0, true),
            enter_name(2, 1, false),
            enter_name(3, [7, -1, 2][number], true),
        ];
        let game = compare_with_original(&Case {
            frames: 620,
            options,
            keys: latin_keys,
            ..menu_case("name", &database, commands)
        });
        assert_eq!(game.scenes.shown, SceneKind::Map, "{ldb_id}");
        let actor = game.actors.get(1).expect("there");
        assert_ne!(actor.name(&game.env), "Hero1", "{ldb_id}");
    }
}

/// All pages of the encoding one after the other with a character of each, then the same
/// actor again: the new name is erased and "Done" brings it back.
fn all_pages(frame: i32) -> Vec<Button> {
    // One character less and one of the first page, then around the last rows
    let mut keys = vec![Cancel, Decision, Right, Left, Left, Right, Up, Down];
    // To the key for the next page
    keys.extend([Left, Up, Left]);
    for _ in 0..4 {
        keys.extend([Decision, Down, Decision, Cancel, Decision, Up]);
    }
    keys.extend([Right, Decision]);
    keys.extend([Cancel; 12]);
    keys.extend([
        Right, Left, Up, Down, Down, Up, Left, Up, Decision, Decision,
    ]);
    presses(frame, &keys)
}

#[test]
fn name_input_of_other_encodings() {
    let encodings = [
        ("932", "勇者"),
        ("949", "용사"),
        ("936", "勇士"),
        ("950", "勇者"),
        ("1251", "Герой"),
    ];
    for (number, (encoding, name)) in encodings.into_iter().enumerate() {
        let ldb_id = [2000, 2003][number % 2];
        let mut database = menu_database(ldb_id);
        database.actors[0].name = name.into();
        let game = compare_with_original(&Case {
            frames: 460,
            encoding,
            keys: all_pages,
            ..menu_case("name-pages", &database, vec![enter_name(1, 0, true); 2])
        });
        assert_eq!(game.scenes.shown, SceneKind::Map, "{encoding}");
        let actor = game.actors.get(1).expect("there");
        assert_ne!(actor.name(&game.env), name, "{encoding}");
    }
}
