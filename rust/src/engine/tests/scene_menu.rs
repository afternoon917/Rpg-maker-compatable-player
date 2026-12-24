//! The main menu, the end of the game and game over, and what the tests of other menus need.

use super::drawing_map::screen_of_size;
use super::drawing_windows::noise;
use super::*;
use crate::engine::scene::SceneKind;
use crate::engine::testing::Image;
use crate::lcf::{State, Terms};
use crate::text::Encoding;

/// 2000, 2003 and RPG Maker 2003 English, with the options of a [`Case`]
pub(super) const ENGINES: [(i32, &[&str]); 3] =
    [(2000, &[]), (2003, &[]), (2003, &["--engine", "rpg2k3e"])];

/// The database of the tests about the state, with names for all that menus show. The images
/// are in [`images`].
pub(super) fn menu_database(ldb_id: i32) -> Database {
    let mut database = super::state::party_database(ldb_id);
    database.system.system_name = "system".into();
    database.system.gameover_name = "over".into();
    for (actor, index) in database.actors.iter_mut().zip([3, 0, 15, 7, 9]) {
        actor.face_name = "faces".into();
        actor.face_index = index;
        actor.character_name = "bodies".into();
    }
    for (number, item) in (1..).zip(&mut database.items) {
        item.name = format!("Item {number}");
        item.description = format!("What $A item {number} does");
        item.price = number * 35;
    }
    for (number, skill) in (1..).zip(&mut database.skills) {
        skill.description = format!("What skill {number} does");
    }
    for (number, state) in (1..).zip(&mut database.states) {
        state.name = format!("State{number}");
        state.color = number;
    }
    database.states[SLEEP as usize - 1].restriction = State::RESTRICTION_DO_NOTHING;
    database.terms = Terms {
        command_item: "Items".into(),
        command_skill: "Skills".into(),
        menu_equipment: "Equipment".into(),
        menu_save: "Save".into(),
        menu_quit: "Quit".into(),
        status: "Status".into(),
        row: "Row".into(),
        order: "Order".into(),
        wait_on: "Wait on".into(),
        wait_off: "Wait off".into(),
        gold: "G".into(),
        lvl_short: "Lv".into(),
        hp_short: "HP".into(),
        sp_short: "SP".into(),
        exp_short: "E".into(),
        normal_status: "Normal".into(),
        level: "Level".into(),
        health_points: "Health".into(),
        spirit_points: "Magic".into(),
        attack: "Attack".into(),
        defense: "Defense".into(),
        spirit: "Mind".into(),
        agility: "Agility".into(),
        weapon: "Weapon".into(),
        shield: "Shield".into(),
        armor: "Armor".into(),
        helmet: "Helmet".into(),
        accessory: "Other".into(),
        possessed_items: "Owned".into(),
        equipped_items: "Equipped".into(),
        sp_cost: "Cost".into(),
        exit_game_message: "Shall it end?".into(),
        yes: "Yes!".into(),
        no: "No, no".into(),
        ..database.terms
    };
    database
}

/// A system graphic with which people can read the menus. No two parts of it are equal.
fn readable_system() -> Image {
    const COLORS: [[u8; 3]; 10] = [
        [200, 200, 200],
        [90, 160, 230],
        [230, 160, 60],
        [110, 110, 110],
        [230, 220, 60],
        [230, 60, 60],
        [170, 90, 220],
        [220, 100, 160],
        [60, 200, 100],
        [60, 200, 200],
    ];
    let bases = COLORS.into_iter().chain([
        [0, 0, 0], // transparent
        [10, 20, 60],
        [140, 140, 170],
        [60, 70, 120],
        [30, 80, 110],
        [0, 0, 20],
    ]);
    let palette: Vec<_> = bases
        .flat_map(|base| [0, 7, 14, 21].map(|light| base.map(|color| color + light)))
        .collect();
    let pick = |x: usize, y: usize| match (x, y) {
        (_, 48..) => (x / 16 + y / 16 * 3) % 10,
        (0..32, 0..32) => 11,
        (32..64, 0..32) if !(3..29).contains(&(x - 32)) || !(3..29).contains(&y) => 12,
        (40..56, 8..24) => 12,
        (64..96, 0..32) => 13,
        (96..128, 0..32) => 14,
        (16..32, 32..48) => 15,
        (128..160, _) => 9 - y / 16,
        _ => 10,
    };
    Image::new(160, 80, &palette, |x, y| {
        let shade = (x * 5 + y * 3 + x * y / 7) % 4;
        match pick(x, y) {
            10 => 0,
            color => color * 4 + shade,
        }
    })
}

pub(super) fn images() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("System/system.png", readable_system().png()),
        ("FaceSet/faces.png", noise(192, 192, 2).png()),
        ("CharSet/bodies.png", noise(288, 256, 3).png()),
        ("GameOver/over.png", noise(320, 240, 4).png()),
    ]
}

