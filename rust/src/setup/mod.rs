//! Everything that is decided before a game runs: command line, encoding, engine, patches.
//! `Player::CreateGameObjects` and `GetEncoding` of `src/player.cpp`.
//!
//! Nothing here knows the running game: it goes from a folder to a [`GameSetup`].

pub mod command_line;
pub mod config;
pub mod exe_reader;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use crate::engine::constants::ConstantOverrides;
use crate::engine::env::{Env, GameConfig, Language, engine_type};
use crate::engine::font::FontAssets;
use crate::engine::output::{self, Message};
use crate::files::{
    self, Entry, Extensions, GameFiles, Rtp, SaveFolder, Storages, Stream, View, path,
};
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
    /// Logos of the game after the one of EasyRPG: `Logo/LOGO1` to `LOGO99` or, without that
    /// folder, those of `RPG_RT.exe`
    pub extra_logos: Vec<Vec<u8>>,
    /// `Player::game_title`, empty if it is not known
    pub title: String,
    /// Warnings from before the game was read. They are on the screen before those of the game.
    pub messages: Vec<Message>,
}

impl GameSetup {
    /// For the logo of a game that cannot be read
    pub fn empty() -> Self {
        let encoding = Encoding::for_name("1252").expect("it is known");
        Self {
            env: Env::new(
                GameConfig::default(),
                Database::default(),
                TreeMap::default(),
                encoding,
            ),
            files: GameFiles::new(View::disk(None)),
            extra_logos: Vec::new(),
            title: String::new(),
            messages: Vec::new(),
        }
    }
}

/// The folders of the command line.
pub struct Folders {
    /// Not always the one of the game, which can be deeper in an archive
    pub game: View,
    /// `None` for that of the game
    pub save: Option<View>,
    /// `None` for `Language` in that of the game
    pub language: Option<View>,
    /// For an app with settings for it: has the RTP in `2000` and `2003`. The command line and
    /// the environment do not count then (`filefinder_rtp.cpp`).
    pub rtp: Option<View>,
}

impl Folders {
    /// `game` is a game that is open already. Then `--project-path` is not read, nor the current
    /// folder, which an app on Android may not open.
    ///
    /// `Err` has the text of the `Output::Error` of the original, as in [`load`].
    pub fn open(
        command_line: &CommandLine,
        game: Option<View>,
        storages: &Storages,
    ) -> Result<Self, String> {
        // Those of a game before this one
        output::take_messages();
        let open = |option, folder: &Option<String>| {
            let Some(folder) = folder else {
                return Ok(None);
            };
            let view = storages.enter(folder);
            view.map(Some)
                .ok_or_else(|| format!("Invalid {option} {folder}"))
        };
        let game = match game {
            Some(game) => game,
            None => {
                let path = command_line.project_path.clone().or(Some(".".into()));
                open("--project-path", &path)?.expect("a path is given")
            }
        };
        Ok(Self {
            game,
            save: open("--save-path", &command_line.save_path)?,
            language: open("--language-path", &command_line.language_path)?,
            rtp: None,
        })
    }
}

