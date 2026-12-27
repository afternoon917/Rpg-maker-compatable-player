//! What belongs to a game: the project files, pictures, sounds and texts
//! (`FileFinder` and `FileExtGuesser`).

use std::io;
use std::rc::Rc;

use super::path;
use super::rtp::Rtp;
use super::save_folder::SaveFolder;
use super::stream::Stream;
use super::view::{View, is_archive_name};

const IMAGE: &[&str] = &[".bmp", ".png", ".xyz"];
const MUSIC: &[&str] = &[
    ".opus", ".oga", ".ogg", ".wav", ".mid", ".midi", ".mp3", ".mod", ".xm", ".s3m", ".it", ".wma",
];
const SOUND: &[&str] = &[
    ".opus", ".oga", ".ogg", ".wav", ".mp3", ".mod", ".xm", ".s3m", ".it", ".wma",
];
const FONT: &[&str] = &[
    ".fon", ".fnt", ".bdf", ".ttf", ".ttc", ".otf", ".woff2", ".woff",
];
/// A text may already have its ending in the name.
const TEXT: &[&str] = &[".txt", ".csv", ""];

/// The files a game uses while it runs. The names come from the database, without
/// an ending and often in another case.
///
/// `find` only knows the files of the game itself, `open` also those of the RTP. Both look into
/// the folder of the language first that the player has chosen.
#[derive(Clone, Debug)]
pub struct GameFiles {
    game: View,
    /// The endings of the files of the project
    pub extensions: Extensions,
    /// Has a folder for each language, `None` if the game has no translations.
    pub languages: Option<View>,
    /// The folder of the language now, `None` for that of the game itself
    pub language: Option<View>,
    rtp: Option<Rc<Rtp>>,
    /// The saved games
    pub save: SaveFolder,
}

impl GameFiles {
    pub fn new(game: View) -> Self {
        Self {
            save: SaveFolder::of_game(&game),
            game,
            extensions: Extensions::default(),
            languages: None,
            language: None,
            rtp: None,
        }
    }

    /// Without it, files of the RTP are missing if the game does not have them.
    pub fn set_rtp(&mut self, rtp: Rtp) {
        self.rtp = Some(Rc::new(rtp));
    }

    /// The folder of the game, for the files of the project.
    pub fn folder(&self) -> &View {
        &self.game
    }

    /// The folder of the language and that of the game, in the order in which they are asked
    fn folders(&self) -> impl Iterator<Item = &View> {
        self.language.iter().chain([&self.game])
    }

    fn find(&self, folder: &str, name: &str, extensions: &[&str]) -> Option<String> {
        let path = path::join(folder, name);
        self.folders()
            .find_map(|folder| folder.find(&path, extensions))
            .filter(|_| !path::leaves(&path))
    }

    /// Without the RTP
    fn open_in_folders(&self, path: &str, extensions: &[&str]) -> io::Result<(String, Stream)> {
        if let Some(language) = &self.language
            && let Ok(file) = language.open_with_name(path, extensions)
        {
            return Ok(file);
        }
        self.game.open_with_name(path, extensions)
    }

    fn open(&self, folder: &str, name: &str, extensions: &[&str]) -> io::Result<Stream> {
        Ok(self.open_with_name(folder, name, extensions)?.1)
    }

    /// Like `open_text` nothing outside of the folder of the game and of the RTP is opened: the
    /// commands and scripts of a game choose these names. The original does it.
    fn open_with_name(
        &self,
        folder: &str,
        name: &str,
        extensions: &[&str],
    ) -> io::Result<(String, Stream)> {
        if path::leaves(&path::join(folder, name)) {
            return Err(io::ErrorKind::NotFound.into());
        }
        let file = self.open_in_folders(&path::join(folder, name), extensions);
        match &self.rtp {
            Some(rtp) if file.is_err() => rtp.open(folder, name, extensions),
            _ => file,
        }
    }

    /// Path of a picture in a folder such as `ChipSet`.
    pub fn find_image(&self, folder: &str, name: &str) -> Option<String> {
        self.find(folder, name, IMAGE)
    }

    pub fn find_music(&self, name: &str) -> Option<String> {
        self.find("Music", name, MUSIC)
    }

    pub fn find_sound(&self, name: &str) -> Option<String> {
        self.find("Sound", name, SOUND)
    }

