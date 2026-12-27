//! Pictures, weather, transitions and battle animations.

use super::*;
use crate::engine::game::Game;
use crate::engine::scene::SceneKind;
use crate::engine::testing::Image;
use crate::lcf::{Animation, AnimationCellData, AnimationFrame, AnimationTiming, SavePicture};

const SHOW: i32 = EventCommand::SHOW_PICTURE;
const MOVE: i32 = EventCommand::MOVE_PICTURE;
const ERASE: i32 = EventCommand::ERASE_PICTURE;
const TINT: i32 = EventCommand::TINT_SCREEN;
const FLASH: i32 = EventCommand::FLASH_SCREEN;
const SHAKE: i32 = EventCommand::SHAKE_SCREEN;

const PALETTE: [[u8; 3]; 6] = [
    [255, 0, 255],
    [200, 40, 10],
    [10, 220, 60],
    [5, 30, 250],
    [250, 240, 200],
    [90, 90, 100],
];

/// No symmetry, and holes of the color 0
fn pattern(width: usize, height: usize) -> Image {
    Image::new(width, height, &PALETTE, |x, y| {
        (x / 5 + y / 3 + x * y / 400) % 6
    })
}

/// The whole screen without holes
fn wallpaper(width: usize, height: usize) -> Image {
    Image::new(width, height, &PALETTE, |x, y| {
        1 + (x / 7 + y / 9 + x * y / 700) % 5
    })
}

pub(super) fn picture_files<'a>() -> Vec<(&'a str, Vec<u8>)> {
    vec![
        ("Picture/small.png", pattern(47, 32).png()),
        ("Picture/large.png", pattern(400, 300).png()),
        ("Picture/wall.png", wallpaper(320, 240).png()),
        ("Picture/sheet.png", pattern(96, 60).png()),
    ]
}

pub(super) fn show(name: &str, parameters: &[i32]) -> EventCommand {
    text_command(SHOW, 0, name, parameters)
}

/// The commands run at once, one after the other, without keys.
fn play(name: &str, database: &Database, commands: Vec<EventCommand>, frames: i32) -> Game {
    play_with(name, database, commands, frames, picture_files(), &[])
}

fn play_with(
    name: &str,
    database: &Database,
    mut commands: Vec<EventCommand>,
    frames: i32,
    files: Vec<(&str, Vec<u8>)>,
    options: &[&str],
) -> Game {
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let script = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands);
    let map = map_of_size(30, 25, vec![script]);
    let game = compare_with_original(&Case {
        pixels: Some(2),
        frames,
        files,
        options,
        ..Case::new(name, database, vec![map])
    });
    let is_over = !game.map.events[0].data.base.active;
    assert!(is_over, "{name}: {frames} frames are not enough");
    game
}

