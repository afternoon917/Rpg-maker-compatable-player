//! The languages of a game: `src/translation.cpp`. Each has a folder in `Language` with its own
//! files and with texts that take the place of those of the game.
//!
//! The texts of the database, of the map tree and of common events and battles change when the
//! language is chosen, those of a map when it is loaded. What is on the screen or runs stays.

mod commands;
mod po;

use std::collections::HashMap;

use super::game::Game;
use super::scene::SceneKind;
use super::{file_font, map, output, system};
use crate::files::{Stream, View, path};
use crate::lcf::{self, Database, EventCommand, TreeMap};
use crate::setup;
use crate::text::{normalize, read_utf8};
use po::Dictionary;

/// `Player::translation`, as far as it is still needed after a language was chosen. Which one it
/// is says `Env::language`.
#[derive(Default)]
pub struct Translation {
    /// By the name of the file, such as `map0001.po`
    maps: HashMap<String, Dictionary>,
}

/// The files of a language besides those of the maps, `None` for one that is missing
#[derive(Default)]
struct Texts {
    /// `sys`
    database: Option<Dictionary>,
    battle: Option<Dictionary>,
    common: Option<Dictionary>,
    map_names: Option<Dictionary>,
}

/// Bytes that the translations of one map or of one file of the project can add, together with the
/// commands that are read more than once for them. The original has no limit, but a text of a small
/// file can stand in the place of any number of others.
const MAX_ADDED: usize = 1 << 28;

/// `Dictionary::TranslateString`
struct Lookup<'a> {
    dictionary: &'a Dictionary,
    room: usize,
}

impl<'a> Lookup<'a> {
    fn new(dictionary: &'a Dictionary) -> Self {
        Self {
            dictionary,
            room: MAX_ADDED,
        }
    }

    fn find(&mut self, context: &str, original: &str) -> Option<&'a [u8]> {
        let text = self.dictionary.find(context, original)?;
        // Each line can become a command
        let lines = text.iter().filter(|&&byte| byte == b'\n').count() + 1;
        self.spend(text.len() + lines * size_of::<EventCommand>())?;
        Some(text)
    }

    /// `None` if there is not so much room. Then there is none for anything else, too.
    fn spend(&mut self, size: usize) -> Option<()> {
        let room = self.room.checked_sub(size);
        self.room = room.unwrap_or(0);
        room.map(|_| ())
    }

    fn replace(&mut self, context: &str, text: &mut String) -> bool {
        let translation = self.find(context, text);
        if let Some(translation) = translation {
            *text = read_utf8(translation);
        }
        translation.is_some()
    }
}

/// `SelectLanguage`: `folder` is that of the language, empty for the language of the game itself.
/// Everything stays as it is if there is no such one. In a file with an error that is an error of
/// the game.
pub fn select_language(game: &mut Game, folder: &str) {
    let name = if folder.is_empty() {
        "<Default>"
    } else {
        folder
    };
    output::debug(format_args!("Changing language to: '{name}'"));
    game.images.forget_requests();
    if let Err(error) = change_language(game, folder) {
        game.error(format_args!("{error}"));
    }
}

fn change_language(game: &mut Game, folder: &str) -> Result<(), String> {
    let mut texts = Texts::default();
    if folder.is_empty() {
        game.translation = Translation::default();
        game.files.language = None;
        game.env.language = None;
    } else {
        let Some(root) = &game.files.languages else {
            output::warning(format_args!(
                "Cannot load translation. 'Language' folder does not exist"
            ));
            return Ok(());
        };
        // The folder is found without regard to case. The original then ends for a name in
        // another case, because it looks for exactly this one in its list.
        let languages = &game.env.languages;
        let key = normalize(folder);
        let language = { languages.iter().find(|language| language.folder == folder) }
            .or_else(|| (languages.iter()).find(|language| normalize(&language.folder) == key));
        let found =
            language.and_then(|language| Some((language, root.subfolder(&language.folder)?)));
        let Some((language, view)) = found else {
            output::warning(format_args!(
                "Translation for '{folder}' does not appear to exist"
            ));
            return Ok(());
        };
        let language = language.clone();
        (texts, game.translation) = read_texts(&view, &game.files.folder().full_path())?;
        game.files.language = Some(view);
        game.env.language = Some(language);
    }

    let files = &game.files;
    let encoding = game.env.encoding;
    let (mut db, mut tree) = setup::load_database(files.folder(), &files.extensions, encoding)?;
    match &game.env.language {
        Some(language) if language.has_built_in_font => file_font::reset(game),
        _ => file_font::load(game),
    }
    texts.rewrite(&mut db, &mut tree);
    game.env.set_database(db);
    game.env.tree = tree.into();
    // The original gives its window the title of the game in this language here
    game.images.clear();
    on_translation_changed(game);
    Ok(())
}

