//! The map: tiles, panorama, characters, shadows, tone and flash of the screen.

use super::super::map_data::*;
use super::*;
use crate::engine::testing::Image;
use crate::gfx::image::files;
use crate::lcf::{Chipset, Terrain, TreeMap};

const ENGINES: [i32; 2] = [2000, 2003];

/// Another number for each place
fn mix(x: usize, y: usize, variant: usize) -> usize {
    let number = (x * 7919 + y * 104_729 + variant * 1_299_709 + 12_345) as u32;
    let number = (number ^ number >> 13).wrapping_mul(0x5BD1_E995);
    (number >> 1 ^ number >> 16) as usize
}

/// 256 colors, the first one is transparent in most images.
fn palette() -> Vec<[u8; 3]> {
    let color = |index| [0, 8, 16].map(|shift| (mix(index, 0, 5) >> shift) as u8);
    (0..256).map(color).collect()
}

/// Squares of `size` pixels in all colors. `hole` is asked for the square and the place in it.
fn squares(
    (width, height): (usize, usize),
    size: usize,
    variant: usize,
    hole: impl Fn([usize; 2], [usize; 2]) -> bool,
) -> Vec<u8> {
    let pixel = |x, y| {
        let (square, inside) = ([x / size, y / size], [x % size, y % size]);
        match hole(square, inside) {
            true => 0,
            // The corner shows how the square lies
            false => {
                1 + mix(
                    square[0],
                    square[1],
                    variant + usize::from(inside == [1, 2]),
                ) % 255
            }
        }
    };
    Image::new(width, height, &palette(), pixel).png()
}

/// Tiles without holes, with some and with nothing else. Every quarter is another one.
fn chipset_image(variant: usize) -> Vec<u8> {
    squares((480, 256), 8, variant, |[x, y], [px, py]| {
        if [x / 2, y / 2] == [18, 8] {
            // The upper tile where nothing is
            return true;
        }
        match mix(x / 2, y / 2, variant + 9) % 8 {
            0 => true,
            1 => px == py,
            2 => (px + py) % 2 == 0,
            3 => y % 2 == 0,
            _ => false,
        }
    })
}

/// Eight characters of 24x32 pixels in each pose
fn charset_image(variant: usize) -> Vec<u8> {
    squares((288, 256), 8, variant, |[x, y], [px, py]| {
        (x % 3 != 1 && y % 4 == 0) || (px * py) % 7 == 6
    })
}

/// Chipset 1 and 2 with images. Some tiles are above the characters.
pub(super) fn with_images(ldb_id: i32) -> Database {
    let mut database = database_of(ldb_id);
    let passages = |count, step| {
        let above = |index| match index % step {
            0 => 0xF | passable::ABOVE as u8,
            _ => 0xF,
        };
        (0..count).map(above).collect::<Vec<u8>>()
    };
    let chipset = |id| Chipset {
        id,
        chipset_name: format!("tiles{id}"),
        passable_data_lower: passages(162, 4 + id as usize),
        passable_data_upper: passages(144, 2 + id as usize),
        terrain_data: vec![1; 162],
        animation_type: i32::from(id == 1),
        animation_speed: i32::from(id == 2),
        ..Default::default()
    };
    database.chipsets = vec![chipset(1), chipset(2)];
    let mut hero = lcf::Actor {
        id: 1,
        character_name: "people".into(),
        character_index: 6,
        ..Default::default()
    };
    hero.setup(match ldb_id {
        2003 => lcf::Engine::Rm2k3,
        _ => lcf::Engine::Rm2k,
    });
    database.actors = vec![hero];
    database.system.airship_name = "people".into();
    database.system.airship_index = 3;
    database.system.boat_name = "people".into();
    database.system.system_name = "system".into();
    database
}

