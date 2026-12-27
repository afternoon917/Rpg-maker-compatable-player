//! Pictures of the Maniac patch: texts, changed pixels, information, other IDs and files.

use super::drawing_windows::noise;
use super::*;
use crate::engine::game::Game;
use crate::engine::scene_battle;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::png;
use crate::lcf::BattleCommands;
use crate::text::Encoding;

const SHOW: i32 = EventCommand::SHOW_PICTURE;
const MOVE: i32 = EventCommand::MOVE_PICTURE;
const ERASE: i32 = EventCommand::ERASE_PICTURE;
const SHOW_STRING: i32 = EventCommand::MANIAC_SHOW_STRING_PICTURE;
const GET_INFO: i32 = EventCommand::MANIAC_GET_PICTURE_INFO;
const CHANGE_ID: i32 = EventCommand::MANIAC_CHANGE_PICTURE_ID;
const EDIT: i32 = EventCommand::MANIAC_EDIT_PICTURE;
const WRITE: i32 = EventCommand::MANIAC_WRITE_PICTURE;

const MANIAC: &[&str] = &["--engine", "rpg2k3e", "--patch-maniac"];

/// Half of its pixels are a little transparent.
fn translucent(width: i32, height: i32) -> Vec<u8> {
    let mut bitmap = Bitmap::new(width, height, true).unwrap();
    for (at, pixel) in (0_u32..).zip(bitmap.pixels_mut()) {
        let hash = at.wrapping_mul(2_654_435_761) >> 5;
        let alpha = if at % 7 < 3 { hash >> 8 & 0xFF } else { 0xFF };
        *pixel = alpha << 24 | hash & 0xFF_FFFF;
    }
    png::write_part(&bitmap, &bitmap.rect()).unwrap()
}

fn files<'a>() -> Vec<(&'a str, Vec<u8>)> {
    vec![
        ("System/system.png", noise(160, 80, 1).png()),
        ("System/other.png", noise(160, 80, 5).png()),
        ("Picture/small.png", noise(47, 32, 3).png()),
        ("Picture/sheet.png", noise(96, 60, 4).png()),
        ("Picture/wall.png", noise(320, 240, 9).png()),
        ("Picture/glass.png", translucent(60, 50)),
        ("Picture/p0001.png", noise(20, 20, 8).png()),
        ("Picture/p0002.png", noise(24, 16, 7).png()),
    ]
}

pub(super) fn maniac_database() -> Database {
    let mut database = database_of(2003);
    database.system.system_name = "system".into();
    database.system.easyrpg_max_savefiles = 0;
    let actor = |id: i32| lcf::Actor {
        id,
        name: format!("Actor {id}"),
        ..Default::default()
    };
    database.actors = (1..=3).map(actor).collect();
    database
}

pub(super) fn case<'a>(
    name: &'a str,
    database: &'a Database,
    mut commands: Vec<EventCommand>,
) -> Case<'a> {
    commands.push(command(EventCommand::ERASE_EVENT, &[]));
    let script = event(1, 0, 0, EventPage::TRIGGER_PARALLEL, commands);
    Case {
        pixels: Some(2),
        frames: 400,
        files: files(),
        options: MANIAC,
        ..Case::new(name, database, vec![map_of_size(30, 25, vec![script])])
    }
}

/// Plays it to the last command.
pub(super) fn play(case: &Case) -> Game {
    let game = compare_with_original(case);
    let is_over = !game.map.events[0].data.base.active;
    assert!(is_over, "{}: too few frames", case.name);
    game
}

/// The parameters of a text picture in the middle of the screen, 24 of them
pub(super) struct TextPicture {
    parameters: [i32; 24],
    text: String,
    system: String,
    pub font: String,
}

impl TextPicture {
    pub fn new(id: i32, text: &str) -> Self {
        let mut parameters = [0; 24];
        parameters[..6].copy_from_slice(&[1 << 24, id, 20, 20, 100, 0]);
        parameters[6..10].fill(100);
        // Layers, size of the font and what an erased map does
        parameters[15..18].copy_from_slice(&[7, 0, 0x61]);
        parameters[14] = 4 << 16;
        parameters[20] = 12;
        parameters[23] = 100;
        Self {
            parameters,
            text: format!("\u{1}{text}"),
            system: "\u{1}".into(),
            font: "\u{1}".into(),
        }
    }

    pub fn at(self, x: i32, y: i32) -> Self {
        self.with(2, x).with(3, y)
    }

    pub fn with(mut self, index: usize, value: i32) -> Self {
        self.parameters[index] = value;
        self
    }

    pub fn show(self) -> EventCommand {
        let text = [self.text, self.system, self.font].concat();
        text_command(SHOW_STRING, 0, &text, &self.parameters)
    }
}

