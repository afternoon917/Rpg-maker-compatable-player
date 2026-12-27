//! Folders on the disk and in archives (`Filesystem` and `FilesystemView`).

use std::cell::RefCell;
use std::fs::File;
use std::io;
use std::rc::Rc;

use super::lzh::Lzh;
use super::path;
use super::storage::{Disk, Storage};
use super::stream::Stream;
use super::tar::Tar;
use super::tree::{Cache, Entry, Listing, MAX_PATH, Source};
use super::zip::Zip;
use crate::engine::output;
use crate::text::Encoding;

/// A storage such as the disk, or an archive.
#[derive(Debug)]
struct Filesystem {
    kind: Kind,
    /// Name of the archive in the folder it was opened from. For a storage what whole paths
    /// begin with, nothing for the disk.
    name: String,
    /// The folder the archive was opened from, `None` for a storage.
    parent: Option<View>,
    /// Encoding of names in archives, `None` for UTF-8.
    encoding: Option<Encoding>,
    cache: RefCell<Cache>,
}

#[derive(Debug)]
enum Kind {
    Storage(Rc<dyn Storage>),
    Zip(Zip),
    Lzh(Lzh),
    Tar(Tar),
}

/// A folder of a storage or in an archive. Clones share what was read so far.
#[derive(Clone, Debug)]
pub struct View {
    fs: Rc<Filesystem>,
    /// Path of the folder in the storage or in the archive.
    folder: String,
}

impl View {
    /// The disk; relative paths start at the current folder. `encoding` is the one
    /// of names in archives that are not marked as UTF-8, `None` to detect it for each
    /// archive. Bytes that are not valid there become U+FFFD, so that names stay different.
    pub fn disk(encoding: Option<Encoding>) -> Self {
        Self::storage("", Rc::new(Disk), encoding)
    }

    /// The same for another storage than the disk. Its whole paths begin with `start`.
    pub fn storage(start: &str, storage: Rc<dyn Storage>, encoding: Option<Encoding>) -> Self {
        let fs = Filesystem {
            kind: Kind::Storage(storage),
            name: start.to_owned(),
            parent: None,
            encoding,
            cache: RefCell::default(),
        };
        Self {
            fs: Rc::new(fs),
            folder: String::new(),
        }
    }

    /// A ZIP archive that is open already, such as the game in an app. For its `name` it is not
    /// in any folder. `None` if it is no ZIP archive.
    pub fn zip(name: &str, file: Stream) -> Option<Self> {
        let zip = Zip::new(file, None)?;
        Rc::new(Filesystem {
            kind: Kind::Zip(zip),
            name: name.into(),
            parent: Some(View::disk(None)),
            encoding: None,
            cache: RefCell::default(),
        })
        .enter_archive()
    }

    /// Opens a folder by its path, which may lead into an archive (`Create`).
    pub fn enter(&self, path: &str) -> Option<View> {
        self.fs.enter(&path::join(&self.folder, path))
    }

    /// Opens a folder below this one (`Subtree`). Faster than `enter`, but does not
    /// open archives.
    pub fn subfolder(&self, path: &str) -> Option<View> {
        self.fs.view(path::join(&self.folder, path))
    }

    /// The entries of a folder, sorted by normalised name.
    pub fn list(&self, path: &str) -> Option<Rc<Listing>> {
        self.fs.list(&path::join(&self.folder, path))
    }

    /// Searches a file without regard to case and returns its path below this
    /// folder. The endings in `extensions` are tried one after the other, none
    /// stands for the plain name.
    pub fn find(&self, path: &str, extensions: &[&str]) -> Option<String> {
        self.below(self.fs.find(&path::join(&self.folder, path), extensions)?)
    }

    /// Like `find`, but the name may contain `?`, or `*` at one end.
    pub fn find_pattern(&self, path: &str) -> Option<String> {
        let path = path::join(&self.folder, path);
        let mut cache = self.fs.cache.borrow_mut();
        self.below(cache.find_pattern(&*self.fs, &path)?)
    }

