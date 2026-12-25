//! Places outside of archives, where files can also be written: the disk and, in an app, the
//! folders that the phone gives it.

use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::path;
use super::stream::Stream;
use super::tree::Entry;
use super::view::View;

/// What [`View`] needs of such a place. Searching without regard to case, the
/// memory of the folders seen so far and archives are done there, for every place in the same
/// way.
///
/// A path has `/` between its parts, in the spelling that `read_folder` gives. An empty one is
/// the folder where relative paths start.
pub trait Storage: fmt::Debug {
    fn is_file(&self, path: &str) -> bool;

    fn is_folder(&self, path: &str) -> bool;

    fn file_size(&self, path: &str) -> Option<u64>;

    /// The entries of a folder in any order, `None` if it cannot be read.
    fn read_folder(&self, path: &str) -> Option<Vec<Entry>>;

    fn open(&self, path: &str) -> io::Result<Stream>;

    /// Makes a folder and those above it. It is no error if it is there already.
    fn make_folder(&self, path: &str) -> io::Result<()>;

    /// Makes a file with this content, or gives it to the file that is there. When it returns,
    /// the content is safe. If it fails or the program ends in the middle of it, the old
    /// content must still be there: saved games are written this way.
    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()>;

    /// Opens a file to write at its end, for the log. It is made if it is missing.
    fn append(&self, path: &str) -> io::Result<File>;
}

/// The files of the system.
#[derive(Debug)]
pub struct Disk;

impl Storage for Disk {
    fn is_file(&self, path: &str) -> bool {
        // Unlike folders, files must not be symbolic links here
        fs::symlink_metadata(on_disk(path)).is_ok_and(|metadata| metadata.is_file())
    }

    fn is_folder(&self, path: &str) -> bool {
        on_disk(path).is_dir()
    }

    fn file_size(&self, path: &str) -> Option<u64> {
        Some(fs::metadata(on_disk(path)).ok()?.len())
    }

    fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
        let entries = fs::read_dir(on_disk(path)).ok()?;
        let entries = entries.map_while(Result::ok).map(|entry| Entry {
            // Names that are not UTF-8 can be listed, but not opened.
            name: entry.file_name().to_string_lossy().into_owned(),
            // A symbolic link to a folder is taken for a file.
            is_folder: entry.file_type().is_ok_and(|kind| kind.is_dir()),
        });
        Some(entries.collect())
    }

    fn open(&self, path: &str) -> io::Result<Stream> {
        Ok(Stream::File(BufReader::new(File::open(on_disk(path))?)))
    }

    fn make_folder(&self, path: &str) -> io::Result<()> {
        fs::create_dir_all(on_disk(path))
    }

    /// The new file gets the name of the old one when it is complete.
    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        // What a symbolic link points to
        let path = fs::canonicalize(on_disk(path)).unwrap_or_else(|_| on_disk(path).into());
        // Somebody has protected the old file. Another name in the folder could still replace it
        if fs::metadata(&path).is_ok_and(|old| old.permissions().readonly()) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut new = path.clone().into_os_string();
        new.push(".tmp");
        let new = PathBuf::from(new);
        let write = || {
            let mut file = File::create(&new)?;
            file.write_all(bytes)?;
            // Else the name can change before the content is on the disk
            file.sync_all()?;
            fs::rename(&new, &path)
        };
        write().inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })?;
        // The new name must be on the disk, too. Not every system can open a folder for that;
        // there the old file can come back if the power fails now
        let folder = path.parent().filter(|folder| *folder != Path::new(""));
        if let Ok(folder) = File::open(folder.unwrap_or(Path::new("."))) {
            let _ = folder.sync_all();
        }
        Ok(())
    }

    fn append(&self, path: &str) -> io::Result<File> {
        File::options()
            .create(true)
            .append(true)
            .open(on_disk(path))
    }
}

/// All places with files (`RootFilesystem`): a whole path tells by its start, such as
/// `content://`, in which of them it is. Without a known one it is on the disk.
#[derive(Clone, Debug, Default)]
pub struct Storages {
    others: Vec<View>,
}