/// What a text picture can look like
#[test]
fn text_pictures() {
    let long = "A \\C[3]long\\C[0] line\nsecond \\v[2]\n\nfourth";
    let commands = vec![
        set_variable(1, 150),
        set_variable(2, 40),
        set_variable(3, 5),
        TextPicture::new(1, "Text").show(),
        // The first request for a file lets the event wait
        TextPicture::new(2, long).at(100, 10).show(),
        TextPicture::new(3, "$A$b$[3,2]\\\\ \\N[2] \\q\\C[10]z")
            .at(10, 60)
            .show(),
        // Not stretched, stretched, tiled
        TextPicture::new(4, "one").at(10, 90).with(13, 0x100).show(),
        TextPicture::new(5, "two").at(50, 90).with(13, 0x200).show(),
        TextPicture::new(6, "3")
            .at(90, 90)
            .with(13, 0x100 | 1)
            .with(14, 1)
            .show(),
        wait(1),
        // Without the frame, gradient, shadow and margin
        TextPicture::new(7, long)
            .at(130, 90)
            .with(13, 1 << 12)
            .show(),
        TextPicture::new(8, "Gradient")
            .at(10, 130)
            .with(13, 1 << 13)
            .show(),
        TextPicture::new(9, "Shadow")
            .at(100, 130)
            .with(13, 1 << 14)
            .show(),
        TextPicture::new(10, "Margin")
            .at(200, 130)
            .with(13, 1 << 16)
            .show(),
        TextPicture::new(11, "Bold")
            .at(260, 130)
            .with(13, 1 << 15)
            .show(),
        wait(1),
        // Spaces between letters and lines, sizes
        TextPicture::new(12, long)
            .at(10, 170)
            .with(14, 3 << 8 | 9 << 16)
            .show(),
        TextPicture::new(13, long).at(160, 170).with(20, 20).show(),
        TextPicture::new(14, long)
            .at(200, 10)
            .with(18, 100)
            .with(19, 40)
            .show(),
        TextPicture::new(15, long)
            .at(250, 180)
            .with(18, 3)
            .with(19, 2)
            .show(),
        TextPicture::new(16, long).at(250, 200).with(19, 30).show(),
        // Position and transparency are variables, zoom and tone
        TextPicture::new(17, "Var")
            .with(0, 0x01_00_10_10)
            .at(1, 2)
            .with(5, 3)
            .show(),
        TextPicture::new(18, "Zoom")
            .at(160, 120)
            .with(0, 0)
            .with(4, 250)
            .with(5, 30)
            .show(),
        TextPicture::new(19, "Tone")
            .at(200, 60)
            .with(6, 0)
            .with(9, 0)
            .with(12, 48)
            .show(),
        wait(2),
        TextPicture {
            system: "\u{1}other".into(),
            font: "\u{1}missing".into(),
            ..TextPicture::new(20, "other").at(5, 5).with(13, 1 << 15)
        }
        .show(),
        wait(3),
        command(ERASE, &[2]),
        TextPicture::new(1, "again")
            .at(0, 200)
            .with(11, 5)
            .with(10, 1)
            .show(),
        wait(5),
    ];
    let database = maniac_database();
    play(&case("text_pictures", &database, commands));
}

/// A picture of the Maniac patch with 32 parameters
fn picture(id: i32, name: &str, x: i32, y: i32) -> EventCommand {
    let mut parameters = [0; 32];
    parameters[..8].copy_from_slice(&[id, 0, x, y, 0, 100, 0, 1]);
    parameters[8..12].fill(100);
    parameters[27..30].copy_from_slice(&[7, 0, 0x61]);
    parameters[31] = 100;
    text_command(SHOW, 0, name, &parameters)
}

/// The same with other parameters: index and value
fn with(mut command: EventCommand, changes: &[(usize, i32)]) -> EventCommand {
    for (index, value) in changes {
        command.parameters[*index] = *value;
    }
    command
}

/// Puts an area of a picture into variables.
fn get_pixels(id: i32, area: [i32; 4], first_variable: i32, flags: i32) -> EventCommand {
    let [x, y, width, height] = area;
    let parameters = [0, 3, flags, id, x, y, width, height, first_variable];
    command(GET_INFO, &parameters)
}

/// Draws variables on an area of a picture.
fn edit(id: i32, area: [i32; 4], first_variable: i32, flags: i32) -> EventCommand {
    let [x, y, width, height] = area;
    let parameters = [0, id, x, y, width, height, first_variable, flags];
    command(EDIT, &parameters)
}

/// `target` 0 is the screen.
fn write(target: i32, id: i32, flags: i32, name: &str) -> EventCommand {
    text_command(WRITE, 0, name, &[0, target, id, 0, flags])
}

