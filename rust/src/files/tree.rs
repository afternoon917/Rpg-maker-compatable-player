//! Search without regard to case, with a memory of the folders seen so far
//! (`DirectoryTree`).
//!
//! A folder is read once. Later changes are only seen after `Cache::clear`.

use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use super::path;
use crate::engine::output;
use crate::text::normalize;

/// Longer or deeper paths are not found. No game has them, and every level of a
/// missing folder needs a look at the one above.
pub const MAX_PATH: usize = 4096;
const MAX_LEVELS: usize = 200;

/// A file or folder in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_folder: bool,
}

/// Entries of a folder with their normalised names, sorted by these.
pub type Listing = Vec<(String, Entry)>;

/// Where the cache gets the folders from.
pub trait Source {
    fn exists(&self, path: &str) -> bool;
    fn is_folder(&self, path: &str) -> bool;
    /// The entries of a folder in any order, `None` if it cannot be read.
    fn read_folder(&self, path: &str) -> Option<Vec<Entry>>;
    /// Whether nothing is missing in the entries, so that they answer `exists`, too. On a phone
    /// it takes much longer to ask.
    fn lists_all(&self) -> bool;
}

#[derive(Clone, Debug)]
pub struct Folder {
    /// The path as it is written on the disk or in the archive.
    path: Rc<str>,
    pub entries: Rc<Listing>,
}

/// The folders seen so far, by normalised path.
#[derive(Debug, Default)]
pub struct Cache {
    folders: BTreeMap<String, Folder>,
    missing: HashSet<String>,
}

impl Cache {
    /// Like `folder` for a path that must be spelled right. Nothing else is asked for a new one.
    pub fn exact_folder(&mut self, source: &impl Source, path: &str) -> Option<Folder> {
        let key = normalize(path);
        match self.folders.get(&key) {
            Some(folder) => {
                (*folder.path == *path || source.is_folder(path)).then(|| folder.clone())
            }
            None if self.missing.contains(&key) => None,
            None => self.add(source, key, path),
        }
    }

    /// Reads a folder or takes it from the cache, `None` if there is no such folder.
    pub fn folder(&mut self, source: &impl Source, path: &str) -> Option<Folder> {
        let key = normalize(path);
        if let Some(folder) = self.folders.get(&key) {
            return Some(folder.clone());
        }
        if self.missing.contains(&key)
            || path.len() > MAX_PATH
            || path.matches('/').count() > MAX_LEVELS
        {
            return None;
        }

        let mut path = path.to_owned();
        let (parent, name) = path::split(&path);
        let is_known = source.lists_all().then(|| self.is_known(&parent, &name));
        if !is_known.flatten().unwrap_or_else(|| source.exists(&path)) {
            // Look into the folder above for the right spelling.
            let parent_key = normalize(&parent);
            if parent == path {
                self.missing.insert(parent_key);
                return None;
            }
            let Some(parent) = self.folder(source, &parent) else {
                self.missing.insert(parent_key);
                return None;
            };
            let name_key = normalize(&name);
            let Some(entry) = find(&parent.entries, &name_key) else {
                self.missing.insert(path::join(&parent_key, &name_key));
                return None;
            };
            path = path::join(&parent.path, &entry.name);
        }

        let folder = self.add(source, key, &path);
        if folder.is_none() {
            self.missing.insert(normalize(&path));
        }
        folder
    }

    /// Whether something is in a folder, if this was read before.
    fn is_known(&self, folder: &str, name: &str) -> Option<bool> {
        let above = self.folders.get(&normalize(folder))?;
        if *above.path != *folder || matches!(name, "" | "." | "..") {
            return None;
        }
        let key = normalize(name);
        let same = above.entries[start_of(&above.entries, &key)..].iter();
        let mut same = same.take_while(|(other, _)| *other == key);
        Some(same.any(|(_, entry)| entry.name == name))
    }

