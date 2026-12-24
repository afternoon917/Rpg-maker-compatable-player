//! TAR archives. Only files and folders of the format "ustar" are known, anything else
//! makes the archive invalid.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::{self, Cursor, Read, Seek, SeekFrom};

use super::archive::children;
use super::stream::{Stream, check_size};
use super::tree::Entry;
use super::view::View;
use crate::engine::output;

const BLOCK: usize = 512;

/// No game has as many files and folders. A small archive can name far more folders
/// than it has blocks.
const MAX_ENTRIES: usize = 1 << 20;

#[derive(Debug)]
pub struct Tar {
    stream: RefCell<Stream>,
    entries: Entries,
    /// The original never resets the error of its stream. So nothing can be read from
    /// an archive without an end, or after a file that is cut off.
    failed: Cell<bool>,
}

/// Exact paths, `None` stands for a folder, "" is the top folder.
type Entries = BTreeMap<String, Option<Location>>;

/// Where a file is in the archive.
#[derive(Debug)]
struct Location {
    offset: u64,
    size: u64,
}

impl Tar {
    /// Reads the list of files, `None` if this is not a TAR archive. Any file that is
    /// smaller than a block is taken for an archive without files.
    pub fn open(folder: &View, name: &str) -> Option<Self> {
        let mut stream = folder.open_exact(name).ok()?;
        let mut entries = Entries::from([(String::new(), None)]);
        let mut block = [0; BLOCK];
        let mut offset = 0;
        // Two empty blocks are the end.
        let mut empty = 0;
        while empty < 2 && stream.read_exact(&mut block).is_ok() {
            offset += BLOCK as u64;
            if block == [0; BLOCK] {
                empty += 1;
                continue;
            }
            empty = 0;
            let (path, size) = parse(&block)?;
            let file = size.map(|size| Location { offset, size });
            add(&mut entries, &path, file)?;
            if entries.len() > MAX_ENTRIES {
                return None;
            }
            let skipped = size.unwrap_or(0).next_multiple_of(BLOCK as u64);
            offset += skipped;
            stream.skip(skipped).ok()?;
        }
        if empty < 2 {
            output::warning(format_args!("TarFilesystem: tar file has no terminator"));
        }
        Some(Self {
            stream: RefCell::new(stream),
            entries,
            failed: Cell::new(empty < 2),
        })
    }

    pub fn is_file(&self, path: &str) -> bool {
        matches!(self.entries.get(path), Some(Some(_)))
    }

    pub fn is_folder(&self, path: &str) -> bool {
        matches!(self.entries.get(path), Some(None))
    }

    pub fn file_size(&self, path: &str) -> Option<u64> {
        let file = self.entries.get(path)?.as_ref();
        Some(file.map_or(0, |file| file.size))
    }

    pub fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
        let entry = |(name, file): (&str, &Option<Location>)| Entry {
            name: name.to_owned(),
            is_folder: file.is_none(),
        };
        self.is_folder(path)
            .then(|| children(&self.entries, path).map(entry).collect())
    }

    pub fn read(&self, path: &str) -> io::Result<Stream> {
        let Some(Some(file)) = self.entries.get(path) else {
            return Err(io::ErrorKind::NotFound.into());
        };
        check_size(file.size)?;
        let mut bytes = Vec::new();
        if !self.failed.get() {
            let mut stream = self.stream.borrow_mut();
            stream.seek(SeekFrom::Start(file.offset))?;
            (&mut *stream).take(file.size).read_to_end(&mut bytes)?;
        }
        if bytes.len() as u64 != file.size {
            self.failed.set(true);
            return Err(io::Error::other("TarFilesystem: error reading archive"));
        }
        Ok(Stream::Memory(Cursor::new(bytes)))
    }
}