/// Position and size of pictures in variables, and what they are for pictures that are not
/// there
#[test]
fn information() {
    let info = |id, kind, origin, first: i32| {
        let variables = [first, first + 1, first + 2, first + 3];
        let parameters = [&[0, kind, origin, id][..], &variables].concat();
        command(GET_INFO, &parameters)
    };
    let sheet = &[(22, 3), (23, 2), (24, 0), (25, 5)];
    let mut commands = vec![
        set_variable(1, 2),
        with(
            picture(1, "small", 101, 67),
            &[(5, 133), (20, 0x20), (31, 71)],
        ),
        with(picture(2, "sheet", 200, 100), sheet),
        TextPicture::new(3, "Text").at(50, 60).show(),
        with(picture(4, "", 5, 5), &[]),
    ];
    for id in [1, 2, 3, 4, 9, 0] {
        for kind in [0, 1, 2, 4] {
            for origin in 0..4 {
                commands.push(info(id, kind, origin, 10));
                commands.push(command(
                    EventCommand::CONTROL_VARS,
                    &[0, 20, 40, 1, 1, 10, 0],
                ));
            }
        }
    }
    commands.push(wait(1));
    // Moving: where it is and where it goes
    let mut move_ = [0; 19];
    move_[..7].copy_from_slice(&[1, 0, 33, 210, 0, 50, 0]);
    move_[8..12].fill(100);
    move_[14] = 10;
    move_[18] = 300;
    commands.push(command(MOVE, &move_));
    for step in 0..6 {
        commands.push(wait(2));
        for kind in 0..3 {
            commands.push(info(1, kind, 2, 50 + step * 12 + kind * 4));
        }
    }
    let database = maniac_database();
    let game = play(&case("picture_info", &database, commands));
    assert_ne!(game.variables.get(50), 0);
}

/// Pixels go from pictures into variables and back into others.
#[test]
fn pixels() {
    let sheet = &[(22, 3), (23, 2), (24, 0), (25, 5)];
    let commands = vec![
        picture(1, "small", 40, 30),
        picture(2, "glass", 100, 40),
        with(picture(3, "sheet", 200, 60), sheet),
        TextPicture::new(4, "Text \\C[4]picture")
            .at(10, 100)
            .with(14, 1)
            .show(),
        with(picture(5, "wall", 160, 120), &[(8, 30), (9, 180), (11, 0)]),
        with(picture(6, "glass", 60, 180), &[(14, 0x10 << 8), (8, 0)]),
        wait(1),
        get_pixels(1, [0, 0, 47, 32], 1, 0),
        get_pixels(1, [-3, -4, 60, 50], 2001, 2),
        get_pixels(2, [10, 10, 30, 30], 6001, 0),
        get_pixels(3, [0, 0, 32, 30], 8001, 0),
        get_pixels(3, [20, 10, 32, 30], 9001, 1),
        get_pixels(4, [0, 0, 90, 33], 10001, 0),
        get_pixels(5, [100, 100, 40, 40], 14001, 1),
        get_pixels(6, [0, 0, 60, 50], 16001, 1),
        wait(1),
        // All ways to draw them, also over an edge
        picture(7, "wall", 160, 120),
        edit(7, [0, 0, 47, 32], 1, 0),
        edit(7, [50, 0, 47, 32], 1, 1),
        edit(7, [100, 0, 47, 32], 1, 2),
        // Not with 0: the original clears memory outside of the image then
        edit(7, [150, -10, 60, 50], 2001, 1),
        edit(7, [-20, 80, 60, 50], 2001, 2),
        edit(7, [290, 30, 60, 50], 2001, 0),
        edit(7, [10, 50, 30, 30], 6001, 0),
        edit(7, [50, 50, 30, 30], 6001, 1),
        edit(7, [90, 50, 30, 30], 6001, 2),
        edit(7, [130, 60, 32, 30], 8001, 2),
        edit(7, [170, 60, 32, 30], 9001, 2),
        wait(1),
        edit(7, [10, 100, 90, 33], 10001, 2),
        edit(7, [110, 100, 90, 33], 10001, 0),
        edit(7, [200, 100, 40, 40], 14001, 2),
        edit(7, [200, 150, 60, 50], 16001, 0),
        edit(7, [0, 230, 60, 50], 16001, 2),
        wait(1),
        // The image of the file stays as it was
        picture(8, "wall", 200, 200),
        // One frame of a sheet and a text become canvases
        edit(3, [5, 5, 60, 40], 1, 2),
        edit(4, [5, 5, 40, 20], 1, 0),
        edit(6, [30, 5, 40, 20], 1, 1),
        wait(1),
        get_pixels(4, [0, 0, 90, 33], 10001, 1),
        edit(4, [2, 2, 80, 20], 10001, 1),
        get_pixels(6, [0, 0, 60, 50], 20001, 1),
        wait(2),
        // Nothing to do
        edit(9, [0, 0, 10, 10], 1, 0),
        edit(0, [0, 0, 10, 10], 1, 0),
        edit(7, [400, 0, 10, 10], 1, 0),
        edit(7, [0, 0, -10, 10], 1, 0),
        get_pixels(7, [0, 240, 10, 10], 1, 0),
        command(ERASE, &[7]),
        wait(2),
    ];
    let database = maniac_database();
    play(&case("pixels", &database, commands));
}