/// Position, zoom, transparency, holes, tone, rotation and waves, and how a move changes them.
#[test]
fn pictures() {
    let neutral = [100, 100, 100, 100];
    let picture =
        |id, [x, y]: [i32; 2], zoom, transparency, holes, tone: [i32; 4], effect: [i32; 2]| {
            let first = [id, 0, x, y, 0, zoom, transparency, holes];
            [&first[..], &tone, &effect].concat()
        };
    let moved =
        |id, [x, y]: [i32; 2], zoom, transparency, tone: [i32; 4], effect: [i32; 2], time| {
            let first = [id, 0, x, y, 0, zoom, transparency, 0];
            command(MOVE, &[&first[..], &tone, &effect, &[time, 0]].concat())
        };
    let commands = vec![
        // The later IDs are above the others, also when they are shown first
        show("small", &picture(4, [60, 60], 100, 0, 1, neutral, [0, 0])),
        show("large", &picture(2, [160, 120], 100, 0, 1, neutral, [0, 0])),
        show("small", &picture(5, [70, 66], 100, 40, 0, neutral, [0, 0])),
        show("wall", &picture(1, [200, 160], 100, 0, 1, neutral, [0, 0])),
        wait(1),
        show(
            "small",
            &picture(7, [-3, 5], 100, 0, 1, [50, 150, 0, 100], [0, 0]),
        ),
        show(
            "small",
            &picture(8, [310, 235], 150, 20, 1, [200, 0, 200, 0], [0, 0]),
        ),
        show("small", &picture(9, [200, 100], 237, 0, 1, neutral, [1, 5])),
        show(
            "large",
            &picture(3, [100, 200], 60, 50, 1, neutral, [1, 10]),
        ),
        show("small", &picture(6, [100, 160], 100, 0, 1, neutral, [2, 4])),
        show(
            "small",
            &picture(10, [250, 60], 300, 30, 1, [100, 100, 100, 0], [2, 10]),
        ),
        // Neither of them is visible
        show("small", &picture(11, [200, 200], 0, 0, 1, neutral, [0, 0])),
        show(
            "small",
            &picture(12, [200, 200], 100, 100, 1, neutral, [0, 0]),
        ),
        wait(3),
        moved(4, [160, 20], 250, 60, [0, 200, 30, 170], [0, 0], 7),
        moved(5, [10, 200], 33, 0, [100, 0, 0, 0], [1, 7], 4),
        moved(9, [100, 100], 100, 0, neutral, [0, 0], 9),
        moved(6, [300, 100], 100, 0, neutral, [0, 0], 6),
        moved(8, [150, 120], 0, 0, neutral, [2, 3], 5),
        moved(11, [150, 120], 200, 50, neutral, [1, 3], 5),
        wait(10),
        // Another image keeps its place, an erased one comes back
        show(
            "small",
            &picture(1, [160, 120], 400, 10, 1, neutral, [0, 0]),
        ),
        command(ERASE, &[2]),
        wait(1),
        show("wall", &picture(2, [0, 0], 100, 0, 1, neutral, [0, 0])),
        wait(1),
    ];
    for ldb_id in [2000, 2003] {
        play("pictures", &database_of(ldb_id), commands.clone(), 130);
    }
}

/// RPG Maker 2003 before 1.10: another transparency for the lower half. The screen flashes and
/// shakes with its pictures, but the tone is not for them.
#[test]
fn pictures_with_two_transparencies() {
    let picture = |id, x, y, zoom, top, effect: [i32; 2], bottom| {
        let first = [id, 0, x, y, 0, zoom, top, 1, 100, 100, 100, 100];
        [&first[..], &effect, &[bottom]].concat()
    };
    let moved = |id, x, y, zoom, top, effect: [i32; 2], time, bottom| {
        let first = [id, 0, x, y, 0, zoom, top, 0, 100, 100, 100, 100];
        command(MOVE, &[&first[..], &effect, &[time, 0, bottom]].concat())
    };
    let commands = vec![
        show("wall", &picture(1, 160, 120, 100, 0, [0, 0], 60)),
        show("small", &picture(2, 50, 30, 100, 100, [0, 0], 0)),
        show("small", &picture(3, 130, 60, 260, 0, [0, 0], 100)),
        show("small", &picture(4, 200, 160, 200, 30, [1, 6], 70)),
        show("small", &picture(5, 60, 180, 150, 80, [2, 6], 0)),
        command(TINT, &[50, 150, 100, 30, 5, 0]),
        wait(2),
        moved(1, 100, 100, 100, 100, [0, 0], 8, 0),
        moved(2, 80, 30, 200, 0, [0, 0], 8, 100),
        command(SHAKE, &[5, 5, 10, 0]),
        wait(3),
        command(FLASH, &[31, 10, 0, 31, 5, 0]),
        wait(8),
    ];
    play("two-transparencies", &database_of(2003), commands, 110);
}

/// The parameters of RPG Maker 2003 1.12
struct Picture2003E {
    id: i32,
    position: [i32; 2],
    fixed_to_map: bool,
    /// Columns, rows, 2 for an animation, speed or frame, played once
    sheet: [i32; 5],
    layer: i32,
    flags: i32,
    tone: [i32; 4],
    effect: [i32; 2],
}

