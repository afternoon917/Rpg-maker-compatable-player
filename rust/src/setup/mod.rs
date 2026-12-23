//! Everything that is decided before a game runs: command line, encoding, engine, patches.
//! `Player::CreateGameObjects` and `GetEncoding` of `src/player.cpp`.
//!
//! Nothing here knows the running game: it goes from a folder to a [`GameSetup`].

pub mod command_line;
pub mod config;
pub mod exe_reader;
#[cfg(test)]
mod tests;

use crate::engine::constants::ConstantOverrides;
use crate::engine::env::{Env, GameConfig, engine_type};
use crate::engine::output;
use crate::files::{self, Extensions, GameFiles, View, path};
use crate::lcf::{Database, TreeMap};
use crate::text::detect::detect_database_encodings;
use crate::text::{Encoding, Ini};

use command_line::CommandLine;
use exe_reader::ExeReader;

/// `EXE_NAME`
const PROGRAM: &str = "RPG_RT.exe";

/// A game that is ready to start.
pub struct GameSetup {
    /// With configuration, database, map tree, encoding, sizes and constants
    pub env: Env,
    pub files: GameFiles,
    /// The folder with the saved games has at least one
    pub has_savegame: bool,
    /// Logos of the game after the one of EasyRPG: `Logo/LOGO1` to `LOGO99` or, without that
    /// folder, those of `RPG_RT.exe`
    pub extra_logos: usize,
    /// `Player::game_title`, empty if it is not known
    pub title: String,
}

/// The folders of the command line.
pub struct Folders {
    /// Not always the one of the game, which can be deeper in an archive
    pub game: View,
    /// `None` for that of the game
    pub save: Option<View>,
    /// `None` for `Language` in that of the game
    pub language: Option<View>,
}

impl Folders {
    /// `Err` has the text of the `Output::Error` of the original, as in [`load`].
    pub fn open(command_line: &CommandLine) -> Result<Self, String> {
        let open = |option, folder: &Option<String>| {
            let Some(folder) = folder else {
                return Ok(None);
            };
            let view = View::disk(None).enter(&path::canonical(folder));
            view.map(Some)
                .ok_or_else(|| format!("Invalid {option} {folder}"))
        };
        let game = command_line.project_path.clone();
        let game = open("--project-path", &game.or(Some(".".into())))?;
        Ok(Self {
            game: game.expect("a path is given"),
            save: open("--save-path", &command_line.save_path)?,
            language: open("--language-path", &command_line.language_path)?,
        })
    }
}