/// Pictures move to other numbers with all they have.
#[test]
fn other_ids() {
    let change = |operation, from, size, to| command(CHANGE_ID, &[operation, 0, from, size, to, 0]);
    let mut commands = vec![
        set_variable(1, 6),
        set_variable(2, 2),
        picture(1, "small", 60, 40),
        with(picture(2, "glass", 80, 50), &[(12, 1), (13, 6)]),
        TextPicture::new(3, "Three").at(60, 60).show(),
        TextPicture::new(4, "Four").at(70, 66).show(),
        with(
            picture(5, "sheet", 100, 60),
            &[(22, 3), (23, 2), (24, 2), (25, 4)],
        ),
        with(picture(8, "small", 90, 70), &[(27, 3)]),
        wait(1),
        change(0, 1, 1, 7),
        wait(1),
        change(1, 3, 2, 7),
        wait(1),
        change(2, 2, 4, 1),
        wait(1),
        change(2, 3, 5, -2),
        wait(1),
        change(1, 3, 1, 8),
        change(1, 1, 3, 1),
        wait(1),
        command(CHANGE_ID, &[0, 0x111, 1, 2, 2, 0]),
        wait(1),
        // Into nothing and back
        change(0, 6, 1, 0),
        change(0, -1, 3, 5),
        change(1, 0, 2, 4),
        change(1, 5, 2, 0),
        change(2, 1, 3, 2),
        change(3, 1, 3, 2),
        change(0, 1, 0, 2),
        change(0, 1, -5, 2),
        wait(1),
    ];
    // A text that is shown again where another one was
    commands.extend([
        TextPicture::new(4, "New").at(120, 120).show(),
        TextPicture::new(12, "Twelve").at(140, 130).show(),
        change(1, 4, 1, 12),
        edit(4, [3, 3, 9, 9], 1, 0),
        change(0, 4, 1, 13),
        command(ERASE, &[12]),
        change(0, 13, 1, 12),
        wait(3),
    ]);
    let database = maniac_database();
    play(&case("other_ids", &database, commands));
}

/// Images are written into files and shown again.
#[test]
fn written_files() {
    let sheet = &[(22, 3), (23, 2), (24, 0), (25, 5)];
    let commands = vec![
        picture(1, "small", 40, 30),
        with(picture(2, "glass", 100, 40), &[(8, 0), (14, 0x20 << 8)]),
        with(picture(3, "sheet", 200, 60), sheet),
        TextPicture::new(4, "Text").at(10, 100).with(14, 1).show(),
        TextPicture::new(5, "Text").at(80, 100).show(),
        // Asks for a file that is not there yet
        picture(6, "new", 160, 160),
        picture(7, "small", 200, 160),
        edit(7, [3, 3, 9, 9], 1, 0),
        wait(1),
        write(0, 0, 0, "Picture/screen"),
        write(1, 1, 0, "Picture/NEW.PNG"),
        write(1, 2, 1, "Picture/tone.png"),
        write(1, 2, 2, "Picture/opaque.png"),
        write(1, 3, 0, "Picture/../Picture/./frame"),
        write(1, 4, 0, "Picture/text4"),
        write(1, 5, 3, "Picture/text5"),
        write(1, 7, 0, "Picture/canvas"),
        write(1, 1, 0, "Folder/Below/file"),
        write(1, 9, 0, "Picture/nothing"),
        write(1, 0, 0, "Picture/nothing"),
        write(2, 0, 0, "Picture/nothing"),
        write(1, 1, 0, ""),
        wait(1),
        picture(10, "screen", 160, 120),
        wait(1),
        picture(11, "new", 30, 200),
        picture(12, "tone", 80, 200),
        picture(13, "opaque", 130, 200),
        picture(14, "frame", 180, 200),
        picture(15, "text4", 230, 200),
        picture(16, "text5", 30, 140),
        picture(17, "canvas", 80, 140),
        with(picture(18, "../Folder/Below/file", 130, 140), &[]),
        wait(1),
        // Over a file that was read before
        write(1, 14, 0, "Picture/new.png"),
        picture(19, "new", 200, 20),
        wait(3),
    ];
    let database = maniac_database();
    play(&case("written_files", &database, commands));
}

fn saved_commands() -> Vec<EventCommand> {
    let long = "Value \\V[1]\nsecond \\C[3]line \\T[2]";
    vec![
        set_variable(1, 5),
        // A size that is calculated, with variables that change after that
        TextPicture::new(1, long).at(10, 10).show(),
        TextPicture::new(2, long)
            .at(10, 80)
            .with(14, 1 | 4 << 16)
            .show(),
        TextPicture {
            system: "\u{1}other".into(),
            ..TextPicture::new(3, "\\T[1]").at(150, 10).with(13, 1 << 16)
        }
        .show(),
        set_variable(1, 123_456),
        picture(4, "small", 200, 80),
        with(picture(5, "glass", 60, 180), &[(8, 0), (12, 1), (13, 4)]),
        with(
            picture(6, "sheet", 160, 180),
            &[(22, 3), (23, 2), (24, 0), (25, 5)],
        ),
        get_pixels(1, [0, 0, 70, 30], 1001, 0),
        edit(3, [8, 8, 60, 20], 1001, 0),
        edit(4, [-9, 5, 40, 20], 1001, 1),
        edit(5, [5, 5, 30, 30], 1001, 2),
        edit(6, [5, 5, 30, 20], 1001, 0),
        TextPicture::new(60, "The last one").at(200, 200).show(),
        TextPicture::new(8, "Erased").show(),
        command(ERASE, &[8]),
        wait(80),
    ]
}