impl Default for Picture2003E {
    fn default() -> Self {
        Self {
            id: 1,
            position: [160, 120],
            fixed_to_map: false,
            sheet: [1, 1, 0, 1, 0],
            layer: SavePicture::MAP_LAYER_WEATHER,
            flags: 1 | 32 | 64,
            tone: [100; 4],
            effect: [0, 0],
        }
    }
}

impl Picture2003E {
    fn show(&self, name: &str) -> EventCommand {
        let [x, y] = self.position;
        let first = [self.id, 0, x, y, self.fixed_to_map.into(), 100, 0, 1];
        let parameters = [
            &first[..],
            &self.tone,
            &self.effect,
            // Zoom and transparency are no variables, nor is the ID
            &[0; 8],
            &self.sheet,
            &[self.layer, 0, self.flags],
        ];
        show(name, &parameters.concat())
    }
}

pub(super) const ENGLISH_2003: &[&str] = &["--engine", "rpg2k3e"];

/// Animated and fixed frames of a sheet, and frames that do not exist
#[test]
fn sheets() {
    let sheet = |id: i32, sheet, effect| Picture2003E {
        id,
        position: [id % 4 * 70 + 40, id / 4 * 70 + 40],
        sheet,
        effect,
        ..Default::default()
    };
    let mut commands: Vec<_> = [
        ([4, 3, 0, 1, 0], [0, 0]),
        ([4, 3, 0, 7, 0], [0, 0]),
        ([4, 3, 2, 3, 0], [0, 0]),
        ([4, 3, 2, 2, 1], [0, 0]),
        ([3, 4, 2, 1, 0], [1, 5]),
        ([5, 7, 2, 4, 0], [2, 5]),
        ([1, 6, 2, 2, 0], [0, 0]),
        // There is no such frame
        ([4, 3, 0, 13, 0], [0, 0]),
        ([4, 3, 0, 0, 0], [0, 0]),
        // More frames than pixels
        ([200, 100, 2, 1, 0], [0, 0]),
    ]
    .into_iter()
    .zip(1..)
    .map(|((frames, effect), id)| sheet(id, frames, effect).show("sheet"))
    .collect();
    // One frame, then the same picture again with another one
    commands.push(wait(6));
    commands.push(sheet(1, [4, 3, 0, 12, 0], [0, 0]).show("sheet"));
    commands.push(sheet(2, [1, 1, 0, 1, 0], [0, 0]).show("sheet"));
    // Without a name the image stays, with the frames of the new picture
    commands.push(sheet(3, [2, 2, 2, 5, 0], [0, 0]).show(""));
    commands.push(wait(6));
    let files = picture_files();
    let database = database_of(2003);
    play_with("sheets", &database, commands, 110, files, ENGLISH_2003);
}

/// An event can have the commands of 1.12 for itself. Its pictures are sheets then, also when they
/// are drawn after it, but not where another one was shown before.
#[test]
fn sheets_of_one_event() {
    let sheet = |id: i32, sheet| {
        let picture = Picture2003E {
            id,
            position: [id * 60, 100],
            sheet,
            ..Default::default()
        };
        picture.show("sheet")
    };
    let flag = |value| {
        let code = EventCommand::EASYRPG_SET_INTERPRETER_FLAG;
        text_command(code, 0, "rpg2k3-cmds", &[0, value])
    };
    let commands = vec![
        sheet(1, [4, 3, 0, 7, 0]),
        flag(1),
        sheet(1, [4, 3, 0, 7, 0]),
        sheet(2, [4, 3, 0, 7, 0]),
        sheet(3, [4, 3, 2, 3, 0]),
        wait(6),
        flag(0),
        sheet(2, [4, 3, 0, 6, 0]),
        sheet(4, [4, 3, 0, 7, 0]),
        wait(6),
    ];
    let files = picture_files();
    let options = &["--patch-easyrpg"];
    for ldb_id in [2000, 2003] {
        let name = format!("sheets-of-one-event-{ldb_id}");
        let database = database_of(ldb_id);
        play_with(
            &name,
            &database,
            commands.clone(),
            110,
            files.clone(),
            options,
        );
    }
}