/// Reads the game in a folder. The original does it in the first update of its logo.
pub fn load(folders: Folders, command_line: &CommandLine) -> Result<GameSetup, String> {
    let messages = output::take_messages();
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
    let languages = folders.language.or_else(|| language_folder(&folder));
    let save = match folders.save {
        Some(folder) if folder.archive().is_some() => {
            let path = folder.full_path();
            return Err(format!("{path} is not a valid save path (not writable)"));
        }
        Some(folder) => SaveFolder::new(folder),
        None => SaveFolder::of_game(&folder),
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
    if let Some(root) = &languages {
        (env.default_language, env.languages) = find_languages(root);
    }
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
    let names_size = |name| ini.get("RPG_RT", name).is_some();
    env.has_custom_resolution = names_size("WinW") || names_size("WinH");

    let mut files = GameFiles::new(folder);
    files.save = save;
    files.extensions = extensions;
    files.languages = languages;
    let exfont = find_exfont(&files, &env.config.engine_path);
    if let Some(rtp) = find_rtp(command_line, folders.rtp, &ini, env.is_rpg2k()) {
        files.set_rtp(rtp);
    }
    env.fonts = Rc::new(FontAssets::new(exfont));
    Ok(GameSetup {
        env,
        extra_logos: load_logos(&files),
        title,
        messages,
        files,
    })
}

/// The RTP in the folder of the app, else in those of the command line, then of the
/// environment. Each can be a list. The usual folders of a system, which the original also
/// tries, are missing here.
fn find_rtp(
    command_line: &CommandLine,
    of_app: Option<View>,
    ini: &Ini,
    is_rpg2k: bool,
) -> Option<Rtp> {
    if command_line.no_rtp {
        return None;
    }
    let (version, variable) = match is_rpg2k {
        true => ("2000", "RPG2K_RTP_PATH"),
        false => ("2003", "RPG2K3_RTP_PATH"),
    };
    let is_full_package = ini.get("RPG_RT", "FullPackageFlag") == Some(b"1");
    if let Some(folder) = of_app {
        return Rtp::new(folder.subfolder(version), version, is_full_package);
    }
    let variables = [variable, "RPG_RTP_PATH"].map(|name| std::env::var(name).ok());
    let lists = [command_line.rtp_path.clone()].into_iter().chain(variables);
    let lists = lists.flatten().collect::<Vec<_>>().join(";");
    let folders = lists.split([':', ';']).filter(|folder| !folder.is_empty());
    let folders = folders.filter_map(|folder| {
        let view = View::disk(None).enter(&path::canonical(folder));
        if view.is_none() {
            output::debug(format_args!("No RTP in {folder}"));
        }
        view
    });
    Rtp::new(folders, version, is_full_package)
}

/// The extra font of the game (`Player::CreateGameObjects`): the file `ExFont`, else the
/// one in its program; empty for the built-in one.
fn find_exfont(files: &GameFiles, engine_path: &str) -> Vec<u8> {
    let program = match engine_path {
        "" => PROGRAM,
        path => path,
    };
    // The folder of the game itself for older versions of the original
    let file = files.open_image("Font", "ExFont");
    let file = file.or_else(|_| files.open_image("", "ExFont"));
    if let Ok(bytes) = file.and_then(Stream::into_bytes) {
        output::debug(format_args!("Using custom ExFont"));
        return bytes;
    }
    read(files.folder(), program)
        .and_then(|program| ExeReader::new(&program).exfont())
        .unwrap_or_default()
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

/// `Scene_Logo::LoadLogos`, see [`GameSetup::extra_logos`].
fn load_logos(files: &GameFiles) -> Vec<Vec<u8>> {
    let logo = |number| {
        let file = files.open_image("Logo", &format!("LOGO{number}")).ok()?;
        Some(file.into_bytes().unwrap_or_default())
    };
    let logos: Vec<_> = (1..100).map_while(logo).collect();
    if !logos.is_empty() {
        return logos;
    }
    let program = read(files.folder(), PROGRAM).unwrap_or_default();
    let logos = ExeReader::new(&program).logos().into_iter();
    logos.map(<[u8]>::to_vec).collect()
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

/// The folder `Language` with its real name, because its files are opened by their exact paths.
fn language_folder(folder: &View) -> Option<View> {
    let entries = folder.list("")?;
    let (_, entry) = entries.iter().find(|(key, _)| key == "language")?;
    folder.subfolder(&entry.name)
}

/// `Translation::InitTranslations`: the language of the game itself and its translations, each
/// in its own folder.
fn find_languages(root: &View) -> (Language, Vec<Language>) {
    let mut default_language = Language::default();
    let mut languages = Vec::new();
    // Like the original this takes files for languages too
    for (_, Entry { name: folder, .. }) in root.list("").unwrap_or_default().iter() {
        let ini = read_ini(root, &format!("{folder}/Meta.ini"));
        let value = |name| {
            let value = ini.as_ref()?.get_string("Language", name)?;
            Some(String::from_utf8_lossy(value).into_owned())
        };
        let language = Language {
            folder: folder.clone(),
            name: value("Name").unwrap_or_else(|| folder.clone()),
            description: value("Description").unwrap_or_default(),
            term: value("Term").unwrap_or_default(),
            code: value("Code").unwrap_or_default(),
            has_built_in_font: value("Font")
                .is_some_and(|font| font.eq_ignore_ascii_case("builtin")),
        };
        if folder != "default" || ini.is_none() {
            languages.push(language);
            continue;
        }
        default_language.name = language.name;
        default_language.term = language.term;
        if !language.description.is_empty() {
            default_language.description = language.description;
        }
    }
    (default_language, languages)
}

/// `LoadDatabase`, for another language once more
pub fn load_database(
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
        if has("dynloader.dll") {
            config.patch_dynrpg = true;
            output::debug(format_args!(
                "This game uses DynRPG. Depending on the plugins used it will not run properly."
            ));
        }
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