/// Texts are drawn again after loading, and changed pictures are in the file.
#[test]
fn saved_pictures() {
    let database = maniac_database();
    let case = case("saved_pictures", &database, saved_commands());
    save_and_go_on(&case, &[70]);
}

/// Strings and numbers for them in text pictures. A new game has no strings without other
/// commands, so they come from a file.
#[test]
fn strings_in_texts() {
    let database = maniac_database();
    let mut case = case("strings_in_texts", &database, saved_commands());
    let file = save_at(&case, &[70]).remove(0);
    let mut save = lcf::Save::read(&file, encoding()).unwrap();
    save.system.maniac_strings = [
        "First \\C[4]one",
        "2nd\nline",
        "other",
        "Broken\r\n$A \\v[1]",
    ]
    .map(String::from)
    .to_vec();
    // The event goes on with other commands after loading
    let with_strings = |id: i32, text: &str, system: &str, font: &str, string: i32| TextPicture {
        text: text.into(),
        system: system.into(),
        font: font.into(),
        ..TextPicture::new(id, "").with(22, string)
    };
    let commands = vec![
        set_variable(1, 4),
        set_variable(2, 1),
        // The text is a string, or one with the number in a variable
        with_strings(11, "\u{2}", "\u{1}", "\u{1}", 1)
            .at(5, 5)
            .show(),
        with_strings(12, "\u{3}", "\u{1}", "\u{1}", 1)
            .at(100, 5)
            .show(),
        // Those of the names are in the text
        with_strings(13, "\u{1}\\t[4] \\T[\\V[2]]", "\u{2}C", "\u{1}", 0)
            .at(5, 60)
            .show(),
        with_strings(14, "\u{1}?", "\u{3}aA", "\u{2}C", 0)
            .at(200, 5)
            .show(),
        with_strings(15, "\u{1}?", "\u{2}c", "\u{1}", 0).show(),
        with_strings(16, "\u{1}?", "\u{1}", "\u{2}", 0).show(),
        with_strings(17, "\u{1}?", "", "\u{1}", 0).show(),
        // The names of files
        with(
            text_command(SHOW, 0, "x", &picture(18, "", 60, 150).parameters),
            &[(17, 0x100), (30, 5)],
        ),
        with(write(1, 11, 0, "x"), &[(0, 0x10), (3, 1)]),
        with(write(1, 11, 0, "x"), &[(0, 0x20), (3, 2)]),
        wait(3),
    ];
    let script = event(2, 0, 0, EventPage::TRIGGER_PARALLEL, commands);
    case.maps[0].events.push(script);
    save.map_info.events.clear();
    case.load = Some(save.write(lcf::Engine::Rm2k3, encoding()).unwrap());
    case.frames = 200;
    let game = compare_with_original(&case);
    assert!(game.pictures.get(14).is_some());
}

/// Images in a saved game that nobody can read
#[test]
fn damaged_canvases() {
    let database = maniac_database();
    let mut case = case("damaged_canvases", &database, saved_commands());
    let file = save_at(&case, &[70]).remove(0);
    let save = lcf::Save::read(&file, encoding()).unwrap();
    let size = |width: u32, height: u32| f64::from_bits(u64::from(width) | u64::from(height) << 32);
    type Damage = fn(&mut Vec<u8>);
    let damages: [(Option<f64>, Damage); 4] = [
        (Some(size(47, 33)), |_| {}),
        (Some(size(32, 47)), |_| {}),
        (None, |bytes| bytes.extend([1, 2, 3])),
        (None, Vec::clear),
    ];
    for (number, (size, damage)) in damages.into_iter().enumerate() {
        let mut save = save.clone();
        let picture = &mut save.pictures[3];
        assert!(!picture.maniac_image_data.is_empty());
        picture.current_bot_trans = size.unwrap_or(picture.current_bot_trans);
        damage(&mut picture.maniac_image_data);
        case.load = Some(save.write(lcf::Engine::Rm2k3, encoding()).unwrap());
        case.frames = 130;
        let name = format!("damaged_canvas_{number}");
        compare_with_original(&Case {
            name: &name,
            ..case.clone()
        });
    }
}

fn encoding() -> Encoding {
    Encoding::for_name("1252").unwrap()
}

/// splitmix64
struct Choice {
    state: u64,
    /// Without the patch there are fewer kinds of values.
    maniac: bool,
    has_texts: bool,
}

impl Choice {
    fn below(&mut self, n: i32) -> i32 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.state ^ (self.state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as i32
    }

    fn between(&mut self, from: i32, to: i32) -> i32 {
        from + self.below(to - from + 1)
    }