/// `ParseLanguageFiles`
fn read_texts(folder: &View, game_path: &str) -> Result<(Texts, Translation), String> {
    let mut texts = Texts::default();
    let mut translation = Translation::default();
    for (key, entry) in folder.list("").unwrap_or_default().iter() {
        if entry.is_folder || !key.ends_with(".po") {
            continue;
        }
        let file = folder.open_exact(&entry.name).and_then(Stream::into_bytes);
        let name = folder.name_of(&entry.name);
        let name = path::inside(game_path, &name);
        let dictionary = file.map_or(Ok(Dictionary::default()), |bytes| {
            Dictionary::read(&bytes, name)
        })?;
        let place = match key.as_str() {
            "rpg_rt.ldb.po" => &mut texts.database,
            "rpg_rt.ldb.battle.po" => &mut texts.battle,
            "rpg_rt.ldb.common.po" => &mut texts.common,
            "rpg_rt.lmt.po" => &mut texts.map_names,
            _ => {
                translation.maps.insert(key.clone(), dictionary);
                continue;
            }
        };
        *place = Some(dictionary);
    }
    let count = |file: &Option<_>| i32::from(file.is_some());
    // Sic: battle and common are the other way round
    output::debug(format_args!(
        "Translation loaded {} sys, {} common, {} battle, and {} map .po files",
        count(&texts.database),
        count(&texts.battle),
        count(&texts.common),
        translation.maps.len()
    ));
    Ok((texts, translation))
}

impl Texts {
    fn rewrite(&self, db: &mut Database, tree: &mut TreeMap) {
        if let Some(dictionary) = &self.database {
            rewrite_database(&mut Lookup::new(dictionary), db);
        }
        if let Some(dictionary) = &self.map_names {
            let mut lookup = Lookup::new(dictionary);
            for map in &mut tree.maps {
                lookup.replace("", &mut map.name);
            }
        }
        if let Some(dictionary) = &self.battle {
            let mut lookup = Lookup::new(dictionary);
            for page in db.troops.iter_mut().flat_map(|troop| &mut troop.pages) {
                commands::rewrite(&mut lookup, &mut page.event_commands);
            }
        }
        if let Some(dictionary) = &self.common {
            let mut lookup = Lookup::new(dictionary);
            for event in &mut db.commonevents {
                commands::rewrite(&mut lookup, &mut event.event_commands);
            }
        }
    }
}

/// `RewriteDatabase`: a context such as `actors.name`, else none. The original also wants to know
/// `actors.1.name`, but asks the field for its place in a list and not the entry, so that it never
/// looks for this.
fn rewrite_database(lookup: &mut Lookup, db: &mut Database) {
    let mut context = String::new();
    db.each_text(&mut |list, field, text| {
        context.clear();
        context.extend([list, ".", field]);
        let _ = lookup.replace(&context, text) || lookup.replace("", text);
    });
}

/// `TranslateMapMessages`, for a map that was just loaded
pub fn rewrite_map(game: &Game, map_id: i32, map: &mut lcf::Map) {
    let maps = &game.translation.maps;
    if maps.is_empty() {
        return;
    }
    if let Some(dictionary) = maps.get(&format!("map{:0>4}.po", map_id.to_string())) {
        let mut lookup = Lookup::new(dictionary);
        for page in map.events.iter_mut().flat_map(|event| &mut event.pages) {
            commands::rewrite(&mut lookup, &mut page.event_commands);
        }
    }
}

/// `Scene::OnTranslationChanged` of the logo and of the list of languages, the only scenes that
/// change it
fn on_translation_changed(game: &mut Game) {
    if game.scenes.current() == SceneKind::Language {
        system::reload_system_graphic(game);
    }
    if let Some(window) = &mut game.message.window {
        window.page_font.follow_language(&game.env);
    }
    map::on_translation_changed(game);
}