/// The commands run when the map begins, then the keys come. All pictures are compared.
pub(super) fn menu_case<'a>(
    name: &'a str,
    database: &'a Database,
    mut commands: Vec<EventCommand>,
) -> Case<'a> {
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let start = EventPage::TRIGGER_AUTO_START;
    Case {
        pixels: Some(2),
        files: images(),
        ..Case::new(
            name,
            database,
            vec![map_with(vec![event(1, 8, 3, start, commands)])],
        )
    }
}

/// Presses one key after the other, for [`Case::keys`]: the first in frame 10, the next each
/// time 6 frames later. A key waits for the end of a transition.
pub(super) fn presses(frame: i32, keys: &[Button]) -> Vec<Button> {
    let number = usize::try_from(frame / 6 - 2).unwrap_or(usize::MAX);
    match keys.get(number) {
        Some(key) if frame % 6 == 0 => vec![*key],
        _ => vec![],
    }
}

/// Add or remove, actor
pub(super) fn party(remove: i32, actor_id: i32) -> EventCommand {
    command(EventCommand::CHANGE_PARTY_MEMBERS, &[remove, 0, actor_id])
}

fn condition(actor_id: i32, state_id: i32) -> EventCommand {
    command(
        EventCommand::CHANGE_CONDITION,
        &[1, actor_id, 0, state_id, 0],
    )
}

/// Nobody can use skills with this state.
const SLEEP: i32 = 3;

use Button::{Cancel, Decision, Down, Up};

/// One to four actors with states, all commands with their answers, and a forbidden one
#[test]
fn main_menu() {
    for (number, (ldb_id, options)) in (0..).zip(ENGINES) {
        let mut database = menu_database(ldb_id);
        database.system.menu_commands = vec![5, 6, 8, 7, 1, 2, 3, 4];
        let forbid = command(EventCommand::CHANGE_SAVE_ACCESS, &[0]);
        let gold = command(EventCommand::CHANGE_GOLD, &[0, 0, 98_765]);
        let mut commands = vec![
            party(0, 3),
            condition(2, SLEEP),
            condition(3, 2),
            forbid,
            gold,
        ];
        if number > 0 {
            commands.push(party(0, 5));
        }
        let game = compare_with_original(&Case {
            frames: 400,
            options,
            keys: match ldb_id {
                2000 => |frame| {
                    let skills = [Down, Decision, Down, Decision, Cancel];
                    let save = [Down, Down, Decision, Down, Decision];
                    presses(frame, &[&[Cancel][..], &skills, &save].concat())
                },
                _ => |frame| {
                    // The first one to the back and the front again, then all others back
                    let mut keys = vec![Cancel, Down, Decision, Decision, Decision, Decision];
                    keys.extend([Decision, Down, Decision]);
                    keys.extend([Decision, Down, Down, Decision]);
                    keys.extend([Decision, Up, Decision]);
                    // The last one stays
                    keys.extend([Decision, Decision]);
                    // Wait on and off, save
                    keys.extend([Down, Decision, Decision, Up, Up, Up, Decision]);
                    presses(frame, &keys)
                },
            },
            ..menu_case("main-menu", &database, commands)
        });
        let scene = game.scenes.shown;
        assert_eq!(scene, SceneKind::End, "{ldb_id}");
    }
}

/// Commands that no party or one actor cannot use, the debug menu of a test play, and a larger screen
#[test]
fn main_menu_without_a_party() {
    let resolution = ("EasyRPG.ini", b"[Game]\nFakeResolution=1\n".to_vec());
    for (number, ldb_id) in [2000, 2003, 2003].into_iter().enumerate() {
        let mut database = menu_database(ldb_id);
        // 9 and 77 are not in the editor
        database.system.menu_commands = vec![1, 5, 77, 7, 6, 9, 4];
        let mut commands = vec![party(1, 1), party(1, 2)];
        if number == 2 {
            database.battlecommands.easyrpg_disable_row_feature = true;
            // One actor cannot change the order
            commands.push(party(0, 1));
        }
        let mut case = menu_case("no-party", &database, commands);
        case.files.push(resolution.clone());
        case.files.push(screen_of_size(416, 288));
        case.options = [&["--test-play"][..], &[], &[]][number];
        case.frames = 300;
        case.keys = |frame| {
            let all = [Decision, Down].repeat(9);
            presses(frame, &[&[Cancel][..], &all].concat())
        };
        if number == 2 {
            case.keys = |frame| presses(frame, &[Cancel, Up, Up, Up, Up, Decision, Cancel]);
        }
        compare_with_original(&case);
    }
}