    fn chance(&mut self, percent: i32) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len() as i32) as usize]
    }

    /// A value, or a variable with one: its digit in the parameter with the modes, and the
    /// parameter. The variables 1 to 20 have small values, 21 to 40 the numbers of them.
    fn value(&mut self, value: i32) -> (i32, i32) {
        match self.below(12) {
            0 => (1, self.between(1, 20)),
            1 if self.maniac => (2, self.between(21, 40)),
            _ => (0, value),
        }
    }

    fn values<const N: usize>(&mut self, values: [i32; N]) -> (i32, [i32; N]) {
        let mut modes = 0;
        let mut at = 0;
        let values = values.map(|value| {
            let (mode, value) = self.value(value);
            modes |= mode << (4 * at);
            at += 1;
            value
        });
        (modes, values)
    }

    fn tone(&mut self) -> [i32; 4] {
        match self.below(3) {
            0 => std::array::from_fn(|_| self.between(0, 200)),
            _ => [100; 4],
        }
    }

    fn zoom(&mut self) -> i32 {
        match self.below(3) {
            0 => self.between(0, 300),
            _ => 100,
        }
    }

    fn effect(&mut self) -> [i32; 2] {
        let effect = self.pick(&[0, 0, 0, 1, 2, 3]);
        let power = if effect == 3 {
            self.between(-700, 700)
        } else {
            self.between(0, 10)
        };
        [effect, power]
    }

    fn text(&mut self) -> String {
        const PARTS: [&str; 31] = [
            "Hello",
            "a",
            " ",
            "world!",
            "\\C[3]",
            "\\c[\\V[2]]",
            "\\C[1,2]",
            "\\C[25]",
            "\\C",
            "\\V[5]",
            "\\v[\\V[21]]",
            "\\N[2]",
            "\\N[\\V[4]]",
            "\n",
            "\r\n",
            "\n\n",
            "$A",
            "$z",
            "$",
            "$[4,1]",
            "$[30]",
            "$[\\V[3],2]",
            "\\\\",
            "\\S[3]",
            "\\|",
            "\\^",
            "\u{e4}\u{df}",
            "\\$",
            "[1]",
            "\\C[2,\\V[7],x]",
            "\u{3042}\u{ff71}\u{6f22}",
        ];
        (0..self.between(0, 9)).map(|_| self.pick(&PARTS)).collect()
    }

    fn show(&mut self) -> EventCommand {
        let id = self.id();
        let (x, y) = (self.between(-20, 340), self.between(-20, 260));
        let [effect, power] = self.effect();
        let (id_mode, [id]) = self.values([id]);
        let mut parameters = vec![id, self.pick(&[0, 0, 1]), x, y, self.below(2)];
        if parameters[1] == 1 {
            parameters[2..4].fill(self.between(1, 20));
        }
        parameters[1] |= self.below(9) << 8;
        parameters.extend([self.zoom(), self.pick(&[0, 0, 30, 100]), self.below(2)]);
        parameters.extend(self.tone());
        let flags = self.pick(&[0, 0, 0, 1, 2, 3]) | self.pick(&[0, 0, 16, 32, 48]);
        let divisor = self.between(0, 5);
        parameters.extend([
            effect,
            power,
            flags << 8 | self.pick(&[0, 0, 60]),
            divisor,
            0,
        ]);
        // Modes of the ID and the colors, a number in the name
        parameters.extend([id_mode, 0, 0]);
        let height = self.zoom();
        let has_height = self.chance(40);
        let height_mode = if has_height { 1 << 4 } else { 0 };
        parameters.extend([height_mode, 0]);
        if self.chance(30) {
            let speed = self.pick(&[0, 2]);
            let (columns, rows) = (self.between(1, 4), self.between(1, 3));
            // Without an image for its frame the picture crashes other commands in the original
            let frame = match speed {
                0 => self.between(1, columns * rows),
                _ => self.between(1, 6),
            };
            parameters.extend([columns, rows, speed, frame, self.below(2)]);
        } else {
            parameters.extend([0; 5]);
        }
        parameters.extend([
            self.pick(&[7, 7, 1, 3, 9]),
            self.layer(),
            self.flags(),
            0,
            height,
        ]);
        let name = self.pick(&["small", "glass", "sheet", "wall", "written", "missing"]);
        text_command(SHOW, 0, name, &parameters)
    }

    fn move_(&mut self) -> EventCommand {
        let id = self.id();
        let (x, y) = (self.between(-20, 340), self.between(-20, 260));
        let [effect, power] = self.effect();
        let mut parameters = vec![id, self.below(9) << 8, x, y, 0, self.zoom()];
        parameters.extend([self.pick(&[0, 0, 30, 100]), 0]);
        parameters.extend(self.tone());
        let flags = self.pick(&[0, 0, 0, 1, 2, 3]) | self.pick(&[0, 0, 16, 32, 48]);
        let duration = self.pick(&[0, 1, 5, 20, -3]);
        let height = self.zoom();
        parameters.extend([
            effect,
            power,
            duration,
            self.below(2),
            flags << 8,
            0,
            height,
            0,
        ]);
        parameters.extend([self.pick(&[0, 1 << 4]), 0]);
        command(MOVE, &parameters)
    }

    fn id(&mut self) -> i32 {
        self.between(1, 12)
    }

    /// Among the layers of a battle
    fn layer(&mut self) -> i32 {
        self.pick(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 7])
    }

    /// What ends a picture, and what effects of the screen change it
    fn flags(&mut self) -> i32 {
        match self.below(3) {
            0 => self.below(256),
            _ => 0x61,
        }
    }

    fn show_text(&mut self) -> EventCommand {
        let id = self.id();
        let (x, y) = (self.between(-20, 300), self.between(-20, 220));
        let mut text = TextPicture::new(id, &self.text()).at(x, y);
        let parameters = &mut text.parameters;
        parameters[4] = self.zoom();
        parameters[5] = self.pick(&[0, 0, 40]);
        let tone = self.tone();
        parameters[6..10].copy_from_slice(&tone);
        let effect = self.effect();
        parameters[10..12].copy_from_slice(&effect);
        parameters[12] = self.pick(&[0, 0, 1, 2, 3, 7]) | self.pick(&[0, 0, 16, 32]);
        parameters[13] =
            self.below(2) | self.below(4) << 8 | (self.below(32) & self.below(32)) << 12;
        parameters[14] = self.below(2) | self.pick(&[0, 0, 2]) << 8 | self.below(9) << 16;
        parameters[15] = self.pick(&[7, 7, 1, 3, 9]);
        parameters[16] = self.layer();
        parameters[17] = self.flags();
        if self.chance(30) {
            parameters[18] = self.between(0, 150);
            parameters[19] = self.between(0, 90);
        }
        parameters[20] = self.pick(&[12, 12, 8, 20]);
        parameters[21] = self.below(4);
        parameters[23] = self.zoom();
        let (modes, [id]) = self.values([id]);
        parameters[1] = id;
        parameters[0] = modes | self.below(9) << 24 | self.below(2) << 28;
        if self.chance(20) {
            text.system = "\u{1}other".into();
        }
        text.show()
    }

    fn area(&mut self) -> [i32; 4] {
        let start = |c: &mut Self| c.pick(&[0, 0, 3, 17, 40]);
        [
            start(self),
            start(self),
            self.between(-1, 70),
            self.between(-1, 50),
        ]
    }

    fn command(&mut self) -> EventCommand {
        let id = self.id();
        let first = 1000 + self.below(4) * 5000;
        match self.below(22) {
            4..8 if self.has_texts => self.show_text(),
            0..8 => self.show(),
            8..11 => self.move_(),
            11 => command(ERASE, &[id]),
            12..14 => {
                let mut area = self.area();
                area[0] -= self.pick(&[0, 0, 10]);
                area[1] -= self.pick(&[0, 0, 7]);
                get_pixels(id, area, first, self.below(4))
            }
            14 | 15 => edit(id, self.area(), first, self.below(4)),
            16 => {
                let mut area = self.area();
                area[0] -= 5;
                area[1] -= 7;
                edit(id, area, first, self.between(1, 3))
            }
            17 => {
                let variables = [60, 61, 62, 63].map(|id| id + self.below(9) * 4);
                let kind = [0, self.below(3), self.below(3), id];
                command(GET_INFO, &[&kind[..], &variables].concat())
            }
            18 => write(self.below(2), id, self.below(4), "Picture/written"),
            19 | 20 => {
                let from = self.between(-1, 10);
                let to = self.between(-1, 10);
                let size = self.between(1, 5);
                let operation = self.below(3);
                let ignores_errors = i32::from(!self.chance(10));
                let to = if operation == 2 { to - 5 } else { to };
                command(CHANGE_ID, &[operation, 0, from, size, to, ignores_errors])
            }
            _ => command(ERASE, &[id, 2, id + self.below(3)]),
        }
    }

    fn game(&mut self, length: i32) -> Vec<EventCommand> {
        let mut commands: Vec<_> = (1..=20)
            .map(|id| set_variable(id, self.between(1, 12)))
            .collect();
        commands.extend((21..=40).map(|id| set_variable(id, self.between(1, 20))));
        commands.push(set_variable(21000, 0));
        for _ in 0..length {
            commands.push(self.command());
            if self.chance(25) {
                commands.push(wait(self.pick(&[0, 0, 1, 3])));
            }
        }
        commands
    }
}