impl Storages {
    /// `start` is what paths in this storage begin with.
    pub fn add(&mut self, start: &str, storage: Rc<dyn Storage>) {
        self.others.push(View::storage(start, storage, None));
    }

    /// The top of the place and the path there
    pub fn locate(&self, path: &str) -> (View, String) {
        let path = path::canonical(path);
        let other = { self.others.iter() }
            .find_map(|top| Some((top.clone(), path.strip_prefix(&top.full_path())?.to_owned())));
        other.unwrap_or_else(|| (View::disk(None), path))
    }

    /// Opens a folder, which may be in an archive.
    pub fn enter(&self, path: &str) -> Option<View> {
        let (top, path) = self.locate(path);
        top.enter(&path)
    }
}

/// The path for the system. Like in C the text ends at a zero byte.
fn on_disk(path: &str) -> &Path {
    if path.is_empty() {
        return Path::new(".");
    }
    Path::new(path.split('\0').next().unwrap_or_default())
}

#[cfg(test)]
pub mod tests {
    use std::cell::{Cell, RefCell};

    use super::super::rtp::FoundRtp;
    use super::super::view::tests::zip;
    use super::super::{GameFiles, SaveFolder, find_games};
    use super::*;
    use crate::engine::testing::TestFolder;

    /// A folder of the disk as another place. It writes down what it is asked, and lists a folder
    /// in another order after each writing.
    #[derive(Debug)]
    pub struct Phone(TestFolder, RefCell<Vec<String>>, Cell<bool>);

    impl Phone {
        pub fn new(name: &str) -> (Rc<Self>, Storages) {
            let phone = Rc::new(Self(
                TestFolder::new(name),
                RefCell::default(),
                Cell::default(),
            ));
            let mut storages = Storages::default();
            storages.add("content://", phone.clone());
            (phone, storages)
        }

        pub fn add(&self, path: &str, bytes: &[u8]) {
            let (folder, _) = path::split(path);
            Disk.make_folder(&self.on_disk(&folder)).unwrap();
            fs::write(self.on_disk(path), bytes).unwrap();
        }

        fn on_disk(&self, path: &str) -> String {
            format!("{}/{path}", self.0.0.display())
        }

        fn ask(&self, question: &str, path: &str) -> String {
            self.1.borrow_mut().push(format!("{question} {path}"));
            self.on_disk(path)
        }

        fn questions(&self) -> Vec<String> {
            self.1.take()
        }
    }

    impl Storage for Phone {
        fn is_file(&self, path: &str) -> bool {
            Disk.is_file(&self.ask("file?", path))
        }

        fn is_folder(&self, path: &str) -> bool {
            Disk.is_folder(&self.ask("folder?", path))
        }

        fn file_size(&self, path: &str) -> Option<u64> {
            Disk.file_size(&self.ask("size?", path))
        }

        fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
            let mut entries = Disk.read_folder(&self.ask("list", path))?;
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            if self.2.get() {
                entries.reverse();
            }
            Some(entries)
        }

        fn open(&self, path: &str) -> io::Result<Stream> {
            Disk.open(&self.ask("open", path))
        }

        fn make_folder(&self, path: &str) -> io::Result<()> {
            Disk.make_folder(&self.ask("make", path))
        }

        fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
            self.2.set(!self.2.get());
            Disk.write(&self.ask("write", path), bytes)
        }

        fn append(&self, path: &str) -> io::Result<File> {
            Disk.append(&self.ask("append", path))
        }
    }

    #[test]
    fn a_folder_is_listed_once() {
        let (phone, storages) = Phone::new("storage-once");
        phone.add("games/게임/RPG_RT.ldb", b"");
        phone.add("games/게임/RPG_RT.lmt", b"");
        phone.add("games/게임/Picture/タイトル.PNG", b"title");

        let game = storages.enter("content://games/게임").unwrap();
        assert_eq!(game.full_path(), "content://games/게임");
        assert_eq!(phone.questions(), ["list games/게임"]);
        assert_eq!(find_games(&game, 3, 5).len(), 1);
        let files = GameFiles::new(game.clone());
        for _ in 0..2 {
            let picture = files.find_image("picture", "タイトル").unwrap();
            assert_eq!(files.find_image("Picture", "none"), None);
            assert_eq!(files.find_image("Panorama", "none"), None);
            assert_eq!(
                game.open_exact(&picture).unwrap().into_bytes().unwrap(),
                b"title"
            );
        }
        let open = "open games/게임/Picture/タイトル.PNG";
        assert_eq!(phone.questions(), ["list games/게임/Picture", open, open]);

        assert!(storages.enter("content://games/none").is_none());
        assert!(storages.enter("games/게임").is_none());
        let folder = phone.on_disk("games");
        assert_eq!(phone.questions(), ["list games/none"]);
        assert_eq!(storages.enter(&folder).unwrap().full_path(), folder);
        assert_eq!(phone.questions(), [""; 0]);
    }

    #[test]
    fn an_archive_is_opened_once() {
        let (phone, storages) = Phone::new("storage-archive");
        let game = zip(&[("Game/RPG_RT.ldb", b"1"), ("Game/RPG_RT.lmt", b"2")]);
        phone.add("games.zip/A.ZIP", &game);
        phone.add("games.zip/broken.zip", &game[..game.len() / 2]);

        let archive = storages.enter("content://games.zip/A.ZIP").unwrap();
        let questions = [
            "file? games.zip",
            "file? games.zip/A.ZIP",
            "open games.zip/A.ZIP",
        ];
        assert_eq!(phone.questions(), questions);
        let games = find_games(&archive, 3, 5);
        let path = "content://games.zip/A.ZIP/Game";
        assert_eq!(games[0].folder.full_path(), path);
        let map_tree = games[0].folder.open("rpg_rt.LMT", &[]).unwrap();
        assert_eq!(map_tree.into_bytes().unwrap(), b"2");
        assert_eq!(phone.questions(), [""; 0]);
        // What the list has found can be started
        assert!(
            storages
                .enter(path)
                .unwrap()
                .find("RPG_RT.ldb", &[])
                .is_some()
        );
        // Damaged ones have no games
        let broken = storages.enter("content://games.zip/broken.zip");
        assert!(broken.is_none_or(|broken| find_games(&broken, 3, 5).is_empty()));
    }

    /// Two files whose names differ only in case: it is always the same one that is read and
    /// written.
    #[test]
    fn one_of_two_saved_games() {
        let (phone, storages) = Phone::new("storage-twice");
        for name in [
            "SAVE01.LSD",
            "Save01.lsd",
            "save01.lsd",
            "save02.LSD",
            "save02.lsd",
        ] {
            phone.add(&format!("game/{name}"), name.as_bytes());
        }
        let save = SaveFolder::new(storages.enter("content://game").unwrap());
        for (name, found) in [("Save01.lsd", "Save01.lsd"), ("Save02.lsd", "save02.LSD")] {
            for content in ["first", "second", "third"] {
                save.write(name, content.as_bytes()).unwrap();
                assert_eq!(save.find(name).as_deref(), Some(found));
                let bytes = save.open(name).unwrap().into_bytes().unwrap();
                assert_eq!(bytes, content.as_bytes());
            }
        }
        for name in ["SAVE01.LSD", "save01.lsd", "save02.lsd"] {
            let bytes = fs::read(phone.on_disk(&format!("game/{name}"))).unwrap();
            assert_eq!(bytes, name.as_bytes());
        }
    }

    #[test]
    fn the_rtp_in_a_folder_is_named() {
        let (phone, storages) = Phone::new("storage-rtp");
        phone.add("rtp/2000/Backdrop/CAVE1.png", b"");
        phone.add("rtp/2000/Backdrop/town.png", b"");
        let rtp = |year| FoundRtp::detect(&storages.enter(&format!("content://rtp/{year}"))?, year);
        let found = rtp("2000").unwrap();
        let expected = ("Don Miguel English Translation", 1, 500);
        assert_eq!((found.name, found.hits, found.count), expected);
        assert!(rtp("2003").is_none());
        phone.add("rtp/2003/Music/none.mid", b"");
        assert!(rtp("2003").is_none());
    }
}