    pub fn find_font(&self, name: &str) -> Option<String> {
        self.find("Font", name, FONT)
    }

    pub fn open_image(&self, folder: &str, name: &str) -> io::Result<Stream> {
        Ok(self.open_image_with_name(folder, name)?.1)
    }

    /// Also gives the whole path of the file, see [`View::open_with_name`].
    pub fn open_image_with_name(&self, folder: &str, name: &str) -> io::Result<(String, Stream)> {
        self.open_with_fallback(folder, name, IMAGE)
    }

    /// `open_generic_with_fallback`: first in the folder with the saved games, where the game
    /// can have written files
    fn open_with_fallback(
        &self,
        folder: &str,
        name: &str,
        extensions: &[&str],
    ) -> io::Result<(String, Stream)> {
        if self.save.is_folder_of(&self.game) || path::leaves(&path::join(folder, name)) {
            return self.open_with_name(folder, name, extensions);
        }
        let saved = self.save.open_below(&path::join(folder, name), extensions);
        saved.or_else(|_| self.open_with_name(folder, name, extensions))
    }

    pub fn open_music(&self, name: &str) -> io::Result<Stream> {
        self.open("Music", name, MUSIC)
    }

    pub fn open_music_with_name(&self, name: &str) -> io::Result<(String, Stream)> {
        self.open_with_name("Music", name, MUSIC)
    }

    pub fn open_sound(&self, name: &str) -> io::Result<Stream> {
        self.open("Sound", name, SOUND)
    }

    pub fn open_sound_with_name(&self, name: &str) -> io::Result<(String, Stream)> {
        self.open_with_name("Sound", name, SOUND)
    }

    pub fn open_font(&self, name: &str) -> io::Result<Stream> {
        self.open("Font", name, FONT)
    }

    pub fn open_font_with_name(&self, name: &str) -> io::Result<(String, Stream)> {
        self.open_with_name("Font", name, FONT)
    }

    /// For names from commands of patches: nothing outside of the folders is opened. The one with
    /// the saved games comes first, where the game can have written files.
    pub fn open_text(&self, name: &str) -> io::Result<Stream> {
        let (path, has_left) = path::below(&path::join("Text", name));
        if has_left {
            return Err(io::ErrorKind::NotFound.into());
        }
        if !self.save.is_folder_of(&self.game)
            && let Ok((_, file)) = self.save.open_below(&path, TEXT)
        {
            return Ok(file);
        }
        match path.strip_prefix("Text/") {
            Some(name) => self.open("Text", name, TEXT),
            None => Ok(self.open_in_folders(&path, TEXT)?.1),
        }
    }
}

/// The program a game was made with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectType {
    Unknown,
    /// RPG Maker 2000 and 2003, and projects of EasyRPG.
    Supported,
    RpgMakerXp,
    RpgMakerVx,
    RpgMakerVxAce,
    RpgMakerMvMz,
    WolfRpgEditor,
    Encrypted2k3Maniacs,
    RpgMaker95,
    SimRpgMaker95,
}

impl ProjectType {
    /// The name shown to the player.
    pub fn name(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Supported => "Supported",
            Self::RpgMakerXp => "RPG Maker XP",
            Self::RpgMakerVx => "RPG Maker VX",
            Self::RpgMakerVxAce => "RPG Maker VX Ace",
            Self::RpgMakerMvMz => "RPG Maker MV/MZ",
            Self::WolfRpgEditor => "Wolf RPG Editor",
            Self::Encrypted2k3Maniacs => "Encrypted 2k3MP",
            Self::RpgMaker95 => "RPG Maker 95",
            Self::SimRpgMaker95 => "Sim RPG Maker 95",
        }
    }
}

/// Tells what kind of game is in a folder.
pub fn project_type(folder: &View) -> ProjectType {
    let has = |name| folder.find(name, &[]).is_some();
    let has_pattern = |pattern| folder.find_pattern(pattern).is_some();
    if is_valid_project(folder) {
        ProjectType::Supported
    } else if has_pattern("RGSS10??.dll") {
        ProjectType::RpgMakerXp
    } else if has_pattern("RGSS20??.dll") {
        ProjectType::RpgMakerVx
    } else if has_pattern("System/RGSS30?.dll") {
        ProjectType::RpgMakerVxAce
    } else if has("nw.dll") {
        ProjectType::RpgMakerMvMz
    } else if has("GuruGuruSMF4.dll") {
        ProjectType::WolfRpgEditor
    } else if has("RPG_RT.rs1") {
        ProjectType::Encrypted2k3Maniacs
    } else if has("SWNAME.DAT") && has("GEOLOGY.DAT") {
        ProjectType::SimRpgMaker95
    } else if has("SWNAME.DAT") && has_pattern("*.RPG") {
        ProjectType::RpgMaker95
    } else {
        ProjectType::Unknown
    }
}