/// `EASYRPG_GAMES=from,count` plays others.
pub fn random_games() -> std::ops::Range<u64> {
    let games = std::env::var("EASYRPG_GAMES").unwrap_or_else(|_| "1,3".into());
    let (from, count) = games.split_once(',').unwrap();
    let (from, count): (u64, u64) = (from.parse().unwrap(), count.parse().unwrap());
    from..from + count
}

/// All of it at random
fn play_random_games(name: &str, engines: &[&[&str]]) {
    let database = maniac_database();
    for seed in random_games() {
        let options = engines[seed as usize % engines.len()];
        let maniac = options.contains(&"--patch-maniac");
        let commands = Choice {
            state: seed,
            maniac,
            has_texts: true,
        }
        .game(120);
        // A few of them wait too long to come to the last command
        compare_with_original(&Case {
            frames: 700,
            options,
            encoding: if seed % 5 == 0 { "932" } else { "1252" },
            ..case(&format!("{name}_{seed}"), &database, commands)
        });
    }
}

#[test]
fn random_pictures() {
    let engines: [&[&str]; 8] = [
        &["--engine", "rpg2k3e"],
        MANIAC,
        &["--patch-maniac"],
        MANIAC,
        MANIAC,
        MANIAC,
        MANIAC,
        &["--engine", "rpg2k", "--patch-maniac"],
    ];
    play_random_games("random_pictures", &engines);
}