    fn add(&mut self, source: &impl Source, key: String, path: &str) -> Option<Folder> {
        let entries = source.read_folder(path)?;
        let mut entries: Listing = entries
            .into_iter()
            .map(|entry| (normalize(&entry.name), entry))
            .collect();
        // Names that differ only in case keep the order of the source. In the
        // original their order is not defined in folders with over 16 entries.
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for pair in entries.windows(2) {
            if pair[0].0 == pair[1].0 && pair[1].1.is_folder {
                output::warning(format_args!(
                    "The folder \"{}\" exists twice.",
                    pair[1].1.name
                ));
                output::warning(format_args!(
                    "This can lead to file not found errors. Merge the directories manually in a \
                     file browser."
                ));
            }
        }
        let folder = Folder {
            path: path.into(),
            entries: Rc::new(entries),
        };
        self.folders.insert(key, folder.clone());
        Some(folder)
    }

    /// Searches a file and returns its path in the right spelling. The endings in
    /// `extensions` are tried one after the other, none stands for the plain name.
    pub fn find_file(
        &mut self,
        source: &impl Source,
        path: &str,
        extensions: &[&str],
    ) -> Option<String> {
        let (folder, name) = path::split(&path::canonical(path));
        let folder = self.folder(source, &folder)?;
        let mut key = normalize(&name);
        let length = key.len();
        let plain = [""];
        let extensions = if extensions.is_empty() {
            &plain
        } else {
            extensions
        };
        let entry = extensions.iter().find_map(|extension| {
            key.truncate(length);
            key.push_str(extension);
            find(&folder.entries, &key).filter(|entry| !entry.is_folder)
        })?;
        Some(path::join(&folder.path, &entry.name))
    }

    /// Searches the first file that matches a pattern, see `matches`.
    pub fn find_pattern(&mut self, source: &impl Source, path: &str) -> Option<String> {
        let (folder, pattern) = path::split(&path::canonical(path));
        let entries = self.folder(source, &folder)?.entries;
        let pattern = normalize(&pattern);
        let (_, entry) = entries.iter().find(|(key, _)| matches(&pattern, key))?;
        if entry.is_folder {
            return None;
        }
        // The original takes the folder for a pattern, too. So a folder with a
        // '?' in its name can be mistaken for another one that was seen before.
        let folder_key = normalize(&folder);
        let mut folders = self.folders.iter();
        let (_, folder) = folders.find(|(key, _)| matches(&folder_key, key))?;
        Some(path::join(&folder.path, &entry.name))
    }

    /// Forgets what is known about a folder, but not about the folders in it. An
    /// empty path clears everything.
    pub fn clear(&mut self, path: &str) {
        if path.is_empty() {
            self.folders.clear();
            self.missing.clear();
            return;
        }
        self.folders.remove(&normalize(path));
        // The original compares with the path itself, not with the normalised one.
        self.missing.retain(|key| !key.starts_with(path));
    }

    /// A folder was made, and those on the way to it.
    pub fn add_folder(&mut self, path: &str) {
        let made = path::prefixes(path);
        for path in made.iter().map(String::as_str).chain([""]) {
            let key = normalize(path);
            self.folders.remove(&key);
            self.missing.remove(&key);
        }
    }
}

/// Where the first entry with this name is, or would be
fn start_of(entries: &Listing, key: &str) -> usize {
    entries.partition_point(|(name, _)| name.as_str() < key)
}

fn find<'a>(entries: &'a Listing, key: &str) -> Option<&'a Entry> {
    let (name, entry) = entries.get(start_of(entries, key))?;
    (name == key).then_some(entry)
}