pub(super) fn images() -> Vec<(&'static str, Vec<u8>)> {
    let panorama = |size, variant| squares(size, 20, variant, |_, _| false);
    vec![
        ("ChipSet/tiles1.png", chipset_image(1)),
        ("ChipSet/tiles2.png", chipset_image(2)),
        ("CharSet/people.png", charset_image(3)),
        ("CharSet/$large.png", charset_image(4)),
        ("Panorama/small.png", panorama((160, 80), 5)),
        ("Panorama/large.png", panorama((640, 480), 6)),
        ("System/system.png", squares((160, 80), 4, 7, |_, _| false)),
        ("System/other.png", squares((160, 80), 4, 8, |_, _| false)),
    ]
}

/// A map with all kinds of tiles
pub(super) fn mixed_map(width: i32, height: i32, events: Vec<Event>) -> lcf::Map {
    let mut map = map_of_size(width, height, events);
    let place = |at: usize| mix(at % width as usize, at / width as usize, 77);
    for (at, tile) in map.lower_layer.iter_mut().enumerate() {
        let number = place(at) as i32 / 8;
        *tile = match place(at) % 8 {
            kind @ 0..3 => {
                let depth = if kind == 2 { number % 16 } else { 0 };
                kind as i32 * BLOCK_A_STRIDE + depth * 50 + number / 16 % 47
            }
            3 => BLOCK_C + number % 3 * BLOCK_C_STRIDE,
            4 => BLOCK_D + number % 600,
            _ => BLOCK_E + number % 144,
        } as i16;
    }
    for (at, tile) in map.upper_layer.iter_mut().enumerate() {
        if place(at) / 1024 % 4 == 0 {
            *tile = (BLOCK_F + place(at) as i32 / 4096 % 144) as i16;
        }
    }
    map
}

/// An event that runs once in parallel
pub(super) fn script(id: i32, mut commands: Vec<EventCommand>) -> Event {
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    event(id, 0, 0, EventPage::TRIGGER_PARALLEL, commands)
}

/// A character of the charset, `change` for the rest
pub(super) fn person(id: i32, x: i32, y: i32, change: impl Fn(&mut EventPage)) -> Event {
    let mut event = event(id, x, y, EventPage::TRIGGER_ACTION, vec![]);
    let page = &mut event.pages[0];
    page.character_name = "people".into();
    page.character_index = id % 8;
    page.character_direction = id % 4;
    change(page);
    event
}

/// The start of the party, with the airship at the same place
pub(super) fn start_at(x: i32, y: i32) -> TreeMap {
    let mut tree = tree();
    (tree.start.party_x, tree.start.party_y) = (x, y);
    tree.start.airship_map_id = 1;
    (tree.start.airship_x, tree.start.airship_y) = (x, y);
    tree
}

/// `RPG_RT.ini` for a screen of another size
pub(super) fn screen_of_size(width: i32, height: i32) -> (&'static str, Vec<u8>) {
    let ini = format!("[RPG_RT]\nGameTitle=test\nFullPackageFlag=1\nWinW={width}\nWinH={height}\n");
    ("RPG_RT.ini", ini.into_bytes())
}

/// Around in a circle, `frame` is the number of the first direction.
pub(super) fn walk(frame: i32) -> Vec<Button> {
    let directions = [
        Button::Right,
        Button::Down,
        Button::Left,
        Button::Left,
        Button::Up,
        Button::Up,
        Button::Right,
    ];
    vec![directions[(frame / 90) as usize % 7]]
}

pub(super) fn tint(color: [i32; 4], tenths: i32) -> EventCommand {
    let [red, green, blue, gray] = color;
    command(
        EventCommand::TINT_SCREEN,
        &[red, green, blue, gray, tenths, 0],
    )
}

