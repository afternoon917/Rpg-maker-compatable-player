//! A small game for unit tests, the counterpart of `tests/mock_game.cpp` of the original:
//! without files, so that every area can be tested alone.

use super::env::{Env, GameConfig, engine_type};
use super::game::Game;
use super::input::Button;
use super::map_data::{BLOCK_E, BLOCK_E_INDEX, BLOCK_F};
use super::scene::SceneKind;
use super::{map, save};
use crate::files::{GameFiles, View};
use crate::gfx::bitmap::{Bitmap, Flags};
use crate::gfx::image::files;
use crate::lcf::{
    self, Chipset, Database, EventCommand, EventPage, MapInfo, MoveCommand, Terrain, TreeMap,
};
use crate::probe::play::{self, Layers, RawInput};
use crate::text::Encoding;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Maps 1 to 9 exist in the map tree.
const MAPS: i32 = 9;

/// Terrain 1, chipset 1: everything is passable except for the tile `BLOCK_E + 1`.
pub fn database() -> Database {
    let mut chipset = Chipset {
        id: 1,
        passable_data_lower: vec![0xF; 162],
        passable_data_upper: vec![0xF; 162],
        terrain_data: vec![1; 144],
        ..Default::default()
    };
    chipset.passable_data_lower[BLOCK_E_INDEX as usize + 1] = 0;
    // The original takes the engine from here; a test can write 2000
    let system = lcf::System {
        ldb_id: 2003,
        ..Default::default()
    };
    Database {
        system,
        terrains: vec![Terrain {
            id: 1,
            ..Default::default()
        }],
        chipsets: vec![chipset],
        ..Default::default()
    }
}

/// The same for RPG Maker 2000 or 2003
pub fn database_of(ldb_id: i32) -> Database {
    let mut database = database();
    database.system.ldb_id = ldb_id;
    database
}

/// 20x15 passable tiles, the size of the screen
pub fn map_with(events: Vec<lcf::Event>) -> lcf::Map {
    map_of_size(20, 15, events)
}

pub fn map_of_size(width: i32, height: i32, events: Vec<lcf::Event>) -> lcf::Map {
    let tiles = (width * height) as usize;
    lcf::Map {
        chipset_id: 1,
        width,
        height,
        lower_layer: vec![BLOCK_E as i16; tiles],
        upper_layer: vec![BLOCK_F as i16; tiles],
        events,
        ..Default::default()
    }
}

/// An event with one page that does not move by itself.
pub fn event(id: i32, x: i32, y: i32, trigger: i32, commands: Vec<EventCommand>) -> lcf::Event {
    let page = EventPage {
        id: 1,
        move_type: EventPage::MOVE_TYPE_STATIONARY,
        character_pattern: 1,
        layer: EventPage::LAYERS_SAME,
        trigger,
        event_commands: commands,
        ..Default::default()
    };
    lcf::Event {
        id,
        x,
        y,
        pages: vec![page],
        ..Default::default()
    }
}

pub fn command(code: i32, parameters: &[i32]) -> EventCommand {
    EventCommand {
        code,
        parameters: parameters.to_vec(),
        ..Default::default()
    }
}

/// A command inside of a branch or with a text
pub fn text_command(code: i32, indent: i32, string: &str, parameters: &[i32]) -> EventCommand {
    EventCommand {
        indent,
        string: string.into(),
        ..command(code, parameters)
    }
}

pub fn wait(tenths: i32) -> EventCommand {
    command(EventCommand::WAIT, &[tenths])
}

pub fn set_variable(id: i32, value: i32) -> EventCommand {
    command(EventCommand::CONTROL_VARS, &[0, id, id, 0, 0, value, 0])
}

/// Adds 1 to a variable.
pub fn count(variable_id: i32) -> EventCommand {
    let parameters = [0, variable_id, variable_id, 1, 0, 1, 0];
    command(EventCommand::CONTROL_VARS, &parameters)
}

/// `count` in a branch
pub fn count_in(indent: i32, variable_id: i32) -> EventCommand {
    EventCommand {
        indent,
        ..count(variable_id)
    }
}

/// `trigger` is one of [`lcf::CommonEvent`], `switch_id` 0 for none.
pub fn common_event(
    id: i32,
    trigger: i32,
    switch_id: i32,
    commands: Vec<EventCommand>,
) -> lcf::CommonEvent {
    lcf::CommonEvent {
        id,
        trigger,
        switch_flag: switch_id != 0,
        switch_id: switch_id.max(1),
        event_commands: commands,
        ..Default::default()
    }
}