/// Reads the game in a folder. The original does it in the first update of its logo.
pub fn load(folders: Folders, command_line: &CommandLine) -> Result<GameSetup, String> {
    let folder = folders.game;
    // The original shows its list of games here
    let folder = if files::is_valid_project(&folder) {
        folder
    } else {
        files::open_easyrpg_archive(&folder).ok_or(
            "No valid game was found.\n\n\
             EasyRPG must be run from a game folder containing\nRPG_RT.ldb and RPG_RT.lmt.\n\n\
             This engine only supports RPG Maker 2000 and 2003\ngames.\n\n\
             RPG Maker XP, VX, VX Ace and MV are NOT supported.",
        )?
    };
    let game_ini = read_ini(&folder, "EasyRPG.ini");
    let mut config = config::load(game_ini.as_ref(), &command_line.args);
    if files::is_easyrpg_project(&folder) {
        // They are XML
        return Err("Projects of the EasyRPG editor are not supported yet.".into());
    }
    let extensions = match files::is_rpg2k_project(&folder) {
        true => Extensions::default(),
        false => files::guess_extensions(&folder).unwrap_or_default(),
    };

    let encoding = find_encoding(&folder, &extensions, &command_line.encoding)?;
    let languages = find_languages(&folder, folders.language);
    let save_folder = match folders.save {
        Some(folder) if folder.archive().is_some() => {
            let path = folder.full_path();
            return Err(format!("{path} is not a valid save path (not writable)"));
        }
        Some(folder) => Some(folder),
        None => save_folder(&folder),
    };
    let (db, tree) = load_database(&folder, &extensions, encoding)?;
    let ini = read_ini(&folder, "RPG_RT.ini");
    let title = game_title(ini.as_ref(), encoding);
    let ini = ini.unwrap_or_default();
    let constants = detect_engine(&mut config, &folder, &db, encoding);
    detect_patches(&mut config, &folder);
    output::debug(format_args!(
        "Patch configuration: {}",
        config::describe_patches(&mut config)
    ));
    let limits = constants.iter();
    let limits = limits.map(|(name, value)| format!("{name}: {value}"));
    let limits = limits.collect::<Vec<_>>().join(", ");
    if !limits.is_empty() {
        output::debug(format_args!("Overridden Game Constants: {limits}"));
    }

    let map_id = command_line.start.start_map_id;
    let map_id = map_id.unwrap_or(tree.start.party_map_id);
    let map_extension = match folder.find(&format!("Map{:0>4}.lmu", map_id.to_string()), &[]) {
        Some(_) => None,
        None => files::guess_map_extension(&folder),
    };

    let mut env = Env::new(config, db, tree, encoding);
    env.map_extension = map_extension.unwrap_or(env.map_extension);
    env.languages = languages;
    env.constants = constants;
    // `¥` or `₩` in some encodings
    env.escape_char = encoding.decode(b"\\").chars().next().unwrap_or('\\');
    env.debug_flag = command_line.test_play;
    // Far more than an image can have, and still possible to calculate with
    const LIMIT: i32 = 1 << 20;
    let size = |name, default| {
        let size = ini.get_integer("RPG_RT", name);
        size.map_or(default, |size| (size as i32).clamp(-LIMIT, LIMIT))
    };
    env.screen_width = size("WinW", env.screen_width);
    env.screen_height = size("WinH", env.screen_height);

    let has_savegame = save_folder.is_some_and(|folder| has_savegame(&folder));
    let files = GameFiles::new(folder);
    Ok(GameSetup {
        env,
        has_savegame,
        extra_logos: count_logos(&files),
        title,
        files,
    })
}

/// `Player::game_title`. Without the file nothing is known. That it lacks a title has another
/// answer.
fn game_title(ini: Option<&Ini>, encoding: Encoding) -> String {
    let title = ini.map(|ini| ini.game_title(encoding));
    let title = title.map(|title| title.unwrap_or_else(|| "EasyRPG Player".into()));
    let title = title.unwrap_or_default();
    match title.as_str() {
        "" => output::debug(format_args!("Could not read game title.")),
        title => output::debug(format_args!("Loading game {title}")),
    }
    title
}

/// See [`GameSetup::extra_logos`].
fn count_logos(files: &GameFiles) -> usize {
    let is_logo = |number: &usize| files.find_image("Logo", &format!("LOGO{number}")).is_some();
    match (1..100).take_while(is_logo).count() {
        0 => read(files.folder(), PROGRAM)
            .map_or(0, |program| ExeReader::new(&program).logos().len()),
        count => count,
    }
}

fn read(folder: &View, name: &str) -> Option<Vec<u8>> {
    folder.open(name, &[]).ok()?.into_bytes().ok()
}

fn read_ini(folder: &View, name: &str) -> Option<Ini> {
    Some(Ini::parse(&read(folder, name)?))
}