/// Pictures between the layers of the map, and what they take over from the screen
#[test]
fn layers_and_flags() {
    let mut commands = Vec::new();
    // All overlap. The last ones are the lowest
    for (id, layer) in (1..).zip((0..=11).rev()) {
        let picture = Picture2003E {
            id,
            position: [60 + id * 15, 50 + id * 10],
            layer,
            flags: [1, 1 | 16, 1 | 32, 1 | 64, 1 | 16 | 32 | 64][id as usize % 5],
            tone: [100 + id * 5, 100, 100 - id * 6, 100 + id * 8],
            ..Default::default()
        };
        commands.push(picture.show(if id % 2 == 0 { "small" } else { "sheet" }));
    }
    commands.extend([
        command(EventCommand::WEATHER_EFFECTS, &[1, 2]),
        command(TINT, &[60, 160, 100, 150, 10, 0]),
        command(SHAKE, &[6, 6, 20, 0]),
        wait(4),
        command(FLASH, &[31, 20, 5, 25, 8, 0]),
        wait(12),
        command(TINT, &[200, 100, 200, 100, 0, 0]),
        wait(3),
    ]);
    let files = picture_files();
    let database = database_of(2003);
    play_with("layers", &database, commands, 150, files, ENGLISH_2003);
}

/// Pictures that belong to the map, on screens of several sizes and a map that is too small
/// for them.
#[test]
fn fixed_to_the_map() {
    let picture = |id, position, fixed_to_map| Picture2003E {
        id,
        position,
        fixed_to_map,
        ..Default::default()
    };
    let pan = EventCommand::PAN_SCREEN;
    let commands = vec![
        picture(1, [100, 80], true).show("large"),
        picture(2, [100, 80], true).show("small"),
        picture(3, [160, 120], false).show("small"),
        command(pan, &[2, 1, 4, 5, 0]),
        command(pan, &[2, 2, 3, 4, 0]),
        wait(3),
        command(SHAKE, &[7, 4, 8, 0]),
        // Not beyond the map
        command(FLASH, &[31, 25, 0, 31, 6, 0]),
        wait(9),
    ];
    for (width, height, fake) in [(320, 240, 0), (416, 240, 0), (416, 240, 1)] {
        let ini = format!("[RPG_RT]\nWinW={width}\nWinH={height}\n[EasyRPG]\nEncoding=1252\n");
        let mut files = picture_files();
        files.push(("RPG_RT.ini", ini.into_bytes()));
        let fake = format!("[Game]\nFakeResolution={fake}\n");
        files.push(("EasyRPG.ini", fake.into_bytes()));
        let (name, database) = (format!("fixed-{width}"), database_of(2003));
        play_with(&name, &database, commands.clone(), 110, files, ENGLISH_2003);
    }
}

const HIDE_SCREEN: i32 = EventCommand::ERASE_SCREEN;
const SHOW_SCREEN: i32 = EventCommand::SHOW_SCREEN;

/// A new picture for the screen, different for each number
fn scenery(number: i32) -> Vec<EventCommand> {
    let show = |id, name, x: i32, y: i32, tone: [i32; 4]| {
        let first = [id, 0, x, y, 0, 100, 0, 1];
        show(name, &[&first[..], &tone, &[0, 0]].concat())
    };
    let red = 50 + number % 7 * 25;
    vec![
        show(1, "large", 200 - number, 100 + number, [100, red, 100, 100]),
        show(2, "small", number * 14 + 20, 150 - number * 4, [100; 4]),
    ]
}