/// Whether the engine can play the game in this folder.
pub fn is_valid_project(folder: &View) -> bool {
    is_rpg2k_project(folder) || is_easyrpg_project(folder) || guess_extensions(folder).is_some()
}

/// Whether the folder has the files of RPG Maker 2000 or 2003 with their usual names.
pub fn is_rpg2k_project(folder: &View) -> bool {
    has_both(folder, "RPG_RT.ldb", "RPG_RT.lmt")
}

/// Whether the folder has the files of the editor of EasyRPG.
pub fn is_easyrpg_project(folder: &View) -> bool {
    has_both(folder, "EASY_RT.edb", "EASY_RT.emt")
}

fn has_both(folder: &View, first: &str, second: &str) -> bool {
    folder.find(first, &[]).is_some() && folder.find(second, &[]).is_some()
}

/// Endings of the project files in games that have renamed them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extensions {
    pub database: String,
    pub map_tree: String,
}

impl Default for Extensions {
    fn default() -> Self {
        Self {
            database: "ldb".to_owned(),
            map_tree: "lmt".to_owned(),
        }
    }
}

/// Finds renamed project files: exactly two files `RPG_RT.???` besides the program
/// and its settings, the larger one is the database.
///
/// The original first asks its list of known games (`Meta`), which is missing here.
pub fn guess_extensions(folder: &View) -> Option<Extensions> {
    let mut found = Vec::new();
    for (key, entry) in folder.list("")?.iter() {
        let Some(extension) = key.strip_prefix("rpg_rt.").filter(|e| e.len() == 3) else {
            continue;
        };
        if entry.is_folder || extension == "exe" || extension == "ini" {
            continue;
        }
        let path = folder.find(&entry.name, &[]).unwrap_or_default();
        found.push((folder.file_size(&path), extension.to_owned()));
    }
    let [(first_size, first), (second_size, second)] = <[_; 2]>::try_from(found).ok()?;
    let (database, map_tree) = if first_size > second_size {
        (first, second)
    } else {
        (second, first)
    };
    Some(Extensions { database, map_tree })
}

/// Finds the ending of renamed maps: the first one that five files `Map0000.???`
/// have. To be used if the first map of the game is missing.
pub fn guess_map_extension(folder: &View) -> Option<String> {
    let mut counts: Vec<(&str, u32)> = Vec::new();
    let entries = folder.list("")?;
    for (key, entry) in entries.iter() {
        // The key has the form "map", five bytes of any kind, three for the ending.
        let extension = key.get(8..).filter(|extension| extension.len() == 3);
        let Some(extension) = extension.filter(|_| key.starts_with("map") && !entry.is_folder)
        else {
            continue;
        };
        let at = counts.iter().position(|(known, _)| *known == extension);
        let at = at.unwrap_or_else(|| {
            counts.push((extension, 0));
            counts.len() - 1
        });
        counts[at].1 += 1;
        if counts[at].1 == 5 {
            return Some(extension.to_owned());
        }
    }
    None
}

/// Whether the game was made with a late version of its RPG Maker (2000 from 1.50,
/// 2003 from 1.05), which has more events and plays MP3 files.
pub fn is_major_updated(folder: &View, is_2003: bool, is_japanese: bool) -> bool {
    const OFFICIAL_HARMONY: u64 = 473_600;
    let size = |name| folder.file_size(&folder.find(name, &[])?);
    // MP3 files tell nothing if somebody else added the support for them.
    if size("Harmony.dll").is_none_or(|size| size == OFFICIAL_HARMONY)
        && let Some(music) = folder.list("music")
        && music
            .iter()
            .any(|(key, entry)| !entry.is_folder && key.ends_with(".mp3"))
    {
        return true;
    }
    match size("RPG_RT.exe") {
        Some(size) => size > if is_2003 { 927_000 } else { 735_000 },
        // The usual versions: only games for 2000 from the west are old.
        None => is_2003 || is_japanese,
    }
}