/// All water with all shores and depths, all ground with all edges, all other tiles, on a
/// screen that shows the whole map
#[test]
fn every_tile() {
    let lower = (0..3 * 16 * 47).map(|n| n / 752 * BLOCK_A_STRIDE + n / 47 % 16 * 50 + n % 47);
    let lower = lower.chain((0..3).map(|n| BLOCK_C + n * BLOCK_C_STRIDE));
    let lower = lower
        .chain(BLOCK_D..BLOCK_D_END)
        .chain(BLOCK_E..BLOCK_E_END);
    let mut map = map_of_size(60, 51, vec![]);
    for (tile, id) in map.lower_layer.iter_mut().zip(lower) {
        *tile = id as i16;
    }
    for (tile, id) in map.upper_layer.iter_mut().rev().zip(BLOCK_F..BLOCK_F_END) {
        *tile = id as i16;
    }
    for (ldb_id, chipset_id, frames) in [(2000, 1, 80), (2003, 2, 50)] {
        map.chipset_id = chipset_id;
        let mut files = images();
        files.push(screen_of_size(960, 816));
        compare_with_original(&Case {
            pixels: Some(2),
            frames,
            files,
            ..Case::new("tiles", &with_images(ldb_id), vec![map.clone()])
        });
    }
}

/// Everything that changes the tiles of a map while it is shown: chipsets, replaced tiles,
/// tones, and whether a panorama is behind them.
#[test]
fn changes_of_the_map() {
    let tileset = |id| command(EventCommand::CHANGE_MAP_TILESET, &[id]);
    let replace = |layer, old, new| command(EventCommand::TILE_SUBSTITUTION, &[layer, old, new]);
    let panorama = |name, parameters| text_command(EventCommand::CHANGE_PBG, 0, name, parameters);
    let changes = vec![
        wait(4),
        tint([150, 50, 100, 100], 5),
        wait(7),
        // The boat comes from the next map, and has the tone only in the frame after that.
        command(EventCommand::SET_VEHICLE_LOCATION, &[0, 0, 1, 9, 3]),
        tileset(2),
        wait(5),
        // The numbers are those of the editor, a tile can be replaced twice.
        replace(0, 1, 100),
        replace(0, 2, 5),
        replace(1, 3, 140),
        wait(1),
        replace(0, 100, 7),
        replace(1, 5, 0),
        tint([100, 100, 100, 0], 3),
        wait(5),
        panorama("small", &[0, 0, 0, 0, 0, 0]),
        wait(2),
        tint([20, 190, 100, 160], 0),
        tileset(1),
        wait(3),
        panorama("large", &[1, 1, 1, 3, 1, -4]),
        wait(8),
        panorama("", &[]),
        tint([100, 100, 100, 100], 0),
        wait(3),
        // Without a transition
        command(EventCommand::CHANGE_SCREEN_TRANSITIONS, &[0, 20]),
        command(EventCommand::CHANGE_SCREEN_TRANSITIONS, &[1, 20]),
        command(EventCommand::TELEPORT, &[2, 7, 8]),
    ];
    for ldb_id in ENGINES {
        let mut events = vec![script(1, changes.clone())];
        for id in 2..30 {
            events.push(person(id, id * 5 % 20, id * 7 % 15, |page| {
                if id % 2 == 0 {
                    page.character_name = "".into();
                    page.character_index = id * 5;
                }
                page.layer = id % 3;
                page.move_type = EventPage::MOVE_TYPE_RANDOM;
                page.move_frequency = 8;
            }));
        }
        // On the next map the same panorama, or none
        let maps = vec![mixed_map(20, 15, events), mixed_map(33, 22, vec![])];
        let mut tree = start_at(4, 6);
        tree.start.boat_map_id = 2;
        let game = compare_with_original(&Case {
            pixels: Some(2),
            frames: 420,
            files: images(),
            keys: walk,
            tree,
            ..Case::new("map-changes", &with_images(ldb_id), maps)
        });
        assert_eq!(game.map_id(), 2);
    }
}

/// To the right and down, for the parameters of a command
const JUMP: [i32; 4] = [
    MoveCommand::BEGIN_JUMP,
    MoveCommand::MOVE_RIGHT,
    MoveCommand::MOVE_DOWN,
    MoveCommand::END_JUMP,
];