pub fn move_command(command_id: i32) -> MoveCommand {
    MoveCommand {
        command_id,
        ..Default::default()
    }
}

/// A `.wav` file of 16 bits with a wave that gets higher
pub fn wave(rate: u32, channels: u16, frames: u32) -> Vec<u8> {
    let mut samples = Vec::new();
    for frame in 0..frames {
        let step = 100 + frame / 16 % 400;
        for channel in 0..u32::from(channels) {
            let height = (frame * (step + channel * 50)) % 20000;
            samples.extend((height as i32 - 10000).to_le_bytes().into_iter().take(2));
        }
    }
    let mut file = b"RIFF".to_vec();
    file.extend((36 + samples.len() as u32).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    file.extend(1_u16.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(channels) * 2).to_le_bytes());
    file.extend((channels * 2).to_le_bytes());
    file.extend(16_u16.to_le_bytes());
    file.extend(b"data");
    file.extend((samples.len() as u32).to_le_bytes());
    file.extend(samples);
    file
}

fn chunk(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let size = content.len() as u32;
    let padding = &[0][..content.len() % 2];
    [name, &size.to_le_bytes()[..], content, padding].concat()
}

/// A soundfont with one instrument for everything: a triangle wave of 100 samples that repeats
pub fn soundfont() -> Vec<u8> {
    let name = |name: &str| {
        let mut bytes = name.as_bytes().to_vec();
        bytes.resize(20, 0);
        bytes
    };
    let numbers = |numbers: &[u16]| -> Vec<u8> {
        let bytes = numbers.iter().flat_map(|number| number.to_le_bytes());
        bytes.collect()
    };
    let wave = (0..500).map(|index| (index % 100 - 50_i32).abs() * 1200 - 30_000);
    let mut samples: Vec<_> = wave
        .flat_map(|sample| (sample as i16).to_le_bytes())
        .collect();
    samples.extend([0; 92]);
    let info = [chunk(b"ifil", &[2, 0, 1, 0]), chunk(b"INAM", b"test")].concat();
    // Number and bank, first zone, six bytes for nothing
    let preset = |title, zone| [name(title), numbers(&[0, 0, zone, 0, 0, 0, 0, 0, 0])].concat();
    let header = {
        let places = [0_u32, 500, 100, 400, 44100];
        let places: Vec<_> = places
            .iter()
            .flat_map(|place| place.to_le_bytes())
            .collect();
        [name("wave"), places, vec![69, 0, 0, 0, 1, 0]].concat()
    };
    let (instrument, mode, sample) = (41, 54, 53);
    let lists = [
        chunk(b"phdr", &[preset("all", 0), preset("EOP", 1)].concat()),
        chunk(b"pbag", &numbers(&[0, 0, 1, 0])),
        chunk(b"pmod", &[0; 10]),
        chunk(b"pgen", &numbers(&[instrument, 0, 0, 0])),
        chunk(
            b"inst",
            &[name("all"), numbers(&[0]), name("EOI"), numbers(&[1])].concat(),
        ),
        chunk(b"ibag", &numbers(&[0, 0, 2, 0])),
        chunk(b"imod", &[0; 10]),
        chunk(b"igen", &numbers(&[mode, 1, sample, 0, 0, 0])),
        chunk(b"shdr", &[header, name("EOS"), vec![0; 26]].concat()),
    ];
    let content = [
        b"sfbk".to_vec(),
        chunk(b"LIST", &[&b"INFO"[..], &info].concat()),
        chunk(
            b"LIST",
            &[b"sdta".to_vec(), chunk(b"smpl", &samples)].concat(),
        ),
        chunk(b"LIST", &[b"pdta".to_vec(), lists.concat()].concat()),
    ];
    chunk(b"RIFF", &content.concat())
}

/// Maps 1 to 9 without music. A new game starts on map 1 at 0, 0.
pub fn tree() -> TreeMap {
    let maps = (0..=MAPS).map(|id| MapInfo {
        id,
        r#type: i32::from(id != 0),
        music_type: MapInfo::MUSIC_TYPE_EVENT,
        ..Default::default()
    });
    let mut tree = TreeMap {
        maps: maps.collect(),
        tree_order: (0..=MAPS).collect(),
        ..Default::default()
    };
    tree.start.party_map_id = 1;
    tree
}