    /// The part of a found path below this folder. The original only counts bytes,
    /// so a path that left this folder by ".." is cut at the wrong place.
    fn below(&self, found: String) -> Option<String> {
        let slash = usize::from(!self.folder.is_empty() && !self.folder.ends_with('/'));
        let path = found.get(self.folder.len() + slash..)?;
        (!path.is_empty()).then(|| path.to_owned())
    }

    /// Searches a file like `find` and opens it.
    pub fn open(&self, path: &str, extensions: &[&str]) -> io::Result<Stream> {
        Ok(self.open_with_name(path, extensions)?.1)
    }

    /// Like `open`, also with the whole path of the file, for messages. In an archive it begins
    /// there.
    pub fn open_with_name(&self, path: &str, extensions: &[&str]) -> io::Result<(String, Stream)> {
        let found = self.fs.find(&path::join(&self.folder, path), extensions);
        let found = found.ok_or(io::ErrorKind::NotFound)?;
        let stream = self.fs.open(&found)?;
        Ok((found, stream))
    }

    /// Opens a file by the exact path, as `find` and `list` give it.
    pub fn open_exact(&self, path: &str) -> io::Result<Stream> {
        self.fs.open(&path::join(&self.folder, path))
    }

    /// The whole path of a file in this folder, for messages. In an archive it begins there.
    pub fn name_of(&self, path: &str) -> String {
        let path = path::join(&self.folder, path);
        match self.fs.parent {
            Some(_) => path,
            None => path::join(&self.fs.name, &path),
        }
    }

    /// Size of a file by its exact path. For a folder it has no meaning.
    pub fn file_size(&self, path: &str) -> Option<u64> {
        self.fs.file_size(&path::join(&self.folder, path))
    }

    /// The path of this folder, with the archives it is in.
    pub fn full_path(&self) -> String {
        let inner = path::join(&self.fs.name, &self.folder);
        match &self.fs.parent {
            Some(parent) => path::join(&parent.full_path(), &inner),
            None => inner,
        }
    }

    /// For a folder in an archive: the folder with the archive, the outer one if there are
    /// more, the name of the archive and the path below it.
    pub fn archive(&self) -> Option<(View, String, String)> {
        let parent = self.fs.parent.as_ref()?;
        Some(match parent.archive() {
            Some((folder, archive, path)) => {
                let path = path::join(&path, &self.fs.name);
                (folder, archive, path::join(&path, &self.folder))
            }
            None => (parent.clone(), self.fs.name.clone(), self.folder.clone()),
        })
    }

    /// Makes a folder below this one and those on the way to it. In an archive this fails.
    pub fn make_folder(&self, path: &str) -> io::Result<()> {
        let path = path::join(&self.folder, path);
        self.fs.writable()?.make_folder(&path)?;
        self.fs.cache.borrow_mut().add_folder(&path);
        Ok(())
    }

    /// Writes a whole file; see [`Storage::write`]. `path` is exact, so the name of a file that
    /// is there already comes from `find`. In an archive this fails.
    pub fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let path = path::join(&self.folder, path);
        let result = self.fs.writable()?.write(&path, bytes);
        // Also after an error: the file can have gone meanwhile
        let (folder, _) = path::split(&path);
        self.fs.cache.borrow_mut().clear(&folder);
        result
    }

    /// Opens a file for the log, by its exact path; see [`Storage::append`].
    pub fn append(&self, path: &str) -> io::Result<File> {
        let path = path::join(&self.folder, path);
        self.fs.writable()?.append(&path)
    }

    /// Forgets the entries of this folder, so that new files are found. Folders in
    /// this one are not forgotten.
    pub fn clear_cache(&self) {
        self.fs.cache.borrow_mut().clear(&self.folder);
    }
}

impl Filesystem {
    fn view(self: &Rc<Self>, folder: String) -> Option<View> {
        self.list(&folder)?;
        Some(View {
            fs: self.clone(),
            folder,
        })
    }