/// `GetEncoding`: command line, then `RPG_RT.ini`, then detection with a trial of file names.
fn find_encoding(folder: &View, extensions: &Extensions, forced: &str) -> Result<Encoding, String> {
    let mut name = forced.to_owned();
    if name.is_empty()
        && let Some(ini) = read_ini(folder, "RPG_RT.ini")
    {
        name = ini.encoding().unwrap_or_default();
    }
    if !name.is_empty() && name != "auto" {
        let encoding = Encoding::for_name(&name).or_else(|| encoding_by_alias(&name));
        return encoding.ok_or_else(|| format!("Invalid encoding: {name}."));
    }
    if let Some((name, encoding)) = detect_encoding(folder, extensions) {
        output::debug(format_args!("Detected encoding: {name}"));
        return Ok(encoding);
    }
    output::debug(format_args!("Encoding not detected"));
    // The original asks the system; on Android this is the answer
    Ok(Encoding::for_name("1252").unwrap_or(Encoding::BYTES))
}

/// Usual names that the games themselves do not use. ICU knows a few hundred.
fn encoding_by_alias(name: &str) -> Option<Encoding> {
    let page = match name.to_ascii_lowercase().as_str() {
        "shift_jis" | "shift-jis" | "sjis" => "932",
        "euc-kr" => "949",
        "gbk" | "gb2312" => "936",
        "iso-8859-1" | "latin1" => "1252",
        _ => return None,
    };
    Encoding::for_name(page)
}

/// The most likely encoding with which the files are found that the database names. Without
/// any (the RTP may be missing) the most likely of all.
fn detect_encoding(folder: &View, extensions: &Extensions) -> Option<(&'static str, Encoding)> {
    let bytes = read(folder, &format!("RPG_RT.{}", extensions.database))?;
    let db = Database::read(&bytes, Encoding::BYTES).ok()?;
    let system = &db.system;
    let files = GameFiles::new(folder.clone());
    let mut first = None;
    for name in detect_database_encodings(&db) {
        // ICU also proposes some that no RPG Maker has used and that are not supported here
        let Some(encoding) = Encoding::for_name(name) else {
            output::debug(format_args!("Bad encoding: {name}. Trying next."));
            continue;
        };
        first = first.or(Some((name, encoding)));
        let decode = |text: &str| encoding.decode(&Encoding::BYTES.encode(text));
        let (mut count, mut found) = (0, 0);
        let mut check = |text: &str, find: &dyn Fn(&str) -> Option<String>| {
            // Names in ASCII are the same in every encoding
            if !text.is_ascii() {
                count += 1;
                found += i32::from(find(&decode(text)).is_some());
            }
        };
        if system.show_title {
            check(&system.title_name, &|name| files.find_image("Title", name));
            check(&system.title_music.name, &|name| files.find_music(name));
        }
        check(&system.system_name, &|name| {
            files.find_image("System", name)
        });
        check(&system.cursor_se.name, &|name| files.find_sound(name));
        if found == count {
            return Some((name, encoding));
        }
        output::debug(format_args!(
            "Detected encoding: {name}. Files not found ({found}/{count}). Trying next."
        ));
    }
    first
}

/// `Translation::InitTranslations`: the names of the folders.
fn find_languages(folder: &View, language_folder: Option<View>) -> Vec<String> {
    let Some(root) = language_folder.or_else(|| folder.subfolder("Language")) else {
        return Vec::new();
    };
    let entries = root.list("").unwrap_or_default();
    // Like the original this takes files for languages too
    let names = entries.iter().map(|(_, entry)| &entry.name);
    let names = names.filter(|&name| {
        // `default` only describes the language of the game itself
        name != "default" || root.find("default/Meta.ini", &[]).is_none()
    });
    names.cloned().collect()
}

/// `LoadDatabase`
fn load_database(
    folder: &View,
    extensions: &Extensions,
    encoding: Encoding,
) -> Result<(Database, TreeMap), String> {
    let name = format!("RPG_RT.{}", extensions.database);
    let bytes = read(folder, &name).ok_or_else(|| format!("Error loading {name}"))?;
    let db = Database::read(&bytes, encoding).map_err(|error| error.to_string())?;

    let name = format!("RPG_RT.{}", extensions.map_tree);
    let mut bytes = read(folder, &name).ok_or_else(|| format!("Error loading {name}"))?;
    // `HookFilesystem`: the game "Sacred Tears TRUE" has added 1 to every byte
    if bytes.starts_with(b"\x0bMdgNbqUsff") {
        bytes
            .iter_mut()
            .for_each(|byte| *byte = byte.wrapping_sub(1));
    }
    let tree = TreeMap::read(&bytes, encoding).map_err(|error| error.to_string())?;
    Ok((db, tree))
}