/// All answers, with and without texts of the game
#[test]
fn end_of_the_game() {
    for texts in [true, false] {
        let mut database = menu_database(2003);
        if !texts {
            let terms = &mut database.terms;
            for term in [&mut terms.exit_game_message, &mut terms.yes, &mut terms.no] {
                term.clear();
            }
        }
        let game = compare_with_original(&Case {
            frames: 330,
            title: true,
            keys: |frame| {
                let quit = [Cancel, Up, Decision];
                let answers = [Cancel, Decision, Decision, Decision, Up, Decision];
                let keys = [&[Decision][..], &quit, &answers].concat();
                presses(frame - 70, &keys)
            },
            ..menu_case("end", &database, vec![])
        });
        assert_eq!(game.scenes.shown, SceneKind::Title);
    }
}

/// With a picture, without one and with one that does not exist, from a dark screen
#[test]
fn game_over() {
    for (ldb_id, picture) in [(2000, "over"), (2003, ""), (2003, "nothing")] {
        let mut database = menu_database(ldb_id);
        database.system.gameover_name = picture.into();
        let mut commands = vec![command(EventCommand::GAME_OVER, &[])];
        if picture.is_empty() {
            commands.insert(0, command(EventCommand::ERASE_SCREEN, &[0]));
        }
        let game = compare_with_original(&Case {
            frames: 260,
            title: true,
            keys: |frame| match frame {
                90 | 200 => vec![Decision],
                150 => vec![Cancel],
                _ => vec![],
            },
            files: [images(), vec![screen_of_size(361, 247)]].concat(),
            ..menu_case("game-over", &database, commands)
        });
        assert_eq!(game.scenes.shown, SceneKind::Title, "{picture}");
    }
}

/// The row in a damaged saved game is neither the front nor the back. A skill of this actor is
/// stronger, as in the front row, and weaker for the actor, as in the back row. The menu brings
/// the actor to the front.
#[test]
fn a_row_that_does_not_exist() {
    let mut database = menu_database(2003);
    database.system.menu_commands = vec![2, 6];
    database.skills[0] = lcf::Skill {
        id: 1,
        name: "Heal".into(),
        scope: lcf::Skill::SCOPE_SELF,
        affect_hp: true,
        power: 100,
        physical_rate: 0,
        magical_rate: 0,
        variance: 0,
        easyrpg_affected_by_row_modifiers: true,
        ..Default::default()
    };
    let mut case = menu_case("row", &database, vec![]);
    case.frames = 90;
    let file = save_at(&case, &[70]).remove(0);
    let encoding = Encoding::for_name(case.encoding).unwrap();
    let mut save = lcf::Save::read(&file, encoding).unwrap();
    save.actors[0].row = 2;
    save.actors[0].current_hp = 1;
    save.actors[0].current_sp = 10;
    save.actors[0].skills = vec![1];
    case.load = Some(save.write(lcf::Engine::Rm2k3, encoding).unwrap());
    case.frames = 480;
    case.keys = |frame| {
        let skill = [Cancel, Decision, Decision, Decision, Decision];
        let row = [Cancel, Cancel, Down, Decision, Decision];
        presses(frame - 80, &[skill, row].concat())
    };
    let game = compare_with_original(&case);
    let actor = &game.actors.get(1).unwrap().data;
    assert_eq!(actor.row, lcf::SaveActor::ROW_TYPE_FRONT);
    assert_eq!(actor.current_hp, 1 + 100 * 125 / 100 * 75 / 100);
}

/// Two keys in one frame play the sound of the cursor two times. The sound has an unknown
/// format, so the warning on the screen counts: for the input of a number, a choice, a list
/// with one column and one with two.
#[test]
fn two_keys_in_a_frame() {
    use Button::{PageDown, PageUp, Right};
    let mut database = menu_database(2003);
    database.system.menu_commands = vec![1, 2, 3];
    database.system.cursor_se.name = "cursor".into();
    let items = (1..=6).map(|id| command(EventCommand::CHANGE_ITEMS, &[0, 0, id, 0, 1]));
    let input = command(EventCommand::INPUT_NUMBER, &[3, 1]);
    let mut commands: Vec<_> = items.chain([input]).collect();
    commands.push(text_command(EventCommand::SHOW_CHOICE, 0, "", &[0]));
    for (index, text) in (0..).zip(["One", "Two", "Three"]) {
        let option = EventCommand::SHOW_CHOICE_OPTION;
        commands.push(text_command(option, 0, text, &[index]));
    }
    commands.push(command(EventCommand::SHOW_CHOICE_END, &[]));
    let sound = ("Sound/cursor.wav", b"no sound".to_vec());
    let game = compare_with_original(&Case {
        frames: 300,
        keys: |frame| match frame {
            60 => vec![Up, Right],
            110 => vec![Down, PageDown],
            200 => vec![Down, PageDown],
            220 => vec![Up, PageUp],
            280 => vec![Down, Right],
            80 | 130 | 240 => vec![Decision],
            160 => vec![Cancel],
            _ => vec![],
        },
        files: [images(), vec![sound]].concat(),
        ..menu_case("two-keys", &database, commands)
    });
    assert_eq!(game.variables.get(1), 1);
    assert_eq!(game.scenes.shown, SceneKind::Item);
}