/// Maps without ends, as large as the screen, have copies of all characters at the other side.
/// The airship flies over the border, with its shadow and all kinds of panoramas.
#[test]
fn maps_without_ends() {
    let shake = |strength, speed| command(EventCommand::SHAKE_SCREEN, &[strength, speed, 9, 0]);
    let mut database = with_images(2003);
    database.terrains[0].bush_depth = 2;
    for (scroll_type, panorama) in [(1, "small"), (2, "large"), (3, "small"), (0, "large")] {
        let commands = vec![
            command(EventCommand::ENTER_EXIT_VEHICLE, &[]),
            wait(12),
            shake(4, 6),
            tint([50, 130, 100, 60], 9),
            wait(4),
            text_command(EventCommand::CHANGE_SYSTEM_GRAPHICS, 0, "other", &[0, 0]),
            // Over the shadow, which stays on the ground
            command(
                EventCommand::MOVE_EVENT,
                &[&[10001, 8, 0, 1][..], &JUMP].concat(),
            ),
            wait(12),
            tint([100, 100, 100, 100], 2),
            wait(4),
            shake(9, 9),
        ];
        let mut events = vec![script(1, commands)];
        for id in 2..47 {
            // Columns from the upper to the lower border, where each covers the one behind
            let (x, y) = ((id % 3 * 2 + 18) % 21, (id - 2) / 3);
            events.push(person(id, x, y, |page| {
                page.move_type = EventPage::MOVE_TYPE_RANDOM;
                page.move_frequency = 7;
            }));
        }
        let mut map = mixed_map(21, 15, events);
        map.scroll_type = scroll_type;
        map.parallax_flag = true;
        map.parallax_name = panorama.into();
        map.parallax_loop_x = scroll_type != 1;
        map.parallax_loop_y = scroll_type != 2;
        map.parallax_auto_loop_x = scroll_type == 3;
        map.parallax_sx = 3;
        map.parallax_auto_loop_y = scroll_type != 0;
        map.parallax_sy = -2;
        for tile in map.lower_layer.iter_mut().step_by(3) {
            *tile = (BLOCK_E + 40) as i16;
        }
        compare_with_original(&Case {
            pixels: Some(2),
            frames: 320,
            files: images(),
            keys: walk,
            tree: start_at(20, 3),
            ..Case::new("loop", &database, vec![map])
        });
    }
}