/// This patch turns pictures in its own way, and has variables for much else.
#[test]
fn random_pictures_with_power_mode() {
    let options = ["--patch-maniac", "--patch-powermode"];
    play_random_games("random_pictures_with_power_mode", &[&options]);
}

/// Random commands before, in and after battles of all kinds
#[test]
fn random_pictures_in_battles() {
    const KINDS: [i32; 3] = [
        BattleCommands::BATTLE_TYPE_TRADITIONAL,
        BattleCommands::BATTLE_TYPE_ALTERNATIVE,
        BattleCommands::BATTLE_TYPE_GAUGE,
    ];
    let encounter = |troop| {
        let parameters = [0, troop, 1, 2, 1, 0, 0, 0, 1, 0];
        text_command(EventCommand::ENEMY_ENCOUNTER, 0, "back", &parameters)
    };
    let mut images = scene_battle::testing::files((320, 240));
    images.extend(files().into_iter().skip(1));
    for seed in random_games() {
        // The last one has the battles of RPG Maker 2000
        let kind = KINDS.get(seed as usize % 4);
        let mut database = scene_battle::testing::battle_database(*kind.unwrap_or(&0));
        if kind.is_none() {
            database.system.ldb_id = 2000;
            for skill in &mut database.skills {
                skill.r#type = lcf::Skill::TYPE_NORMAL;
            }
        }
        let mut choice = Choice {
            state: seed + 7000,
            maniac: true,
            // The original crashes if the window of a text is made in one scene and deleted in
            // another
            has_texts: false,
        };
        let last_turn = [
            choice.game(8),
            vec![command(EventCommand::TERMINATE_BATTLE, &[])],
        ];
        database.troops[0].pages = vec![
            scene_battle::testing::page(0, choice.game(12)),
            scene_battle::testing::page(1, last_turn.concat()),
        ];
        let commands = [
            choice.game(20),
            vec![encounter(1)],
            choice.game(12),
            vec![encounter(2)],
            choice.game(12),
            vec![command(EventCommand::ERASE_EVENT, &[])],
        ];
        let start = EventPage::TRIGGER_AUTO_START;
        let map = map_with(vec![event(1, 5, 5, start, commands.concat())]);
        let name = format!("random_pictures_in_battles_{seed}");
        compare_with_original(&Case {
            frames: 1100,
            keys: scene_battle::testing::mash::<1>,
            pixels: Some(2),
            sound: false,
            options: MANIAC,
            files: images.clone(),
            ..Case::new(&name, &database, vec![map])
        });
    }
}

/// Games saved while anything can be on the screen
#[test]
fn random_saved_pictures() {
    let database = maniac_database();
    for seed in random_games() {
        let mut choice = Choice {
            state: seed + 11000,
            maniac: true,
            has_texts: true,
        };
        let commands = [choice.game(120), vec![wait(100)]].concat();
        let name = format!("random_saved_pictures_{seed}");
        let case = Case {
            frames: 700,
            ..case(&name, &database, commands)
        };
        save_and_go_on(&case, &[70, 130, 190]);
    }
}

/// A picture without a name keeps the image of the last one, but it has another sheet. The
/// point that a move is about belongs to a frame of this one.
#[test]
fn origin_without_name() {
    let database = maniac_database();
    let mut commands = vec![];
    for (id, name) in [(1, "small"), (2, "sheet"), (3, "glass")] {
        let show = |name, sheet: [i32; 2]| {
            let sheet = [(22, sheet[0]), (23, sheet[1]), (25, 2)];
            with(picture(id, name, 100, 80 + id * 30), &sheet)
        };
        let origin = (id + 1) << 8;
        let mut parameters = [id, origin, 150, 90, 0, 80, 0, 0].to_vec();
        parameters.extend([100, 100, 100, 100, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0]);
        commands.extend([
            show(name, [3, 2]),
            wait(1),
            show("", [1, 4]),
            wait(1),
            command(MOVE, &parameters),
            wait(7),
        ]);
    }
    play(&case("origin_without_name", &database, commands));
}