/// Hides and shows the screen with each of the pairs, after the first commands.
fn play_transitions(
    name: &str,
    first: Vec<EventCommand>,
    pairs: impl IntoIterator<Item = (i32, i32)>,
    [width, height]: [i32; 2],
    [party_x, party_y]: [i32; 2],
) {
    let mut commands = first;
    commands.extend(scenery(0));
    commands.push(wait(0));
    for (number, (hide, show)) in (1..).zip(pairs) {
        commands.push(command(HIDE_SCREEN, &[hide]));
        commands.extend(scenery(number));
        commands.push(command(SHOW_SCREEN, &[show]));
        commands.push(wait(0));
    }
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let script = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands);
    let ini = format!("[RPG_RT]\nWinW={width}\nWinH={height}\n[EasyRPG]\nEncoding=1252\n");
    let mut files = picture_files();
    files.push(("RPG_RT.ini", ini.into_bytes()));
    let mut tree = tree();
    (tree.start.party_x, tree.start.party_y) = (party_x, party_y);
    let game = compare_with_original(&Case {
        pixels: Some(1),
        frames: 60,
        files,
        tree,
        ..Case::new(name, &database(), vec![map_of_size(40, 25, vec![script])])
    });
    let is_over = !game.map.events[0].data.base.active;
    assert!(is_over, "{name}: too few frames");
}

/// Each kind of transition in the game, with all its frames
#[test]
fn transitions_first_half() {
    play_transitions(
        "transitions-1",
        vec![],
        (0..10).map(|kind| (kind, kind)),
        [320, 240],
        [10, 7],
    );
}

#[test]
fn transitions_second_half() {
    play_transitions(
        "transitions-2",
        vec![],
        (10..20).map(|kind| (kind, kind)),
        [320, 240],
        [10, 7],
    );
}

/// Where the lengths cannot be divided
#[test]
fn transitions_of_an_odd_size() {
    let kinds = [1, 2, 3, 4, 5, 6, 7, 8, 9, 11];
    play_transitions(
        "odd-transitions-1",
        vec![],
        kinds.map(|kind| (kind, kind)),
        [427, 243],
        [5, 5],
    );
    let kinds = [13, 14, 15, 16, 17, 18];
    play_transitions(
        "odd-transitions-2",
        vec![],
        kinds.map(|kind| (kind, kind)),
        [427, 243],
        [5, 5],
    );
}

/// The zoom goes to the player, but not beyond the edges of the screen.
#[test]
fn zoom_to_the_player() {
    let pan = |direction| command(EventCommand::PAN_SCREEN, &[2, direction, 15, 6, 1]);
    for (name, direction, x, y) in [("zoom-right", 1, 0, 9), ("zoom-down", 2, 20, 0)] {
        play_transitions(name, vec![pan(direction)], [(16, 16)], [320, 240], [x, y]);
    }
    for (x, y) in [(0, 0), (39, 24), (3, 20), (37, 2)] {
        play_transitions(&format!("zoom-{x}"), vec![], [(16, 16)], [320, 240], [x, y]);
    }
}

/// The counter of pictures is on the picture with which a transition begins, in the font of the
/// game. It gets a new font when it counts again.
#[test]
fn counter_and_transitions() {
    for font_id in [0, 1] {
        let mut database = database();
        database.system.font_id = font_id;
        let mut commands = vec![wait(10)];
        for (number, kind) in (1..).zip([0, 1, 4, 11]) {
            commands.push(command(HIDE_SCREEN, &[kind]));
            commands.extend(scenery(number));
            commands.push(command(SHOW_SCREEN, &[kind]));
            commands.push(wait(0));
        }
        let change = EventCommand::CHANGE_SYSTEM_GRAPHICS;
        commands.push(text_command(change, 0, "system", &[0, 1 - font_id]));
        commands.push(wait(15));
        commands.push(command(EventCommand::ERASE_EVENT, &[]));
        let script = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands);
        let name = format!("counter-{font_id}");
        let game = compare_with_original(&Case {
            pixels: Some(1),
            frames: 200,
            files: picture_files(),
            options: &["--show-fps"],
            ..Case::new(&name, &database, vec![map_with(vec![script])])
        });
        assert!(!game.map.events[0].data.base.active, "too few frames");
    }
}

