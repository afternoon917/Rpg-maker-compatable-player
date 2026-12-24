//! What the list shows of the games in a folder.

use easyrpg::files::{self, Game, ProjectType, View};
use easyrpg::text::{Encoding, Ini, detect};

use crate::title_picture;

/// Folders in folders that are searched, and games that are found there
const LEVELS: u32 = 3;
const MAX_GAMES: usize = 5;

/// A game in the list
#[derive(Debug, PartialEq, Eq)]
pub struct Listed {
    pub kind: ProjectType,
    /// Name of its folder or archive
    pub folder_name: String,
    /// `None` if the engine cannot play it
    pub playable: Option<Playable>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Playable {
    /// The value of `--project-path`
    pub path: String,
    /// For a game in an archive a folder for its saved games, below that of the app. Else they
    /// are with the game, and this is empty.
    pub save_folder: String,
    /// An image file
    pub picture: Option<Vec<u8>>,
    /// The title of `RPG_RT.ini` as it is written there, see [`decode_title`]
    pub title: Option<Vec<u8>>,
}

/// The games in a folder or an archive that is called `name` in the games folder. A game with
/// a damaged database is left out.
pub fn list(top: &View, name: &str) -> Vec<Listed> {
    let games = files::find_games(top, LEVELS, MAX_GAMES);
    let is_only_one = games.len() == 1;
    let games = games
        .iter()
        .filter_map(|game| read(top, name, game, is_only_one));
    games.collect()
}

fn read(top: &View, name: &str, game: &Game, is_only_one: bool) -> Option<Listed> {
    let folder = &game.folder;
    let (top, path) = (top.full_path(), folder.full_path());
    let folder_name = match path.rsplit('/').next() {
        Some(folder_name) if !(is_only_one && path == top) => folder_name.to_owned(),
        _ => name.to_owned(),
    };
    if game.kind != ProjectType::Supported {
        return Some(Listed {
            kind: game.kind,
            folder_name,
            playable: None,
        });
    }
    let mut save_folder = String::new();
    if folder.archive().is_some() {
        let name = name.rsplit_once('.').map_or(name, |(name, _)| name);
        let below = path.strip_prefix(&top).filter(|_| !is_only_one);
        save_folder = [name, below.unwrap_or_default()].concat().replace('/', "_");
    }
    let picture = title_picture::find(folder)?;
    Some(Listed {
        kind: game.kind,
        folder_name,
        playable: Some(Playable {
            path,
            save_folder,
            picture,
            title: read_title(folder),
        }),
    })
}

fn read_title(folder: &View) -> Option<Vec<u8>> {
    let ini = folder.open("RPG_RT.ini", &[]).ok()?.into_bytes().ok()?;
    let ini = Ini::parse(&ini);
    let title = ini.get_string("RPG_RT", "GameTitle");
    title.filter(|_| ini.error_line() == 0).map(<[u8]>::to_vec)
}

/// `reencodeTitle`: `encoding` is the number of a code page or `auto`.
pub fn decode_title(title: &[u8], encoding: &str) -> String {
    let encoding = match encoding {
        "auto" => { detect::detect_encodings(title).into_iter() }.find_map(Encoding::for_name),
        name => Encoding::for_name(name),
    };
    match encoding {
        Some(encoding) => encoding.decode(title),
        None => String::from_utf8_lossy(title).into_owned(),
    }
}