fn env(database: Database, tree: TreeMap) -> Env {
    let engine = match database.system.ldb_id {
        // As the original decides without a program and without music
        2003 => engine_type::RPG2K3 | engine_type::MAJOR_UPDATED,
        _ => engine_type::RPG2K,
    };
    let config = GameConfig {
        engine,
        ..Default::default()
    };
    Env::new(config, database, tree, encoding())
}

fn encoding() -> Encoding {
    Encoding::for_name("1252").unwrap()
}

pub fn game_with(database: Database, map: lcf::Map) -> Game {
    let mut game = Game::new(env(database, tree()), GameFiles::new(View::disk(None)));
    game.rand.seed(1);
    // The logo takes one number
    game.rand.chance_of(1, 32);
    game.player.data.base.map_id = 1;
    map::setup(&mut game, map);
    game
}

/// Map 1 with these events; the player stands at 0, 0.
pub fn game(events: Vec<lcf::Event>) -> Game {
    game_with(database(), map_with(events))
}

/// One frame of the map as in `Player::Update` and `Scene_Map`, without the scene.
pub fn update_map(game: &mut Game) {
    update_map_with(game, &[]);
}

/// The same with these buttons down.
pub fn update_map_with(game: &mut Game, buttons: &[Button]) {
    game.system.inc_frame_counter();
    game.input.update(buttons);
    let mut suspended = None;
    map::update(game, &mut suspended, false);
    assert_eq!(suspended, None, "a command needs the scene");
}

/// A game that is played from the logo to the end of its keys, here and by the original. All
/// of it runs: scenes, teleports, messages, the end of the program.
///
/// `Case { frames: 300, ..Case::new("name", &database, maps) }`
#[derive(Clone)]
pub struct Case<'a> {
    /// For the temporary folder
    pub name: &'a str,
    pub database: &'a Database,
    /// Maps 1, 2 and so on
    pub maps: Vec<lcf::Map>,
    /// The start of the party and vehicles, music, encounters
    pub tree: TreeMap,
    /// When the frame counter of the game comes here, the program is left.
    pub frames: i32,
    /// Buttons that are down, by the frame counter of the game. It begins with 1 when the map
    /// is visible, and stands still while the screen changes.
    pub keys: fn(i32) -> Vec<Button>,
    /// Shows the title. The counter begins with the logo then, and again with each new game;
    /// a key always waits for its frame after the key before it.
    pub title: bool,
    /// Chunks of the state that are compared, see `save::chunk_hashes`. The rest of a line
    /// always is: scene, random numbers, counter, map and position.
    pub chunks: &'a [u32],
    /// Of all texts, as `RPG_RT.ini` names it
    pub encoding: &'a str,
    /// Also compares the picture of each frame, from this frame counter on. The map fades in
    /// while the counter is 1. With `title` it begins in the logo.
    pub pixels: Option<i32>,
    /// Plays with sound and compares all that is heard.
    pub sound: bool,
    /// More files: path in the folder of the game, content. [`Image`] makes small images.
    pub files: Vec<(&'a str, Vec<u8>)>,
    /// Options of the command line, for another engine or a patch:
    /// `&["--engine", "rpg2k3e"]`
    pub options: &'a [&'a str],
    /// It goes on with this file, which was saved as number 1.
    pub load: Option<Vec<u8>>,
    /// The settings of the player: `config.ini` in the folder `config`. What the program
    /// writes into it is compared with what the original writes.
    pub config: Option<&'a str>,
    /// Keys and the mouse for patches, as the file of the option `--keys`: see [`RawInput`]. They
    /// come by the frame of the trace, which also counts the logo. Only for
    /// [`compare_with_original`].
    pub raw_input: &'a str,
}

/// Every chunk of the state
pub const ALL_CHUNKS: [u32; 14] = [
    0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x6F, 0x70, 0x71, 0x72,
];

impl<'a> Case<'a> {
    pub fn new(name: &'a str, database: &'a Database, maps: Vec<lcf::Map>) -> Self {
        Self {
            name,
            database,
            maps,
            tree: tree(),
            frames: 100,
            keys: no_keys,
            title: false,
            chunks: &ALL_CHUNKS,
            encoding: "1252",
            pixels: None,
            sound: false,
            files: Vec::new(),
            options: &[],
            load: None,
            config: None,
            raw_input: "",
        }
    }