    fn enter(self: &Rc<Self>, path: &str) -> Option<View> {
        if path.len() > MAX_PATH {
            return None;
        }
        let paths = path::prefixes(path);
        let is_archive = |path: &&String| is_archive_name(path) && self.is_file(path);
        let archive = if let Kind::Storage(_) = self.kind {
            // Nothing is below a file. On a phone every question for a folder takes a while
            { paths.iter() }.find(is_archive)
        } else if self.is_folder(path) {
            None
        } else {
            // It is what follows the deepest folder that exists.
            let folder = paths.iter().rposition(|path| self.is_folder(path));
            let next = paths.get(folder.map_or(0, |folder| folder + 1))?;
            Some(Some(next).filter(is_archive)?)
        };
        let folder = |path: &str| View {
            fs: self.clone(),
            folder: path.to_owned(),
        };
        let Some(archive) = archive else {
            self.cache.borrow_mut().exact_folder(&**self, path)?;
            return Some(folder(path));
        };
        let (parent, name) = path::split(archive);
        let parent = folder(&parent);
        let kind = if let Some(zip) = Zip::open(&parent, &name, self.encoding) {
            Kind::Zip(zip)
        } else if let Some(lzh) = Lzh::open(&parent, &name, self.encoding) {
            Kind::Lzh(lzh)
        } else {
            Kind::Tar(Tar::open(&parent, &name)?)
        };
        let archive_fs = Rc::new(Filesystem {
            kind,
            name,
            parent: Some(parent),
            encoding: self.encoding,
            cache: RefCell::default(),
        });
        let inner = path::inside(archive, paths.last()?);
        if !inner.is_empty() {
            return archive_fs.enter(inner);
        }
        archive_fs.enter_archive()
    }

    /// The folder of the game in archives such as "game.zip/game/..."
    fn enter_archive(self: &Rc<Self>) -> Option<View> {
        let top = self.view(String::new())?;
        match top.list("")?.as_slice() {
            [(_, only)] if only.is_folder => top.subfolder(&only.name),
            _ => Some(top),
        }
    }

    fn list(&self, path: &str) -> Option<Rc<Listing>> {
        Some(self.cache.borrow_mut().folder(self, path)?.entries)
    }

    fn find(&self, path: &str, extensions: &[&str]) -> Option<String> {
        self.cache.borrow_mut().find_file(self, path, extensions)
    }

    fn is_file(&self, path: &str) -> bool {
        match &self.kind {
            Kind::Storage(storage) => storage.is_file(path),
            Kind::Zip(zip) => zip.is_file(path),
            Kind::Lzh(lzh) => lzh.is_file(path),
            Kind::Tar(tar) => tar.is_file(path),
        }
    }

    fn is_folder(&self, path: &str) -> bool {
        match &self.kind {
            Kind::Storage(storage) => storage.is_folder(path),
            Kind::Zip(zip) => zip.contents.is_folder(path),
            Kind::Lzh(lzh) => lzh.contents.is_folder(path),
            Kind::Tar(tar) => tar.is_folder(path),
        }
    }

    fn file_size(&self, path: &str) -> Option<u64> {
        match &self.kind {
            Kind::Storage(storage) => storage.file_size(path),
            Kind::Zip(zip) => zip.file_size(path),
            Kind::Lzh(lzh) => lzh.file_size(path),
            Kind::Tar(tar) => tar.file_size(path),
        }
    }

    /// Fails for an archive.
    fn writable(&self) -> io::Result<&dyn Storage> {
        match &self.kind {
            Kind::Storage(storage) => Ok(&**storage),
            _ => Err(io::ErrorKind::ReadOnlyFilesystem.into()),
        }
    }

    fn open(&self, path: &str) -> io::Result<Stream> {
        let file = match &self.kind {
            Kind::Storage(storage) => return storage.open(path),
            Kind::Zip(zip) => zip.read(path),
            Kind::Lzh(lzh) => lzh.read(path),
            Kind::Tar(tar) => tar.read(path),
        };
        // The archive is damaged
        file.inspect_err(|error| {
            if error.kind() == io::ErrorKind::Other {
                output::warning(format_args!("{error}"));
            }
        })
    }
}