/// Path and size of an entry, a folder has no size.
fn parse(block: &[u8; BLOCK]) -> Option<(String, Option<u64>)> {
    let field = |start: usize, length: usize| {
        let field = &block[start..start + length];
        field.split(|&byte| byte == 0).next().unwrap_or_default()
    };
    if field(257, 5) != b"ustar" {
        return None;
    }
    // The original does not put a slash between the two parts.
    let path = [field(345, 155), field(0, 100)].concat();
    let path = String::from_utf8_lossy(&path).into_owned();
    let size = octal(field(124, 12))?;
    match block[156] {
        0 | b'0' => Some((path, Some(size))),
        b'5' if size == 0 => Some((path, None)),
        _ => None,
    }
}

/// An octal number that ends with a space or the field. No digits stand for 0.
fn octal(field: &[u8]) -> Option<u64> {
    let digits = field.trim_ascii_start();
    let count = digits
        .iter()
        .take_while(|digit| (b'0'..=b'7').contains(digit))
        .count();
    let (digits, rest) = digits.split_at(count);
    let is_end = rest.first().is_none_or(|&byte| byte == b' ');
    is_end.then(|| {
        digits
            .iter()
            .fold(0, |number, digit| number * 8 + u64::from(digit - b'0'))
    })
}

/// Adds a file or folder and the folders above it. `None` if the archive is invalid.
fn add(entries: &mut Entries, path: &str, file: Option<Location>) -> Option<()> {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let path = if folder.is_empty() { name } else { path };
    // The original crashes because of such names.
    if folder.starts_with('/') || folder.contains("//") {
        return None;
    }
    let slashes = folder.match_indices('/').map(|(at, _)| at);
    for end in slashes.chain([folder.len()]) {
        let above = entries.entry(folder[..end].to_owned()).or_insert(None);
        // Nothing can be in a file. Only "file/" is accepted.
        if above.is_some() && (end < folder.len() || !name.is_empty()) {
            return None;
        }
    }
    if !name.is_empty() {
        // Replaces what was there, also a folder with everything in it.
        let inside = format!("{path}/");
        let old = entries.range(inside.clone()..).map(|(path, _)| path);
        let old: Vec<_> = old
            .take_while(|path| path.starts_with(&inside))
            .cloned()
            .collect();
        for path in old {
            entries.remove(&path);
        }
        entries.insert(path.to_owned(), file);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Option<Vec<String>> {
        let mut entries = Entries::from([(String::new(), None)]);
        for name in names {
            // A capital stands for a folder.
            let is_file = !name.ends_with(|c: char| c.is_uppercase());
            let file = is_file.then_some(Location { offset: 0, size: 0 });
            add(&mut entries, name, file)?;
        }
        Some(entries.into_keys().skip(1).collect())
    }

    #[test]
    fn numbers_are_octal() {
        assert_eq!(octal(b"00000000017"), Some(15));
        assert_eq!(octal(b" 17 9"), Some(15));
        assert_eq!(octal(b"  "), Some(0));
        assert_eq!(octal(b""), Some(0));
        assert_eq!(octal(b"18"), None);
        assert_eq!(octal(b"\x80\0"), None);
        assert_eq!(octal(b"777777777777"), Some((1 << 36) - 1));
    }

    #[test]
    fn later_entries_replace_earlier_ones() {
        let all = paths(&["a/b/c", "a/d", "x/"]).unwrap();
        assert_eq!(all, ["a", "a/b", "a/b/c", "a/d", "x"]);
        assert_eq!(paths(&["a/B/c", "a/B"]).unwrap(), ["a", "a/B"]);
        assert_eq!(paths(&["a/b", "ab", "a"]).unwrap(), ["a", "ab"]);
        assert_eq!(paths(&["a", "a/"]).unwrap(), ["a"]);
    }

    #[test]
    fn odd_paths_are_invalid() {
        for name in ["a/b", "/a/b", "b//c/d", "//b"] {
            assert_eq!(paths(&["a", name]), None, "{name}");
        }
        assert_eq!(paths(&["/a"]).unwrap(), ["a"]);
    }
}