    /// The frame counter when the map appears
    fn first_frame(&self) -> i32 {
        let save = self.load.as_deref().map(|file| {
            let save = lcf::Save::read(file, Encoding::for_name(self.encoding).unwrap());
            save.unwrap().system.frame_count
        });
        // A smaller one would come in the logo too, see `replay_log`.
        assert!(save.is_none_or(|counter| counter >= 60), "saved too early");
        save.unwrap_or(0)
    }

    fn arguments(&self, folder: &Path) -> Vec<String> {
        let mut arguments: Vec<String> = self.options.iter().map(|&option| option.into()).collect();
        if self.load.is_some() {
            arguments.extend(["--load-game-id".into(), "1".into()]);
        } else if !self.title {
            arguments.push("--new-game".into());
        }
        let keys = folder.join("keys");
        for (option, path) in [("--project-path", folder), ("--replay-input", &keys)] {
            arguments.extend([option.into(), path.to_str().unwrap().into()]);
        }
        arguments.extend(["--seed".into(), "1".into()]);
        if self.config.is_some() {
            let folder = folder.join("config");
            arguments.extend(["--config-path".into(), folder.display().to_string()]);
        }
        if self.sound {
            arguments.push("--audio".into());
        }
        arguments
    }
}

/// `$EASYRPG_REFERENCE`
fn original_program() -> Option<PathBuf> {
    std::env::var_os("EASYRPG_REFERENCE").map(PathBuf::from)
}

pub fn no_keys(_frame: i32) -> Vec<Button> {
    Vec::new()
}

/// Someone who presses all kinds of buttons, for messages and menus
pub fn taps(frame: i32) -> Vec<Button> {
    match frame % 97 {
        20 | 45 | 80 => vec![Button::Decision],
        5 | 33 | 60 => vec![Button::Down],
        72 => vec![Button::Up],
        90 if frame % 3 == 0 => vec![Button::Cancel],
        _ => vec![],
    }
}

/// The name of the last scene. The end of the keys has left all of them.
pub fn scene_at_end(game: &Game) -> &'static str {
    game.scenes.shown.name()
}

/// A folder that is deleted at the end of a test, also after a panic
#[derive(Debug)]
pub struct TestFolder(pub PathBuf);