/// Opens the only file or folder with the ending `.easyrpg`, if a game is in it.
pub fn open_easyrpg_archive(folder: &View) -> Option<View> {
    let entries = folder.list("")?;
    let mut names = entries.iter().map(|(_, entry)| &entry.name);
    let name = names.find(|name| name.ends_with(".easyrpg"))?;
    if names.any(|name| name.ends_with(".easyrpg")) {
        return None;
    }
    folder.enter(name).filter(is_valid_project)
}

/// A game found by `find_games`.
#[derive(Clone, Debug)]
pub struct Game {
    pub folder: View,
    pub kind: ProjectType,
}

/// Searches games in a folder and up to `levels` - 1 levels below it. Ends when
/// `limit` games are found.
pub fn find_games(folder: &View, levels: u32, limit: usize) -> Vec<Game> {
    let mut games = Vec::new();
    search_games(folder, folder, levels, limit, &mut games);
    games
}

fn search_games(top: &View, folder: &View, levels: u32, limit: usize, games: &mut Vec<Game>) {
    if levels == 0 || games.len() >= limit {
        return;
    }
    let kind = project_type(folder);
    if kind != ProjectType::Unknown {
        games.push(Game {
            folder: folder.clone(),
            kind,
        });
        return;
    }
    for (_, entry) in folder.list("").iter().flat_map(|entries| entries.iter()) {
        let next = if entry.is_folder {
            folder.subfolder(&entry.name)
        } else if is_archive_name(&entry.name) {
            // The original looks for the archive in the top folder, so one in a
            // folder below is only found if there is another one with its name.
            top.enter(&entry.name)
        } else {
            None
        };
        if let Some(next) = next {
            search_games(top, &next, levels - 1, limit, games);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Runs a test on a folder with empty files, and files of a given size.
    fn with_game(name: &str, files: &[(&str, u64)], test: impl FnOnce(&View)) {
        let folder = format!("easyrpg-game-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        for (file, size) in files {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::File::create(path).unwrap().set_len(*size).unwrap();
        }
        let view = View::disk(None).enter(folder.to_str().unwrap()).unwrap();
        test(&view);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn renamed_projects_are_found() {
        let maps = ["Map0001.pqr", "Map0002.pqr", "Map0003.pqr", "Map0004.pqr"];
        let mut files = vec![("RPG_RT.abc", 5), ("rpg_rt.XYZ", 90), ("RPG_RT.exe", 1)];
        files.extend(maps.map(|map| (map, 1)));
        with_game("renamed", &files, |view| {
            let extensions = guess_extensions(view).unwrap();
            assert_eq!(extensions.database, "xyz");
            assert_eq!(extensions.map_tree, "abc");
            assert_eq!(guess_map_extension(view), None);
            assert_eq!(project_type(view), ProjectType::Supported);
            assert!(!is_rpg2k_project(view));
        });
    }

    /// Commands of games choose these names.
    #[test]
    fn texts_never_leave_the_folders() {
        let folder = std::env::temp_dir().join(format!("easyrpg-texts-{}", std::process::id()));
        for (file, text) in [
            ("secret.txt", "secret"),
            ("game/secret.txt", "secret"),
            ("game/Text/a.txt", "of the game"),
            ("game/Text/b.csv", "table"),
            ("save/Text/A.txt", "saved"),
        ] {
            let path = folder.join("all").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let view = |name: &str| {
            let path = folder.join("all").join(name);
            View::disk(None).enter(path.to_str().unwrap()).unwrap()
        };
        let mut files = GameFiles::new(view("game"));
        let read = |files: &GameFiles, name: &str| {
            let bytes = files.open_text(name).ok()?.into_bytes().ok()?;
            String::from_utf8(bytes).ok()
        };
        assert_eq!(read(&files, "a").unwrap(), "of the game");
        files.save = SaveFolder::new(view("save"));
        // The saved one comes first.
        assert_eq!(read(&files, "a").unwrap(), "saved");
        assert_eq!(read(&files, "B").unwrap(), "table");
        assert_eq!(read(&files, "../secret").unwrap(), "secret");
        assert_eq!(read(&files, "../../secret"), None);

        let names = [
            "../../outside",
            "..\\..\\outside",
            "../../../../../../../tmp/outside",
            "/outside",
            "x://../../../outside",
            "../../x://../outside",
            "file:///outside",
            "a.txt/../../../outside",
            "..",
            "",
            "\0",
            "a\0/../../outside",
            "C:\\outside",
        ];
        fs::write(folder.join("outside.txt"), "outside").unwrap();
        for name in names {
            assert_ne!(read(&files, name).as_deref(), Some("outside"), "{name:?}");
            let path = path::join("Text", name) + ".txt";
            let _ = files.save.write_below(&path, b"written");
        }
        assert_eq!(fs::read(folder.join("outside.txt")).unwrap(), b"outside");
        for (place, count) in [("", 2), ("all", 3), ("all/game", 2)] {
            let entries = fs::read_dir(folder.join(place)).unwrap().count();
            assert_eq!(entries, count, "{place}");
        }
        assert!(files.save.write_below("Text/New/c.txt", b"new").is_ok());
        assert_eq!(read(&files, "new\\C").unwrap(), "new");
        // The original does not follow a link to another folder either
        #[cfg(unix)]
        {
            let link = folder.join("all/save/Text/New/Link");
            std::os::unix::fs::symlink(folder.join("all/game"), link).unwrap();
            files.save = SaveFolder::new(view("save"));
            assert!(files.save.write_below("Text/New/Link/d.txt", b"").is_err());
            assert!(!folder.join("all/game/d.txt").exists());
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn pictures_and_sounds_never_come_from_outside() {
        let files = [
            ("outside.png", 1),
            ("Music/outside.png", 1),
            ("game/top.png", 1),
            ("game/Picture/a.png", 1),
            ("game/Sound/b.wav", 1),
            ("save/Picture/c.png", 1),
        ];
        with_game("outside", &files, |view| {
            let mut game = GameFiles::new(view.enter("game").unwrap());
            for save in [None, Some("save")] {
                if let Some(folder) = save {
                    game.save = SaveFolder::new(view.enter(folder).unwrap());
                    assert!(game.open_image("Picture", "c").is_ok());
                }
                for inside in [
                    "a",
                    "../Picture/A",
                    "..\\Picture\\a",
                    "../top",
                    "x/../a",
                    "/a",
                ] {
                    assert!(game.open_image("Picture", inside).is_ok(), "{inside}");
                }
                assert!(game.open_image("Music", "../Sound/../top").is_ok());
                assert!(game.open_sound("..\\sound\\b").is_ok());
                let names = [
                    "../../outside",
                    "..\\..\\outside",
                    "../../game/Picture/../../outside",
                    "a\0/../../../outside",
                    "\0/../../../outside",
                    "../../save/Picture/c",
                ];
                for outside in names {
                    for folder in ["Picture", "."] {
                        assert!(game.open_image(folder, outside).is_err(), "{outside:?}");
                    }
                }
                for outside in ["../../../game/Sound/b", "..\\..\\game\\Sound\\b"] {
                    assert!(game.open_sound(outside).is_err() && game.open_music(outside).is_err());
                    assert_eq!(game.find_sound(outside), None);
                }
            }
        });
    }

    #[test]
    fn games_are_found_below_a_folder() {
        let files = [
            ("a/RPG_RT.ldb", 1),
            ("a/RPG_RT.lmt", 1),
            ("b/c/RGSS102E.dll", 1),
            ("b/d/e/RGSS102E.dll", 1),
        ];
        with_game("below", &files, |view| {
            let kinds: Vec<_> = find_games(view, 3, 5).iter().map(|g| g.kind).collect();
            assert_eq!(kinds, [ProjectType::Supported, ProjectType::RpgMakerXp]);
            assert_eq!(find_games(view, 3, 1).len(), 1);
        });
    }

    #[test]
    fn endings_are_tried_in_order() {
        let files = [("music/a.MP3", 1), ("music/a.ogg", 1), ("Text/b.csv", 1)];
        with_game("endings", &files, |view| {
            let game = GameFiles::new(view.clone());
            assert_eq!(game.find_music("A").as_deref(), Some("music/a.ogg"));
            assert_eq!(game.find_sound("a"), None);
            assert!(game.open_text("B").is_ok());
            assert!(game.open_text("b.CSV").is_ok());
        });
    }
}