/// Showing a screen that is there, hiding it twice, no transition at all, and the one that is
/// set for teleports
#[test]
fn unusual_transitions() {
    let mut commands = scenery(0);
    let mut number = 0;
    for (code, kind) in [
        (SHOW_SCREEN, 9),
        (SHOW_SCREEN, 1),
        (HIDE_SCREEN, 17),
        (HIDE_SCREEN, 5),
        (HIDE_SCREEN, 20),
        (SHOW_SCREEN, 20),
        (SHOW_SCREEN, 4),
        (HIDE_SCREEN, 20),
        (SHOW_SCREEN, 20),
        (HIDE_SCREEN, -1),
        (SHOW_SCREEN, -1),
        (HIDE_SCREEN, 99),
        (HIDE_SCREEN, 19),
        (SHOW_SCREEN, 18),
    ] {
        number += 1;
        commands.extend(scenery(number));
        commands.push(command(code, &[kind]));
        if number % 3 != 0 {
            commands.push(wait(0));
        }
    }
    let change = EventCommand::CHANGE_SCREEN_TRANSITIONS;
    commands.extend([
        command(change, &[0, 7]),
        command(change, &[1, 12]),
        command(EventCommand::TELEPORT, &[2, 3, 3]),
    ]);
    let script = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands);
    let maps = vec![map_with(vec![script]), map_with(vec![])];
    let game = compare_with_original(&Case {
        pixels: Some(1),
        frames: 60,
        files: picture_files(),
        ..Case::new("unusual-transitions", &database(), maps)
    });
    assert_eq!(game.map_id(), 2);
}

const WEATHER: i32 = EventCommand::WEATHER_EFFECTS;
const RAIN: i32 = 1;
const SNOW: i32 = 2;
const FOG: i32 = 3;
const SANDSTORM: i32 = 4;

/// All kinds with all strengths, while the map moves, the screen shakes and its tone changes
#[test]
fn weather() {
    let pan = EventCommand::PAN_SCREEN;
    // In RPG Maker 2003 1.12 a picture can be behind the weather
    let behind = Picture2003E {
        layer: SavePicture::MAP_LAYER_EVENTS_ABOVE,
        ..Default::default()
    };
    let mut commands = vec![behind.show("wall"), command(pan, &[2, 1, 20, 2, 0])];
    for kind in [RAIN, SNOW, FOG, SANDSTORM] {
        for strength in 0..3 {
            commands.push(command(WEATHER, &[kind, strength]));
            commands.push(wait(kind));
        }
        commands.push(command(TINT, &[150, 60, 100, 40 * kind, 2, 0]));
        commands.push(command(SHAKE, &[4, 6, 4, 0]));
        commands.push(wait(3));
        if kind == RAIN {
            commands.push(command(pan, &[2, 2, 18, 4, 0]));
        }
        if kind == SNOW {
            commands.push(command(TINT, &[100, 100, 100, 100, 5, 0]));
        }
    }
    commands.extend([
        command(WEATHER, &[RAIN, 1]),
        wait(2),
        command(WEATHER, &[0, 0]),
        wait(1),
        // Strengths that the editor does not have
        command(WEATHER, &[FOG, 3]),
        wait(1),
        command(WEATHER, &[FOG, -1]),
        wait(1),
        command(WEATHER, &[SNOW, 40]),
        wait(1),
        command(WEATHER, &[RAIN, -3]),
        wait(1),
        command(WEATHER, &[SANDSTORM, 9]),
        wait(1),
    ]);
    let (database, files) = (database_of(2003), picture_files());
    play_with("weather", &database, commands, 330, files, ENGLISH_2003);
}