impl TestFolder {
    pub fn new(name: &str) -> Self {
        let name = format!("easyrpg-test-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Plays the case here and with the original and compares every line of the trace. On a
/// difference it prints the values behind the hashes. Returns the game after its last frame.
///
/// It needs the program of `reference/build.sh`: `EASYRPG_REFERENCE=.../headless cargo test`.
/// Without it this only plays here.
///
/// With `EASYRPG_KEEP_PICTURES=folder` the pictures of a frame that differs are kept there, and
/// with `EASYRPG_KEEP_EVERY=n` also each n-th picture of this side, to see what a case plays.
pub fn compare_with_original(case: &Case) -> Game {
    let folder = TestFolder::new(case.name);
    write_game(&folder.0, case);
    std::fs::write(folder.0.join("keys"), replay_log(case)).unwrap();
    // Enough for every wait on the way. A game that never comes to its last key ends there
    let max_frames = case.frames + 1500;
    let arguments = case.arguments(&folder.0);
    let original = original_program().map(|program| Original {
        program,
        folder: &folder.0,
        arguments: &arguments,
        layers: match (case.pixels, case.sound) {
            (Some(_), false) => "state,pixels",
            (None, false) => "state",
            (Some(_), true) => "state,pixels,sound",
            (None, true) => "state,sound",
        },
    });
    let layers = Layers {
        pixels: case.pixels.is_some(),
        sound: case.sound,
        ..Default::default()
    };
    let trace = original
        .as_ref()
        .map(|original| original.play(max_frames, &[]));
    // What the original has saved must not be there when the game begins here
    let theirs = take_saved_games(&folder.0);
    let their_files = take_written_files(&folder.0, case);
    let config = folder.0.join("config/config.ini");
    let their_config = std::fs::read_to_string(&config).ok();
    write_files(&folder.0, case);
    // The text of an error can have more than one line
    let mut lines = trace
        .as_deref()
        .map(|trace| trace.split_inclusive('\n').peekable());

    let mut game = play::load(&arguments).unwrap_or_else(|(_, error)| panic!("{error}"));
    let raw_input = RawInput::parse(case.raw_input);
    raw_input.apply(&mut game, 1);
    let every = std::env::var("EASYRPG_KEEP_EVERY").ok();
    let every = every.and_then(|number| number.parse::<i32>().ok());
    play::play(&mut game, max_frames, layers, |game, frame, line, _| {
        raw_input.apply(game, frame + 1);
        if let (Some(true), Some(screen)) =
            (every.map(|every| frame % every == 0), game.view.screen())
        {
            keep_picture(&format!("{}.{frame:05}", case.name), &play::ppm(screen));
        }
        let (Some(original), Some(lines)) = (&original, &mut lines) else {
            return;
        };
        let line = line.text.as_str();
        let mut theirs = lines.next().unwrap_or_default().to_owned();
        if theirs.starts_with("ERROR") {
            theirs.extend(lines.by_ref());
        }
        let counter = game.system.data.frame_count;
        // Without a title the logo comes first, where the counter runs too
        let has_begun = case.title && case.load.is_none() || game.scenes.contains(SceneKind::Map);
        let with_pixels = has_begun && case.pixels.is_some_and(|from| counter >= from);
        let is_wanted = |word: &&str| {
            if word.starts_with("px=") {
                return with_pixels;
            }
            let number = word
                .split_once('=')
                .map(|(id, _)| u32::from_str_radix(id, 16));
            !matches!(number, Some(Ok(id)) if !case.chunks.contains(&id))
        };
        let words = |line: &str| {
            let words = line.trim_end_matches('\n').split(' ');
            words
                .filter(is_wanted)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let (ours, theirs) = (words(line), words(&theirs));
        if ours == theirs {
            return;
        }
        println!(
            "{} after frame {frame}, only in the original and only here:",
            case.name
        );
        println!(
            "{:?}",
            { &theirs }
                .iter()
                .filter(|word| !ours.contains(word))
                .collect::<Vec<_>>()
        );
        println!(
            "{:?}",
            { &ours }
                .iter()
                .filter(|word| !theirs.contains(word))
                .collect::<Vec<_>>()
        );
        println!("{:?}", game.transition);
        // Again, for the values
        take_saved_games(&folder.0);
        take_written_files(&folder.0, case);
        write_files(&folder.0, case);
        original.play(frame, &[("--dump-frame", frame)]);
        let dump = |extension| folder.0.join(format!("trace.{frame}.{extension}"));
        if let (true, Ok(theirs), Some(ours)) =
            (with_pixels, std::fs::read(dump("ppm")), game.view.screen())
        {
            let ours = play::ppm(ours);
            print_pixel_differences(&theirs, &ours);
            keep_picture(&format!("{}.{frame}.original", case.name), &theirs);
            keep_picture(&format!("{}.{frame}.here", case.name), &ours);
        }
        if let Ok(theirs) = std::fs::read_to_string(dump("xml")) {
            let ours = save::fill_save(game).to_xml(game.env.lcf_engine());
            print_differences(&theirs, &ours);
        }
        panic!("{} differs in frame {frame}", case.name);
    });
    if let Some(mut lines) = lines {
        assert_eq!(lines.next(), None, "the original goes on");
        let ours = take_saved_games(&folder.0);
        assert!(ours == theirs, "{}: saved games differ", case.name);
        let ours = take_written_files(&folder.0, case);
        assert!(ours.keys().eq(their_files.keys()), "{:?}", ours.keys());
        for (name, file) in ours {
            assert!(file == their_files[&name], "{}: {name} differs", case.name);
        }
        if case.config.is_some() {
            let ours = std::fs::read_to_string(&config).ok();
            assert_eq!(ours, their_config, "{}: config.ini differs", case.name);
        }
    }
    game
}

/// Removes the saved games from the folder, and what plugins of the DynRPG patch have written:
/// names and contents.
fn take_saved_games(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let files = std::fs::read_dir(folder).unwrap().map(|file| file.unwrap());
    let is_saved = |name: &str| {
        let name = name.to_lowercase();
        [".lsd", ".lgs", ".dyn"]
            .iter()
            .any(|end| name.ends_with(end))
    };
    let record = "DynPlugins/DynParamsRecord.txt";
    files
        .map(|file| (file.file_name().into_string().unwrap(), file.path()))
        .filter(|(name, _)| is_saved(name))
        .chain([(record.to_owned(), folder.join(record))])
        .filter(|(_, path)| path.is_file())
        .map(|(name, path)| {
            let content = std::fs::read(&path).unwrap();
            std::fs::remove_file(path).unwrap();
            (name, content)
        })
        .collect()
}

/// Removes the files in folders that a command has written. Of an image only the pixels count.
fn take_written_files(folder: &Path, case: &Case) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders: Vec<_> = std::fs::read_dir(folder).unwrap().collect();
    while let Some(entry) = folders.pop() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            folders.extend(std::fs::read_dir(path).unwrap());
            continue;
        }
        let name = path.strip_prefix(folder).unwrap().to_str().unwrap();
        let is_known = case.files.iter().any(|(known, _)| *known == name);
        if is_known || !name.contains('/') || name.starts_with("config/") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let image = Bitmap::from_file(&bytes, name, true, Flags::default());
        let bytes = image.map_or(bytes.clone(), |image| {
            // The color type is behind the size
            let header = [
                image.width() as u32,
                image.height() as u32,
                bytes[25].into(),
            ];
            let numbers = header.iter().chain(image.pixels());
            numbers.flat_map(|number| number.to_le_bytes()).collect()
        });
        files.insert(name.to_owned(), bytes);
        std::fs::remove_file(&path).unwrap();
        // Only if nothing else is in it
        let _ = std::fs::remove_dir(path.parent().unwrap());
    }
    files
}

/// Plays the case, saves the game each time when its frame counter comes to one of `moments`,
/// loads it in both programs and compares the next 120 frames with [`compare_with_original`].
/// Returns the loaded games after their last frames.
pub fn save_and_go_on(case: &Case, moments: &[i32]) -> Vec<Game> {
    let go_on = |(moment, file): (&i32, Vec<u8>)| {
        compare_with_original(&Case {
            name: &format!("{}-{moment}", case.name),
            load: Some(file),
            frames: case.frames.min(moment + 120),
            // Before that the map fades in, with the counter where it was
            pixels: case.pixels.map(|from| from.max(moment + 1)),
            ..case.clone()
        })
    };
    let files = save_at(case, moments);
    moments.iter().zip(files).map(go_on).collect()
}

/// The files with the game saved as number 1 at these frame counters. Both programs must write
/// the same.
pub fn save_at(case: &Case, moments: &[i32]) -> Vec<Vec<u8>> {
    let folder = TestFolder::new(&format!("{}-saves", case.name));
    write_game(&folder.0, case);
    std::fs::write(folder.0.join("keys"), replay_log(case)).unwrap();
    let arguments = case.arguments(&folder.0);

    let mut game = play::load(&arguments).unwrap_or_else(|(_, error)| panic!("{error}"));
    let mut files: Vec<(i32, i32, Vec<u8>)> = Vec::new();
    let no_layers = Layers {
        state: false,
        ..Default::default()
    };
    play::play(
        &mut game,
        case.frames + 1500,
        no_layers,
        |game, frame, _, _| {
            let counter = game.system.data.frame_count;
            let is_new = files.iter().all(|(_, other, _)| *other != counter);
            if moments.contains(&counter) && is_new && game.scenes.contains(SceneKind::Map) {
                let file = save::make_file(game, 1).unwrap();
                files.push((frame, counter, file));
            }
        },
    );
    assert_eq!(files.len(), moments.len(), "the game was over too early");
    // The original must not find what a command has written here
    take_written_files(&folder.0, case);
    if let Some(program) = original_program() {
        let original = Original {
            program,
            folder: &folder.0,
            arguments: &arguments,
            layers: "",
        };
        let options: Vec<_> = (files.iter())
            .map(|(frame, ..)| ("--save-frame", *frame))
            .collect();
        original.play(files.last().unwrap().0 + 1, &options);
        for (frame, counter, ours) in &files {
            let theirs = std::fs::read(folder.0.join(format!("trace.{frame}.lsd"))).unwrap();
            if *ours != theirs {
                let xml = |file: &[u8]| {
                    let encoding = Encoding::for_name(case.encoding).unwrap();
                    let save = lcf::Save::read(file, encoding).unwrap();
                    save.to_xml(lcf::Engine::Rm2k3)
                };
                print_differences(&xml(&theirs), &xml(ours));
                panic!("{}: another file at {counter}", case.name);
            }
        }
    }
    files.into_iter().map(|(.., file)| file).collect()
}

/// The original ends when the log does. The frames of the logo count too, from 1; the frame at
/// the start is only there while the map fades in, so it lets the rest of the log wait for the
/// map.
fn replay_log(case: &Case) -> String {
    let mut log = String::from("H EasyRPG Player Recording\nV 2 test\n");
    if !case.title {
        log += &format!("F {}\n", case.first_frame());
    }
    for frame in case.first_frame() + 1..case.frames {
        let buttons = (case.keys)(frame);
        if !buttons.is_empty() {
            log += &format!("F {frame}");
            for button in buttons {
                log += &format!(",{}", Button::NAMES[button as usize]);
            }
            log += "\n";
        }
    }
    log + &format!("F {}\n", case.frames)
}

/// The first lines that only one of the texts has.
fn print_differences(original: &str, here: &str) {
    let original: Vec<&str> = original.lines().map(str::trim).collect();
    let here: Vec<&str> = here.lines().map(str::trim).collect();
    let (mut a, mut b, mut printed) = (0, 0, 0);
    while a < original.len() && b < here.len() && printed < 30 {
        if original[a] == here[b] {
            a += 1;
            b += 1;
            continue;
        }
        // The nearest line where both go on together
        let near = |list: &[&str], from: usize, line: &str| {
            let rest = list[from..].iter().take(60);
            rest.into_iter().position(|other| *other == line)
        };
        let (skip_a, skip_b) = match (near(&original, a, here[b]), near(&here, b, original[a])) {
            (Some(skip), other) if other.is_none_or(|other| skip <= other) => (skip, 0),
            (_, Some(skip)) => (0, skip),
            _ => (1, 1),
        };
        for line in &original[a..a + skip_a] {
            println!("original: {line}");
        }
        for line in &here[b..b + skip_b] {
            println!("    here: {line}");
        }
        a += skip_a;
        b += skip_b;
        printed += skip_a + skip_b;
    }
}

/// Width, height and the pixels of what `play::ppm` has written
fn read_ppm(file: &[u8]) -> (usize, usize, Vec<&[u8]>) {
    let mut lines = file.splitn(4, |byte| *byte == b'\n');
    let size = std::str::from_utf8(lines.nth(1).unwrap()).unwrap();
    let (width, height) = size.split_once(' ').unwrap();
    let pixels = lines.nth(1).unwrap().chunks(3).collect();
    (width.parse().unwrap(), height.parse().unwrap(), pixels)
}

/// Where the pictures differ, and in how many pixels.
fn print_pixel_differences(original: &[u8], here: &[u8]) {
    let (width, height, original) = read_ppm(original);
    let (our_width, our_height, here) = read_ppm(here);
    if (width, height) != (our_width, our_height) {
        println!("size {width}x{height} in the original, {our_width}x{our_height} here");
        return;
    }
    let different = (0..original.len()).filter(|&at| original[at] != here[at]);
    let different: Vec<_> = different.map(|at| (at % width, at / width)).collect();
    let Some(&(x, y)) = different.first() else {
        return;
    };
    let columns = different.iter().map(|(x, _)| *x);
    let (left, right) = (columns.clone().min().unwrap(), columns.max().unwrap());
    let bottom = different.last().unwrap().1;
    println!(
        "{} pixels differ, all in x {left} to {right}, y {y} to {bottom}. The first at {x}, {y}: \
         {:?} in the original, {:?} here",
        different.len(),
        original[y * width + x],
        here[y * width + x],
    );
}

fn keep_picture(name: &str, ppm: &[u8]) {
    let Some(folder) = std::env::var_os("EASYRPG_KEEP_PICTURES").map(PathBuf::from) else {
        println!("EASYRPG_KEEP_PICTURES=folder keeps the picture");
        return;
    };
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{name}.ppm")), ppm).unwrap();
}

/// An image with a palette, for the files of a [`Case`]
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// Red, green and blue. The first one is transparent in most images.
    pub palette: Vec<[u8; 3]>,
    /// Numbers in the palette, row by row
    pub pixels: Vec<u8>,
}