impl Source for Filesystem {
    fn exists(&self, path: &str) -> bool {
        self.is_folder(path) || self.is_file(path)
    }

    fn is_folder(&self, path: &str) -> bool {
        self.is_folder(path)
    }

    fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
        match &self.kind {
            Kind::Storage(storage) => storage.read_folder(path),
            Kind::Zip(zip) => zip.read_folder(path),
            Kind::Lzh(lzh) => lzh.read_folder(path),
            Kind::Tar(tar) => tar.read_folder(path),
        }
    }

    /// In archives folders with a dot in front show other entries than their own.
    fn lists_all(&self) -> bool {
        matches!(self.kind, Kind::Storage(_))
    }
}

/// Whether the name of a file ends like the one of an archive
/// (`IsSupportedArchiveExtension`).
pub fn is_archive_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".lzh", ".zip", ".tar", ".easyrpg"]
        .iter()
        .any(|extension| name.ends_with(extension))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;

    use super::super::Packed;
    use super::super::save_folder::SaveFolder;
    use super::*;

    /// A folder for one test, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = format!("easyrpg-files-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }

        fn enter(&self, path: &str) -> Option<View> {
            View::disk(None).enter(&format!("{}/{path}", self.0.display()))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Packed for Cursor<Vec<u8>> {}

    fn in_app(bytes: &[u8]) -> Stream {
        Stream::from_app(Cursor::new(bytes.to_vec()))
    }

    /// A ZIP archive with files that are not compressed.
    pub(crate) fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut body, mut list) = (Vec::new(), Vec::new());
        for (name, bytes) in files {
            let offset = body.len() as u32;
            let size = (bytes.len() as u32).to_le_bytes();
            // Version, flags, method, time, checksum, two sizes and two lengths.
            let mut header = vec![0; 14];
            header.extend([size, size].concat());
            header.extend([name.len() as u8, 0, 0, 0]);
            body.extend([&b"PK\x03\x04"[..], &header, name.as_bytes(), bytes].concat());
            list.extend([b"PK\x01\x02\0\0", &header[..]].concat());
            list.extend([0; 10]);
            list.extend(offset.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let offset = body.len() as u32;
        body.extend(list);
        body.extend(b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0");
        body.extend(offset.to_le_bytes());
        body.extend([0, 0]);
        body
    }

    fn read(view: &View, path: &str) -> Vec<u8> {
        view.open(path, &[]).unwrap().into_bytes().unwrap()
    }

    #[test]
    fn reads_from_folders_and_archives() {
        let folder = Folder::new("nested");
        let game = zip(&[("Game/Picture/Title.png", b"title"), ("Game/a.txt", b"a")]);
        folder.write("Games/one.zip", &game);
        folder.write("all.zip", &zip(&[("Sub/one.zip", &game), ("b", b"")]));
        folder.write("text.zip", b"no archive");

        for path in ["Games/one.zip", "all.zip/Sub/one.zip", "Games/one.zip/Game"] {
            let view = folder.enter(path).unwrap();
            assert_eq!(read(&view, "picture/TITLE.PNG"), b"title", "{path}");
            let found = view.find("PICTURE/title", &[".bmp", ".png"]);
            assert_eq!(found.as_deref(), Some("Picture/Title.png"));
            assert_eq!(view.file_size("Picture/Title.png"), Some(5));
            assert!(view.full_path().ends_with("one.zip/Game"));
            assert_eq!(view.name_of("a.txt"), "Game/a.txt");
        }
        let view = View::zip("app://one.zip", in_app(&game)).unwrap();
        assert_eq!(read(&view, "picture/TITLE.PNG"), b"title");
        let (_, archive, path) = view.archive().unwrap();
        assert_eq!((&archive[..], &path[..]), ("app://one.zip", "Game"));
        assert!(View::zip("app://one.zip", in_app(b"no archive")).is_none());
        // What is no other archive is an empty TAR archive if it is small enough.
        assert_eq!(folder.enter("text.zip").unwrap().list("").unwrap().len(), 0);
        folder.write("long.zip", &b"no archive".repeat(99));
        assert!(folder.enter("long.zip").is_none());
        assert!(folder.enter("Games/none").is_none());
        assert!(folder.enter("all.zip/sub/one.zip").is_none());
    }

    /// In an archive a folder shows what is in the one without the dot in front, as in the
    /// original. What is really in it can be used.
    #[test]
    fn folders_with_a_dot_in_front() {
        let files: [(&str, &[u8]); 2] = [(".data/Picture/a.png", b"a"), ("data/b.txt", b"b")];
        let view = View::zip("app://dots.zip", in_app(&zip(&files))).unwrap();
        let list = view.list(".data").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, "b.txt");
        assert_eq!(view.list(".data/none"), None);
        assert_eq!(view.list(".data/Picture").unwrap().len(), 0);
    }

    #[test]
    fn saved_games_beside_an_archive() {
        let folder = Folder::new("Save");
        let game = zip(&[("Game/a.txt", b"a")]);
        folder.write("one.zip", &zip(&[("Sub/two.zip", &game), ("b", b"")]));
        let view = folder.enter("one.zip/Sub/two.zip").unwrap();
        assert!(view.write("a.txt", b"b").is_err());

        let save = SaveFolder::of_game(&view);
        assert!(!save.has_savegame());
        save.write("Save02.lsd", b"new").unwrap();
        assert!(save.has_savegame());
        let path = folder.0.join("one.zip.save/Sub/two.zip/Game/Save02.lsd");
        assert_eq!(fs::read(&path).unwrap(), b"new");
        // The spelling of the file that is there stays
        save.write("SAVE02.LSD", b"newer").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"newer");
        let bytes = save.open("save02.lsd").unwrap().into_bytes().unwrap();
        assert_eq!(bytes, b"newer");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_failure_keeps_the_old_file() {
        let folder = Folder::new("failure");
        folder.write("Save01.lsd", b"old");
        // The new content has no place
        folder.write("Save01.lsd.tmp/x", b"");
        folder.write("Save02.lsd/x", b"");
        let save = SaveFolder::new(folder.enter("").unwrap());
        assert!(save.write("Save01.lsd", b"new").is_err());
        assert_eq!(fs::read(folder.0.join("Save01.lsd")).unwrap(), b"old");
        assert!(save.write("Save02.lsd", b"new").is_err());
        assert!(!folder.0.join("Save02.lsd.tmp").exists());
    }

    #[test]
    fn a_protected_file_stays() {
        let folder = Folder::new("protected");
        folder.write("game/Save01.lsd", b"old");
        let path = folder.0.join("game/Save01.lsd");
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        let save = SaveFolder::new(folder.enter("game").unwrap());
        assert!(save.write("Save01.lsd", b"new").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old");
    }

    /// Something that has failed can still have changed the folder.
    #[test]
    fn a_failure_is_seen() {
        let folder = Folder::new("failure-seen");
        folder.write("game/Save01.lsd", b"old");
        folder.write("game/Save01.lsd.tmp/x", b"");
        let save = SaveFolder::new(folder.enter("game").unwrap());
        assert!(save.has_savegame());
        fs::remove_file(folder.0.join("game/Save01.lsd")).unwrap();
        assert!(save.write("Save01.lsd", b"new").is_err());
        assert!(!save.has_savegame());
    }

    #[test]
    fn paths_may_leave_the_folder() {
        let folder = Folder::new("outside");
        folder.write("Game/a", b"in");
        folder.write("Other/a", b"out");
        let view = folder.enter("Game").unwrap();
        assert_eq!(read(&view, "../other/A"), b"out");
        assert_eq!(read(&view, "x/../a"), b"in");
    }
}