/// Fog and sand take their random numbers when they are drawn for the first time, also into the
/// picture of a transition, and again on each new start.
#[test]
fn weather_and_transitions() {
    let commands = vec![
        command(HIDE_SCREEN, &[0]),
        command(WEATHER, &[SANDSTORM, 2]),
        wait(3),
        command(SHOW_SCREEN, &[1]),
        wait(5),
        command(WEATHER, &[FOG, 1]),
        command(HIDE_SCREEN, &[2]),
        command(EventCommand::TELEPORT, &[2, 3, 3]),
    ];
    let script = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands);
    let maps = vec![map_with(vec![script]), map_of_size(30, 30, vec![])];
    let ini = "[RPG_RT]\nWinW=400\nWinH=300\n[EasyRPG]\nEncoding=1252\n";
    let game = compare_with_original(&Case {
        pixels: Some(1),
        frames: 150,
        files: vec![("RPG_RT.ini", ini.into())],
        ..Case::new("weather-transitions", &database(), maps)
    });
    assert_eq!(game.map_id(), 2);
}

/// The logo is larger than the game, and what the game does not cover stays until the title
/// is there.
#[test]
fn from_the_logo_to_a_small_game() {
    let ini = "[RPG_RT]\nWinW=240\nWinH=208\n[EasyRPG]\nEncoding=1252\n";
    compare_with_original(&Case {
        pixels: Some(0),
        frames: 90,
        title: true,
        files: vec![("RPG_RT.ini", ini.into())],
        ..Case::new("small-game", &database(), vec![map_with(vec![])])
    });
}

pub(super) fn cell(cell_id: i32, x: i32, y: i32) -> AnimationCellData {
    AnimationCellData {
        cell_id,
        x,
        y,
        ..Default::default()
    }
}

/// Six frames with several cells: zoom, tone, transparency, gaps, and flashes
pub(super) fn animation(id: i32, name: &str) -> Animation {
    let tinted = |tone: [i32; 4], cell| AnimationCellData {
        tone_red: tone[0],
        tone_green: tone[1],
        tone_blue: tone[2],
        tone_gray: tone[3],
        ..cell
    };
    let zoomed = |zoom, transparency, cell| AnimationCellData {
        zoom,
        transparency,
        ..cell
    };
    let deleted = |cell| AnimationCellData { valid: 0, ..cell };
    let frames = [
        vec![cell(0, 0, 0)],
        vec![
            cell(6, -30, 10),
            deleted(cell(1, 0, 0)),
            zoomed(50, 30, cell(12, 25, -20)),
        ],
        vec![],
        vec![
            tinted([200, 50, 0, 100], cell(18, 5, 5)),
            zoomed(170, 60, tinted([200, 50, 0, 100], cell(4, -60, 5))),
            zoomed(230, 0, tinted([0, 100, 130, 0], cell(9, 40, 40))),
        ],
        vec![
            zoomed(0, 0, cell(3, 0, 0)),
            zoomed(100, 100, cell(3, 0, 0)),
            // Not in the image
            cell(24, 0, 0),
            cell(40, 0, 0),
            cell(-1, 0, 0),
        ],
        vec![cell(24, 0, 0), cell(23, 60, 0), cell(20, -60, 0)],
    ];
    let timing = |frame, scope, color: [i32; 3], power| AnimationTiming {
        frame,
        flash_scope: scope,
        flash_red: color[0],
        flash_green: color[1],
        flash_blue: color[2],
        flash_power: power,
        ..Default::default()
    };
    Animation {
        id,
        animation_name: name.into(),
        frames: (1..)
            .zip(frames)
            .map(|(id, cells)| AnimationFrame { id, cells })
            .collect(),
        timings: vec![
            timing(1, AnimationTiming::FLASH_SCOPE_TARGET, [31, 0, 5], 31),
            timing(3, AnimationTiming::FLASH_SCOPE_SCREEN, [10, 31, 5], 25),
        ],
        ..Default::default()
    }
}