impl Image {
    /// Asks `pixel` for the number of the color at x, y.
    pub fn new(
        width: usize,
        height: usize,
        palette: &[[u8; 3]],
        pixel: impl Fn(usize, usize) -> usize,
    ) -> Self {
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        Self {
            width,
            height,
            palette: palette.to_vec(),
            pixels: places.map(|(x, y)| pixel(x, y) as u8).collect(),
        }
    }

    pub fn png(&self) -> Vec<u8> {
        let lines = self.pixels.chunks(self.width);
        // 0: the line is not filtered
        let lines: Vec<u8> = lines.flat_map(|line| [&[0], line].concat()).collect();
        let header = files::png_header(self.width as u32, self.height as u32, 8, 3);
        files::png_of(&[
            (b"IHDR", &header),
            (b"PLTE", self.palette.as_flattened()),
            (b"IDAT", &files::deflate(&lines)),
            (b"IEND", &[]),
        ])
    }

    pub fn bmp(&self) -> Vec<u8> {
        let mut file = files::bmp(self.width as i32, self.height as i32, 8);
        for (at, [red, green, blue]) in self.palette.iter().enumerate() {
            file[54 + at * 4..][..3].copy_from_slice(&[*blue, *green, *red]);
        }
        // The last row comes first, each with a multiple of 4 bytes
        let stride = self.width.next_multiple_of(4);
        let rows = self.pixels.chunks(self.width).rev();
        for (at, row) in rows.enumerate() {
            file[54 + 4 * 256 + at * stride..][..self.width].copy_from_slice(row);
        }
        file
    }