/// `*` at the start or at the end of the pattern, not at both, stands for any
/// text. `?` stands for one byte, but only in patterns without `*`.
fn matches(pattern: &str, text: &str) -> bool {
    let start = pattern.strip_prefix('*');
    let end = pattern.strip_suffix('*');
    if (start.is_some() || end.is_some()) && !text.is_empty() {
        return start.is_some_and(|rest| text.ends_with(rest))
            || end.is_some_and(|rest| text.starts_with(rest));
    }
    pattern.len() == text.len()
        && pattern
            .bytes()
            .zip(text.bytes())
            .all(|(p, t)| p == b'?' || p == t)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Paths of files; every folder above them exists, too.
    struct Paths {
        paths: Vec<&'static str>,
        reads: Cell<u32>,
    }

    impl Source for Paths {
        fn exists(&self, path: &str) -> bool {
            let folder = format!("{path}/");
            path.is_empty()
                || self
                    .paths
                    .iter()
                    .any(|&p| p == path || p.starts_with(&folder))
        }

        fn is_folder(&self, path: &str) -> bool {
            self.exists(path) && !self.paths.contains(&path)
        }

        fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
            self.reads.set(self.reads.get() + 1);
            let prefix = if path.is_empty() {
                String::new()
            } else {
                format!("{path}/")
            };
            let mut entries: Vec<Entry> = Vec::new();
            for rest in self.paths.iter().filter_map(|p| p.strip_prefix(&prefix)) {
                let (name, is_folder) = match rest.split_once('/') {
                    Some((name, _)) => (name.to_owned(), true),
                    None => (rest.to_owned(), false),
                };
                if !entries.iter().any(|e| e.name == name) {
                    entries.push(Entry { name, is_folder });
                }
            }
            (!entries.is_empty()).then_some(entries)
        }

        fn lists_all(&self) -> bool {
            true
        }
    }

    fn game() -> Paths {
        Paths {
            paths: vec!["Game/Picture/Title.PNG", "Game/RPG_RT.ldb", "Game/A.png/x"],
            reads: Cell::new(0),
        }
    }

    #[test]
    fn finds_without_case_and_reads_once() {
        let (source, mut cache) = (game(), Cache::default());
        for _ in 0..3 {
            let found = cache.find_file(&source, "GAME\\picture\\TITLE", &[".bmp", ".png"]);
            assert_eq!(found.as_deref(), Some("Game/Picture/Title.PNG"));
            assert_eq!(cache.find_file(&source, "game/Sound/x", &[]), None);
        }
        assert_eq!(source.reads.get(), 3);
        assert_eq!(cache.find_file(&source, "game/a", &[".png"]), None);
    }

    #[test]
    fn exact_folders() {
        let (source, mut cache) = (game(), Cache::default());
        assert!(cache.exact_folder(&source, "game").is_none());
        assert!(cache.exact_folder(&source, "Game").is_some());
        assert!(cache.exact_folder(&source, "game").is_none());
        assert_eq!(source.reads.get(), 2);
        assert!(cache.folder(&source, "game").is_some());
    }

    #[test]
    fn new_files_are_seen_after_clear() {
        let (mut source, mut cache) = (game(), Cache::default());
        assert_eq!(cache.find_file(&source, "Game/Save01.lsd", &[]), None);
        source.paths.push("Game/Save01.lsd");
        assert_eq!(cache.find_file(&source, "Game/Save01.lsd", &[]), None);
        cache.clear("game");
        let found = cache.find_file(&source, "Game/save01.lsd", &[]);
        assert_eq!(found.as_deref(), Some("Game/Save01.lsd"));
    }

    #[test]
    fn patterns() {
        assert!(matches("rgss10??.dll", "rgss102e.dll"));
        assert!(!matches("rgss10??.dll", "rgss102.dll"));
        assert!(matches("*.rpg", "game.rpg"));
        assert!(!matches("*b*", "abc"));
        assert!(matches("", ""));
        assert!(!matches("*", ""));
        let (source, mut cache) = (game(), Cache::default());
        let found = cache.find_pattern(&source, "game/*.LDB");
        assert_eq!(found.as_deref(), Some("Game/RPG_RT.ldb"));
    }
}