/// On the player, on events, on the screen and over the whole map
#[test]
fn battle_animations() {
    let mut animations: Vec<_> = (1..=6).map(|id| animation(id, "cells")).collect();
    animations[1].position = Animation::POSITION_UP;
    animations[2].position = Animation::POSITION_DOWN;
    animations[3].scope = Animation::SCOPE_SCREEN;
    animations[4].large = true;
    animations[4].animation_name = "large".into();
    // Only flashes
    animations[5].animation_name = String::new();
    let show = |id, target, waits: bool, global: bool| {
        let parameters = [id, target, waits.into(), global.into()];
        command(EventCommand::SHOW_BATTLE_ANIMATION, &parameters)
    };
    let picture = [1, 0, 160, 120, 0, 100, 60, 1, 100, 100, 100, 100, 0, 0];
    let (player, this) = (10001, 10005);
    let jump = [
        MoveCommand::BEGIN_JUMP,
        MoveCommand::MOVE_RIGHT,
        MoveCommand::MOVE_RIGHT,
        MoveCommand::END_JUMP,
        MoveCommand::MOVE_DOWN,
    ];
    let commands = vec![
        text_command(SHOW, 0, "wall", &picture),
        show(1, player, true, false),
        show(2, 2, true, false),
        show(3, 2, true, false),
        show(4, this, true, false),
        show(5, this, true, false),
        show(1, player, true, true),
        show(5, player, true, true),
        show(6, player, true, false),
        // It moves with the map and its target, but does not jump
        command(EventCommand::PAN_SCREEN, &[2, 1, 5, 5, 0]),
        command(EventCommand::PAN_SCREEN, &[2, 2, 3, 4, 0]),
        command(
            EventCommand::MOVE_EVENT,
            &[&[2, 5, 0, 1], &jump[..]].concat(),
        ),
        show(1, 2, true, false),
        show(1, 2, true, true),
        // The next one takes its place, a tone and a flash of the screen
        show(5, 2, false, false),
        command(TINT, &[50, 100, 150, 50, 3, 0]),
        wait(0),
        show(2, 2, false, false),
        wait(0),
        command(FLASH, &[31, 31, 0, 31, 3, 0]),
        wait(0),
        // Transitions show the frame where it stays
        show(3, 2, false, true),
        command(HIDE_SCREEN, &[0]),
        command(SHOW_SCREEN, &[0]),
        show(3, 2, false, true),
        command(EventCommand::TELEPORT, &[2, 3, 3]),
    ];
    let files = vec![
        ("Picture/wall.png", wallpaper(320, 240).png()),
        ("Battle/cells.png", pattern(480, 480).png()),
        ("Battle2/large.png", pattern(640, 640).png()),
    ];
    let mut database = database();
    database.animations = animations;
    let events = vec![
        event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands),
        event(2, 12, 9, EventPage::TRIGGER_ACTION, vec![]),
    ];
    let maps = vec![map_of_size(30, 25, events), map_with(vec![])];
    let game = compare_with_original(&Case {
        pixels: Some(2),
        frames: 220,
        files,
        ..Case::new("battle-animations", &database, maps)
    });
    assert_eq!(game.map_id(), 2);
}

/// The map is in the middle of the screen, and so are its characters. In the picture that fades out
/// for the menu the animation is not at its target.
#[test]
fn battle_animations_on_a_small_map() {
    let mut database = database();
    database.animations = vec![animation(1, "cells")];
    let show = |waits, global| {
        let parameters = [1, 10005, waits, global];
        command(EventCommand::SHOW_BATTLE_ANIMATION, &parameters)
    };
    let commands = vec![
        show(1, 0),
        show(1, 1),
        show(0, 0),
        wait(0),
        command(EventCommand::OPEN_MAIN_MENU, &[]),
    ];
    let script = event(1, 4, 5, EventPage::TRIGGER_PARALLEL, commands);
    let game = compare_with_original(&Case {
        pixels: Some(2),
        frames: 60,
        files: vec![
            ("Battle/cells.png", pattern(480, 480).png()),
            ("RPG_RT.ini", b"[RPG_RT]\nWinW=416\nWinH=304\n".into()),
            ("EasyRPG.ini", b"[Game]\nFakeResolution=1\n".into()),
        ],
        ..Case::new("small-animation", &database, vec![map_with(vec![script])])
    });
    assert_eq!(game.scenes.shown, SceneKind::Menu);
}