    pub fn xyz(&self) -> Vec<u8> {
        let mut palette = self.palette.clone();
        palette.resize(256, [0; 3]);
        let content = [palette.as_flattened(), &self.pixels].concat();
        let size = [self.width as u16, self.height as u16].map(u16::to_le_bytes);
        [b"XYZ1", size.as_flattened(), &files::deflate(&content)].concat()
    }
}

/// The program of the original with a game for it.
struct Original<'a> {
    program: PathBuf,
    folder: &'a Path,
    arguments: &'a [String],
    layers: &'a str,
}

impl Original<'_> {
    /// The trace. With `("--dump-frame", number)` the state after this frame goes to
    /// `trace.<frame>.xml` and its picture to `trace.<frame>.ppm`.
    fn play(&self, max_frames: i32, options: &[(&str, i32)]) -> String {
        let trace = self.folder.join("trace");
        let mut command = Command::new(&self.program);
        // glibc then fills new memory with 0. The original does not initialize how a flash
        // that repeats goes on in a loaded game.
        const ZERO: &str = "glibc.malloc.tcache_count=0:glibc.malloc.perturb=255";
        command.env("GLIBC_TUNABLES", ZERO);
        command.args(["play", "--layers", self.layers, "--trace"]);
        command.arg(&trace).args(self.arguments);
        command.args(["--max-frames", &max_frames.to_string()]);
        let raw_input = self.folder.join("raw-input");
        if raw_input.exists() {
            command.arg("--keys").arg(raw_input);
        }
        for (option, frame) in options {
            command.args([option, frame.to_string().as_str()]);
        }
        let output = command.output().unwrap();
        std::fs::read_to_string(&trace).unwrap_or_else(|error| panic!("{error}: {output:?}"))
    }
}