/// Who covers whom, flashes, transparency, bushes of all depths, jumps, tiles as characters
/// and vehicles
#[test]
fn characters() {
    let flash = |id, color: [i32; 4], tenths| {
        let [red, green, blue, power] = color;
        command(
            EventCommand::FLASH_SPRITE,
            &[id, red, green, blue, power, tenths, 0],
        )
    };
    let commands = vec![
        flash(10001, [31, 10, 0, 31], 9),
        flash(5, [0, 31, 0, 20], 5),
        flash(6, [31, 31, 31, 9], 12),
        flash(7, [3, 4, 31, 31], 0),
        command(EventCommand::FLASH_SCREEN, &[31, 0, 15, 20, 8, 0]),
        wait(4),
        tint([90, 20, 150, 130], 4),
        flash(5, [31, 31, 0, 31], 9),
        wait(9),
        command(EventCommand::PLAYER_VISIBILITY, &[0]),
        wait(2),
        command(EventCommand::PLAYER_VISIBILITY, &[1]),
        command(EventCommand::SHAKE_SCREEN, &[5, 5, 9, 0]),
        command(EventCommand::ENTER_EXIT_VEHICLE, &[]),
    ];
    for ldb_id in ENGINES {
        let mut database = with_images(ldb_id);
        database.terrains = (1..5)
            .map(|id| Terrain {
                id,
                bush_depth: id - 1,
                ..Default::default()
            })
            .collect();
        for chipset in &mut database.chipsets {
            chipset.terrain_data = (0..162).map(|index| index % 4 + 1).collect();
        }
        let mut events = vec![script(1, commands.clone())];
        for id in (2..60).rev() {
            // Several in each place
            let (x, y) = (3 + id % 12, 3 + id % 4 * 2);
            events.push(person(id, x, y, |page| {
                page.layer = id % 3;
                page.translucent = id % 5 == 0;
                page.move_type = id % 7;
                page.move_frequency = 2 + id % 7;
                page.move_speed = 1 + id % 6;
                page.animation_type = id % 6;
                page.move_route.repeat = true;
                page.move_route.move_commands = [
                    MoveCommand::BEGIN_JUMP,
                    MoveCommand::MOVE_DOWN,
                    MoveCommand::END_JUMP,
                    MoveCommand::INCREASE_TRANSP,
                    MoveCommand::MOVE_UP,
                ]
                .map(move_command)
                .to_vec();
                match id % 11 {
                    0 => page.character_name = "$large".into(),
                    1 => {
                        page.character_name = "".into();
                        page.character_index = id * 2;
                    }
                    _ => {}
                }
            }));
        }
        compare_with_original(&Case {
            pixels: Some(2),
            frames: 350,
            files: images(),
            keys: walk,
            tree: start_at(8, 6),
            ..Case::new("people", &database, vec![mixed_map(20, 15, events)])
        });
    }
}

/// With the extensions of the player a charset can have any size.
#[test]
fn large_characters() {
    let events = (2..9).map(|id| {
        person(id, id * 2, 4 + id % 3 * 3, |page| {
            page.character_name = "$large".into();
            page.animation_type = id % 6;
        })
    });
    let mut files = images();
    files.retain(|(name, _)| *name != "CharSet/$large.png");
    files.push((
        "CharSet/$large.png",
        squares((480, 320), 8, 4, |[x, y], _| (x + y) % 5 == 0),
    ));
    compare_with_original(&Case {
        pixels: Some(2),
        frames: 60,
        files,
        options: &["--patch-easyrpg"],
        ..Case::new(
            "large",
            &with_images(2003),
            vec![mixed_map(20, 15, events.collect())],
        )
    });
}

/// Larger screens show what is beside the map, with and without black borders around it.
#[test]
fn screens_of_other_sizes() {
    let fake = ("EasyRPG.ini", b"[Game]\nFakeResolution=1\n".to_vec());
    let commands = vec![
        wait(5),
        command(EventCommand::SHAKE_SCREEN, &[6, 6, 9, 0]),
        tint([30, 100, 160, 60], 6),
        command(EventCommand::ENTER_EXIT_VEHICLE, &[]),
        command(EventCommand::FLASH_SCREEN, &[9, 31, 9, 25, 8, 0]),
    ];
    for (screen, size, scroll_type, is_fake, panorama) in [
        ((416, 288), (20, 15), 0, true, "small"),
        ((416, 288), (20, 15), 0, false, "large"),
        ((361, 247), (30, 15), 3, true, ""),
        ((361, 247), (22, 15), 2, false, "small"),
        ((240, 160), (20, 17), 1, true, "large"),
        ((480, 272), (20, 40), 1, true, "large"),
        ((416, 288), (8, 6), 0, true, "small"),
        ((320, 240), (8, 20), 0, false, ""),
        ((320, 240), (9, 7), 3, false, "small"),
    ] {
        let (width, height) = size;
        let mut events = vec![script(1, commands.clone())];
        for id in 2..12 {
            events.push(person(id, id * 5 % width, id * 3 % height, |page| {
                page.move_type = EventPage::MOVE_TYPE_RANDOM;
                page.move_frequency = 8;
            }));
        }
        let mut map = mixed_map(width, height, events);
        map.scroll_type = scroll_type;
        map.parallax_flag = !panorama.is_empty();
        map.parallax_name = panorama.into();
        map.parallax_loop_x = panorama == "small";
        map.parallax_auto_loop_x = panorama == "small";
        map.parallax_sx = 5;
        let mut files = images();
        files.push(screen_of_size(screen.0, screen.1));
        if is_fake {
            files.push(fake.clone());
        }
        let database = with_images(2003);
        let game = compare_with_original(&Case {
            pixels: Some(2),
            frames: 100,
            files,
            keys: walk,
            tree: start_at(3, 3),
            ..Case::new("screens", &database, vec![map])
        });
        let shown = game.view.screen().unwrap();
        assert_eq!((shown.width(), shown.height()), screen);
    }
}

