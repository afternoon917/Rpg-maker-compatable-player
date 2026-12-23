//! Files and folders of an archive.

use std::collections::BTreeMap;

use super::path;
use super::tree::{Entry, MAX_PATH};
use crate::text::Encoding;
use crate::text::detect::detect_encodings;

/// The encoding of the names in an archive: what the first ten that are not ASCII look
/// like. `None` stands for UTF-8.
pub fn detect_encoding(names: impl Iterator<Item = Vec<u8>>) -> Option<Encoding> {
    let names = names.filter(|name| !name.is_ascii()).take(10);
    let names: Vec<u8> = names.flatten().collect();
    let encodings = detect_encodings(&names);
    let mut encodings = encodings.iter().filter_map(|name| Encoding::for_name(name));
    encodings.next().filter(|encoding| !encoding.is_utf8())
}

/// More folders are ignored. No game has as many, and without a limit a small archive
/// could fill the memory.
const MAX_FOLDERS: usize = 1 << 16;

/// The paths in an archive. They are compared exactly; ignoring case is the job of
/// `tree::Cache`.
#[derive(Debug)]
pub struct Contents<F> {
    /// `None` stands for a folder, "" is the top folder.
    entries: BTreeMap<String, Option<F>>,
    folders: usize,
}

impl<F> Contents<F> {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::from([(String::new(), None)]),
            folders: 1,
        }
    }

    /// Adds a folder and the folders above it. It hides a file with the same name.
    ///
    /// Slashes at the start are ignored. The original never returns from an
    /// archive with such a name.
    pub fn add_folder(&mut self, path: &str) {
        let mut path = path.trim_start_matches('/').to_owned();
        while path.len() <= MAX_PATH && self.folders < MAX_FOLDERS {
            let above = path::split(&path).0;
            if let Some(None) = self.entries.insert(path, None) {
                return;
            }
            self.folders += 1;
            path = above;
        }
    }

    /// Adds a file and the folders above it. The last of several files with the
    /// same name counts.
    pub fn add_file(&mut self, path: &str, file: F) {
        let path = path.trim_start_matches('/');
        if path.len() > MAX_PATH {
            return;
        }
        if !self.is_folder(path) {
            self.entries.insert(path.to_owned(), Some(file));
        }
        self.add_folder(&path::split(path).0);
    }

    pub fn is_folder(&self, path: &str) -> bool {
        matches!(self.entries.get(path), Some(None))
    }

    /// Looks up a file by its path as it is written in the archive.
    pub fn file(&self, path: &str) -> Option<&F> {
        self.entries.get(path)?.as_ref()
    }

    /// The entries of a folder, `None` if there is no such folder.
    pub fn list(&self, path: &str) -> Option<Vec<Entry>> {
        let entry = |(name, file): (&str, &Option<F>)| Entry {
            name: name.to_owned(),
            is_folder: file.is_none(),
        };
        self.is_folder(path).then(|| {
            children(&self.entries, &inner_path(path))
                .map(entry)
                .collect()
        })
    }
}

/// The names and values of what is directly in a folder. Empty names are left out.
pub fn children<'a, V>(
    paths: &'a BTreeMap<String, V>,
    folder: &str,
) -> impl Iterator<Item = (&'a str, &'a V)> {
    let mut start = folder.to_owned();
    if !start.is_empty() && !start.ends_with('/') {
        start.push('/');
    }
    paths
        .range(start.clone()..)
        .map_while(move |(path, value)| Some((path.strip_prefix(&start)?, value)))
        .filter(|(name, _)| !name.is_empty() && !name.contains('/'))
}

/// The name of a folder under which its entries are searched (`normalize_path`).
///
/// The original cuts a dot at the start, so a folder such as ".data" shows the
/// entries of "data", or none.
pub fn inner_path(path: &str) -> String {
    if matches!(path, "" | "." | "/") {
        return String::new();
    }
    let path = path::canonical(path);
    let path = path.strip_prefix('.').unwrap_or(&path);
    path.strip_prefix('/').unwrap_or(path).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(contents: &Contents<u8>, path: &str) -> Vec<String> {
        let entries = contents.list(path).unwrap().into_iter();
        entries
            .map(|e| if e.is_folder { e.name + "/" } else { e.name })
            .collect()
    }

    #[test]
    fn folders_come_from_the_names_of_files() {
        let mut contents = Contents::new();
        contents.add_file("b/c/d", 1);
        contents.add_file("b/a", 2);
        contents.add_file("/b/a", 3);
        contents.add_file("b!", 4);
        contents.add_folder("e");
        assert_eq!(names(&contents, ""), ["b/", "b!", "e/"]);
        assert_eq!(names(&contents, "b"), ["a", "c/"]);
        assert_eq!(contents.file("b/a"), Some(&3));
        assert_eq!(contents.file("b/c"), None);
        assert!(contents.is_folder("b/c"));
        assert!(!contents.is_folder("b/"));
        assert!(contents.list("b/a").is_none());
    }

    #[test]
    fn a_folder_hides_a_file() {
        let mut contents = Contents::new();
        contents.add_file("a", 1);
        contents.add_file("a/b", 2);
        contents.add_file("a", 3);
        assert_eq!(names(&contents, ""), ["a/"]);
        assert_eq!(names(&contents, "a"), ["b"]);
    }

    #[test]
    fn back_slashes_stay_but_make_folders() {
        let mut contents = Contents::new();
        contents.add_folder("a\\b/c");
        assert_eq!(names(&contents, ""), ["a/"]);
        assert_eq!(names(&contents, "a"), ["b/"]);
        assert!(!contents.is_folder("a\\b"));
        assert!(contents.is_folder("a\\b/c"));
    }

    #[test]
    fn very_deep_names_have_a_limit() {
        let mut contents = Contents::new();
        contents.add_file(&"a/".repeat(30000), 1);
        assert_eq!(contents.folders, 1);
        for number in 0..100 {
            contents.add_file(&format!("{number}{}", "/a".repeat(2000)), 1);
        }
        assert_eq!(contents.folders, MAX_FOLDERS);
    }

    #[test]
    fn inner_path_loses_a_dot() {
        assert_eq!(inner_path("."), "");
        assert_eq!(inner_path(".data/x"), "data/x");
        assert_eq!(inner_path("a/../b"), "b");
    }
}