/// Writes the game as both this program and the original can start it.
pub fn write_game(folder: &Path, case: &Case) {
    let engine = match case.database.system.ldb_id {
        2003 => lcf::Engine::Rm2k3,
        _ => lcf::Engine::Rm2k,
    };
    let write = |name: &str, bytes: &[u8]| std::fs::write(folder.join(name), bytes).unwrap();
    let encoding = Encoding::for_name(case.encoding).unwrap();
    write("RPG_RT.ldb", &case.database.write(encoding));
    write("RPG_RT.lmt", &case.tree.write(engine, encoding));
    let ini = format!(
        "[RPG_RT]\nGameTitle=test\nFullPackageFlag=1\n[EasyRPG]\nEncoding={}\n",
        case.encoding
    );
    write("RPG_RT.ini", ini.as_bytes());
    for (number, map) in (1..).zip(&case.maps) {
        let bytes = map.write(engine, encoding);
        write(&format!("Map{number:04}.lmu"), &bytes);
    }
    write_files(folder, case);
}

/// `files`, `load`, `config` and `raw_input`
fn write_files(folder: &Path, case: &Case) {
    let files = case
        .files
        .iter()
        .map(|(path, file)| (*path, file.as_slice()));
    let load = (case.load.iter()).map(|file| ("Save01.lsd", file.as_slice()));
    let config = (case.config).map(|file| ("config/config.ini", file.as_bytes()));
    let raw_input = Some(("raw-input", case.raw_input.as_bytes()));
    let raw_input = raw_input.filter(|(_, file)| !file.is_empty());
    for (path, file) in files.chain(load).chain(config).chain(raw_input) {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, file).unwrap();
    }
}