/// Numbers of tiles that the editor does not write, missing images and a chipset without one.
/// The warnings about them are on the screen, too.
#[test]
fn damaged_maps() {
    let mut events = vec![person(2, 6, 6, |page| {
        page.character_name = "missing".into()
    })];
    events.push(person(3, 7, 6, |page| {
        page.character_name = "".into();
        page.character_index = 30;
    }));
    let mut map = mixed_map(20, 15, events);
    let wrong = [-1, 47, 800, 3150, 3999, 4600, 5144, 9999];
    for (tile, id) in map.lower_layer[40..].iter_mut().zip(wrong) {
        *tile = id;
    }
    for (tile, id) in map.upper_layer[80..]
        .iter_mut()
        .zip([-1, 0, 9999, 10144, 20000])
    {
        *tile = id;
    }
    let database = with_images(2003);
    let mut empty = database.clone();
    empty.chipsets[0].chipset_name = "".into();
    let mut missing = database.clone();
    missing.chipsets[0].chipset_name = "missing".into();
    for database in [database, empty, missing] {
        compare_with_original(&Case {
            pixels: Some(2),
            frames: 200,
            files: images(),
            ..Case::new("damaged-map", &database, vec![map.clone()])
        });
    }
}

/// More warnings in one frame than fit on the screen: the last ones are visible, and how often
/// the very last one came.
#[test]
fn thousands_of_warnings() {
    let mut map = map_of_size(60, 60, vec![]);
    let wrong = (800..1000).chain(1800..2000).cycle().take(2400);
    for (tile, id) in map.lower_layer.iter_mut().zip(wrong.chain([47; 1200])) {
        *tile = id;
    }
    compare_with_original(&Case {
        pixels: Some(1),
        frames: 5,
        files: images(),
        ..Case::new("many-warnings", &with_images(2003), vec![map])
    });
}

/// A screen that is too large for the original stays as it was, but the game goes on with the
/// size it wants. The first flash decides which part of the screen flashes, and windows are not
/// in the middle.
#[test]
fn refused_screen() {
    let commands = vec![
        command(EventCommand::FLASH_SCREEN, &[31, 9, 9, 25, 20, 0]),
        text_command(EventCommand::SHOW_MESSAGE, 0, "\\$", &[]),
    ];
    compare_with_original(&Case {
        pixels: Some(0),
        frames: 40,
        files: vec![screen_of_size(1921, 100)],
        ..Case::new(
            "refused-screen",
            &database(),
            vec![map_with(vec![script(1, commands)])],
        )
    });
}

/// The screen goes and comes back.
fn transition(kind: i32) -> [EventCommand; 2] {
    [EventCommand::ERASE_SCREEN, EventCommand::SHOW_SCREEN].map(|code| command(code, &[kind]))
}

/// All transitions on a display with another size than the game wants
#[test]
fn transitions_of_refused_screens() {
    const MOSAIC: i32 = 17;
    for size in [(1921, 100), (1921, 300)] {
        // With a small one the original reads outside of the screen
        let kinds = (0..20).filter(|kind| size.1 > 240 || *kind != MOSAIC);
        let events = vec![script(1, kinds.flat_map(transition).collect())];
        let mut files = images();
        files.push(screen_of_size(size.0, size.1));
        compare_with_original(&Case {
            pixels: Some(0),
            frames: 1700,
            files,
            ..Case::new(
                "refused-transitions",
                &with_images(2003),
                vec![mixed_map(20, 15, events)],
            )
        });
    }
}

