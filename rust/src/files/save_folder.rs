//! Where the saved games are: `FileFinder::Save`.

use std::fs::File;
use std::io;

use super::path;
use super::stream::Stream;
use super::view::View;
use crate::text::normalize;

/// The folder of the game, another one that the player has chosen or, for a game in an archive,
/// one beside the archive.
#[derive(Clone, Debug)]
pub struct SaveFolder {
    /// The folder with the archive or, with an empty `path`, the folder itself
    parent: View,
    /// Empty or `game.zip.save/Folder/In/The/Archive`. It is not made before something is
    /// written. The original makes it at the start, and a game in a place where nothing can be
    /// written cannot be played at all.
    path: String,
}

impl SaveFolder {
    /// For a game in this folder, if the player has not chosen another one for the saved games.
    pub fn of_game(folder: &View) -> Self {
        match folder.archive() {
            None => Self::new(folder.clone()),
            Some((parent, archive, path)) => Self {
                parent,
                path: path::join(&format!("{archive}.save"), &path),
            },
        }
    }

    /// Not for a folder in an archive: there nothing can be written.
    pub fn new(folder: View) -> Self {
        Self {
            parent: folder,
            path: String::new(),
        }
    }

    /// `None` as long as nothing was saved in a new folder.
    fn view(&self) -> Option<View> {
        match self.path.as_str() {
            "" => Some(self.parent.clone()),
            path => self.parent.subfolder(path),
        }
    }

    /// The name of a file as it is written there, for a name in any case.
    ///
    /// Of `Save01.lsd` and `save01.LSD` it is always the same one. The original takes the one
    /// that the folder lists first. This can be another one after each writing, because the file
    /// is replaced here, and then the older saved game would come back.
    pub fn find(&self, name: &str) -> Option<String> {
        let entries = self.view()?.list("")?;
        let key = normalize(name);
        let files = entries
            .iter()
            .filter(|(k, file)| *k == key && !file.is_folder);
        let names = files.map(|(_, file)| &file.name);
        names.min_by_key(|found| (*found != name, *found)).cloned()
    }

    pub fn open(&self, name: &str) -> io::Result<Stream> {
        let name = self.find(name).ok_or(io::ErrorKind::NotFound)?;
        let folder = self.view().ok_or(io::ErrorKind::NotFound)?;
        folder.open_exact(&name)
    }

    /// The folder, which is made now if it is missing
    fn view_to_write(&self) -> io::Result<View> {
        if self.view().is_none() {
            self.parent.make_folder(&self.path)?;
        }
        Ok(self.view().ok_or(io::ErrorKind::NotFound)?)
    }

    /// Writes a whole file. If this fails, the old one is still there.
    pub fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let folder = self.view_to_write()?;
        let found = self.find(name);
        folder.write(found.as_deref().unwrap_or(name), bytes)
    }

    /// Whether the game itself is in this folder (`shared_game_and_save_directory`).
    pub fn is_folder_of(&self, game: &View) -> bool {
        self.path.is_empty() && self.parent.full_path() == game.full_path()
    }

    /// Opens a file in a folder below, which a command of a patch has written there. Also gives
    /// its whole path, see [`View::open_with_name`].
    pub fn open_below(&self, path: &str, extensions: &[&str]) -> io::Result<(String, Stream)> {
        let folder = self.view().ok_or(io::ErrorKind::NotFound)?;
        folder.open_with_name(path, extensions)
    }

    /// `FileFinder::OpenWrite`: writes a file in a folder below, which is made if it is missing.
    /// Nothing outside of the folder of the saved games is written.
    pub fn write_below(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let view = self.view_to_write()?;
        let (path, _) = path::below(path);
        if let Some(found) = view.find(&path, &[]) {
            return view.write(&found, bytes);
        }
        let (folder, name) = path::split(&path);
        let mut place = String::new();
        for part in folder.split('/').filter(|part| !part.is_empty()) {
            // A folder that is there keeps its spelling, so that the file is found again.
            let list = view.list(&place);
            let key = normalize(part);
            let found = list.iter().flat_map(|list| list.iter());
            let mut found = found.filter(|(k, _)| *k == key).map(|(_, entry)| entry);
            let folder = found.clone().find(|entry| entry.is_folder);
            if folder.is_none() && found.any(|entry| entry.name == part) {
                // Also a symbolic link to a folder, which can be outside of this one
                return Err(io::ErrorKind::NotADirectory.into());
            }
            place = path::join(&place, folder.map_or(part, |entry| &entry.name));
        }
        if !place.is_empty() {
            view.make_folder(&place)?;
        }
        view.write(&path::join(&place, &name), bytes)
    }

    /// Makes a file anew in a folder there, to write more and more into it.
    pub fn create_in_folder(&self, folder: &str, name: &str) -> io::Result<File> {
        let view = self.view_to_write()?;
        view.make_folder(folder)?;
        let path = path::join(folder, name);
        view.write(&path, b"")?;
        view.append(&path)
    }

    /// `HasSavegame`: one of the first 15 is there.
    pub fn has_savegame(&self) -> bool {
        (1..=15).any(|number| self.find(&savegame_name(number)).is_some())
    }
}

/// `Save01.lsd` and so on
pub fn savegame_name(number: i32) -> String {
    format!("Save{number:02}.lsd")
}