/// The engine and its limits: from the configuration, else from the program of the game, else
/// from the database.
fn detect_engine(
    config: &mut GameConfig,
    folder: &View,
    db: &Database,
    encoding: Encoding,
) -> ConstantOverrides {
    let mut constants = ConstantOverrides::default();
    let program = match config.engine_path.as_str() {
        "" => PROGRAM,
        path => {
            output::debug(format_args!(
                "Using specified .EXE '{path}' for engine detection"
            ));
            path
        }
    };
    if let Some(program) = read(folder, program) {
        let program = ExeReader::new(&program);
        if config.engine == engine_type::NONE {
            let info = program.file_info();
            output::debug(format_args!("RPG_RT information: {info}"));
            let (engine, maniac) = info.engine_type();
            config.engine = engine;
            if !config.patch_override {
                config.patch_maniac = maniac;
            }
        }
        constants = program.overridden_game_constants();
        if config.engine == engine_type::NONE {
            output::debug(format_args!("Unable to detect version from exe"));
        }
    } else {
        output::debug(format_args!("Cannot find RPG_RT"));
    }

    if config.engine == engine_type::NONE {
        let is_2003 = db.system.ldb_id == 2003;
        let (engine, is_english) = match is_2003 {
            true => (
                engine_type::RPG2K3,
                folder.find("ultimate_rt_eb.dll", &[]).is_some(),
            ),
            false => (engine_type::RPG2K, db.version >= 1),
        };
        config.engine = engine;
        if is_english {
            config.engine |= engine_type::ENGLISH | engine_type::MAJOR_UPDATED;
        } else if files::is_major_updated(folder, is_2003, encoding.code_page() == Some(932)) {
            config.engine |= engine_type::MAJOR_UPDATED;
        }
    }
    let has = |flag| config.engine & flag != 0;
    output::debug(format_args!(
        "Engine configured as: 2k={} 2k3={} MajorUpdated={} Eng={}",
        has(engine_type::RPG2K),
        has(engine_type::RPG2K3),
        has(engine_type::MAJOR_UPDATED),
        has(engine_type::ENGLISH)
    ));
    constants
}

/// Patches show themselves by their files, unless some were set by hand.
fn detect_patches(config: &mut GameConfig, folder: &View) {
    let has = |name| folder.find(name, &[]).is_some();
    if !config.patch_override {
        config.patch_key_patch |= has("harmony.dll");
        config.patch_dynrpg |= has("dynloader.dll");
        if has("accord.dll") && config.patch_maniac <= 0 {
            config.patch_maniac = 1;
        }
        config.patch_destiny |= has("Destiny.dll");
        if has("warp.dll") {
            config.patch_powermode = 1;
        }
    }
    // The first map of these games is their title
    config.new_game |= config.patch_better_aep != 0;
}

/// `FileFinder::Save` without `--save-path`: the folder of the game or, if that is in an
/// archive, one beside the archive. `None` if it does not exist yet.
pub fn save_folder(folder: &View) -> Option<View> {
    match folder.archive() {
        None => Some(folder.clone()),
        Some((archive, rest)) => {
            let path = path::join(&format!("{archive}.save"), &rest);
            View::disk(None).enter(&path)
        }
    }
}

/// `FileFinder::HasSavegame`
fn has_savegame(folder: &View) -> bool {
    let is_there = |number| folder.find(&format!("Save{number:02}.lsd"), &[]).is_some();
    (1..=15).any(is_there)
}