/// The screen comes and goes in blocks, and there are only a few in a row.
#[test]
fn random_blocks_of_narrow_screens() {
    let commands = [1, 2, 3].map(transition).concat();
    let map = mixed_map(20, 15, vec![script(1, commands)]);
    for width in [9, 17, 23] {
        let mut files = images();
        files.push(screen_of_size(width, 160));
        compare_with_original(&Case {
            pixels: Some(0),
            frames: 320,
            files,
            ..Case::new("narrow-screen", &with_images(2003), vec![map.clone()])
        });
    }
}

/// Tiles that do not exist in place of others: the original looks for their passage beyond the
/// end of its list, so only the state is compared.
#[test]
fn replaced_with_wrong_tiles() {
    let replace = |layer, old, new| command(EventCommand::TILE_SUBSTITUTION, &[layer, old, new]);
    let commands = vec![
        replace(0, 1, 255),
        replace(0, 2, 144),
        replace(0, 3, -1),
        replace(1, 0, 200),
        replace(1, 0, 144),
        replace(1, 999, 1),
        tint([50, 100, 100, 50], 0),
        wait(2),
    ];
    let game = compare_with_original(&Case {
        frames: 40,
        files: images(),
        ..Case::new(
            "wrong-tiles",
            &with_images(2003),
            vec![mixed_map(20, 15, vec![script(1, commands)])],
        )
    });
    assert_eq!(game.map.info.lower_tiles[1..4], [255, 144, 255]);
}

/// All kinds of tiles from a partly transparent chipset, with tones. The original tints each
/// number of a tile once, over what is there already. The editor writes only the first number of
/// an animated block, but all the others show the same picture.
#[test]
fn partly_transparent_tiles() {
    let mut map = mixed_map(20, 15, vec![]);
    for (at, tile) in map.lower_layer.iter_mut().enumerate() {
        if at % 3 == 0 {
            *tile = (BLOCK_C + at as i32 / 3 * 7 % 150) as i16;
        }
    }
    // Numbers that cannot exist look like others
    map.lower_layer[40..46].copy_from_slice(&[1000, 800, 850, 1050, 1001, 801]);
    let commands = vec![
        wait(8),
        tint([150, 50, 100, 60], 0),
        wait(30),
        tint([100, 100, 100, 160], 2),
        wait(9),
        tint([20, 110, 180, 100], 0),
        wait(9),
        tint([100, 100, 100, 100], 0),
    ];
    map.events.push(script(1, commands));

    let (width, height) = (480, 256);
    let mut lines = Vec::new();
    for y in 0..height {
        lines.push(0);
        for x in 0..width {
            let square = mix(x / 6, y / 6, 11);
            let color = [0, 8, 16].map(|shift| (square >> shift) as u8);
            let alpha = [0, 60, 200, 255][square / 7 % 4];
            lines.extend(color.into_iter().chain([alpha]));
        }
    }
    let header = files::png_header(width as u32, height as u32, 8, 6);
    let chipset = files::png_of(&[
        (b"IHDR", &header),
        (b"IDAT", &files::deflate(&lines)),
        (b"IEND", &[]),
    ]);
    let mut files = images();
    files.retain(|(name, _)| *name != "ChipSet/tiles1.png");
    files.push(("ChipSet/tiles1.png", chipset));
    compare_with_original(&Case {
        pixels: Some(2),
        frames: 90,
        files,
        // Else images with more than 256 colors are not loaded
        options: &["--patch-easyrpg"],
        ..Case::new("partly-transparent", &with_images(2000), vec![map])
    });
}
