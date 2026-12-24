//! The folders that the user has given to the app (`src/platform/android/`): Android's Storage
//! Access Framework, through `SafFile.java`.
//!
//! Every call goes to another program and takes milliseconds. So there are as few as possible;
//! `easyrpg::files` remembers what is in a folder.

use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, Write};
use std::os::fd::FromRawFd;
use std::thread;
use std::time::Duration;

use easyrpg::engine::output;
use easyrpg::files::{Entry, Storage, Stream, path};
use jni::errors::Error;
use jni::objects::{JBooleanArray, JClass, JObject, JObjectArray, JString};
use jni::refs::Global;
use jni::strings::JNIStr;
use jni::{Env, jni_sig, jni_str};

use crate::with_java;

/// A new file has one of these behind its name until it is complete: the first one if it takes
/// the place of another file, which is removed just before it gets the name.
const REPLACEMENT: &str = ".easyrpg-new";
const UNFINISHED: &str = ".easyrpg-part";

/// Paths are addresses without `content://`: `AUTHORITY/tree/ID/document/ID` as Android gives
/// it, and behind it the path below this folder, which is not encoded.
#[derive(Debug)]
pub struct SafStorage {
    /// `EasyRpgPlayerActivity`
    activity: Global<JClass<'static>>,
}

impl SafStorage {
    /// What whole paths begin with
    pub const START: &str = "content://";

    pub fn new() -> io::Result<Self> {
        with_java(|env| {
            let activity = jni_str!("org.easyrpg.player.player.EasyRpgPlayerActivity");
            let activity = env.load_class(activity)?;
            let activity = env.new_global_ref(activity)?;
            Ok(Self { activity })
        })
    }

    /// Calls `ask` with the `SafFile` of a path. It asks Android once at most for all that it
    /// tells about the file.
    fn with_file<T>(
        &self,
        path: &str,
        ask: impl FnOnce(&mut Env, &JObject) -> Result<T, Error>,
    ) -> io::Result<T> {
        with_java(|env| {
            let address = env.new_string(address(path))?;
            let file = env.call_static_method(
                &self.activity,
                jni_str!("getHandleForPath"),
                jni_sig!("(Ljava/lang/String;)Lorg/easyrpg/player/player/SafFile;"),
                &[(&address).into()],
            )?;
            let file = file.l()?;
            if file.is_null() {
                return Err(Error::NullPtr("getHandleForPath"));
            }
            ask(env, &file)
        })
        .inspect_err(|error| output::debug(format_args!("{path}: {error}")))
    }

    /// Calls a method without arguments. False also if it fails.
    fn ask(&self, path: &str, method: &JNIStr) -> bool {
        self.with_file(path, |env, file| ask(env, file, method))
            .unwrap_or(false)
    }

    fn open_to_write(&self, path: &str, at_end: bool) -> io::Result<File> {
        let method = jni_str!("createOutputFileDescriptor");
        let descriptor = self.with_file(path, |env, file| {
            env.call_method(file, method, jni_sig!("(Z)I"), &[at_end.into()])?
                .i()
        })?;
        take_file(descriptor)
    }
}

/// What [`write`] and [`finish_writing`] need of the files of another app
trait Files {
    /// An error if the other app gives no answer. Then nothing may be changed.
    fn is_file(&self, path: &str) -> io::Result<bool>;
    /// Whether a new file has everything that was written. None if there is no such file.
    fn is_complete(&self, path: &str, bytes: &[u8]) -> Option<bool>;
    fn read(&self, path: &str) -> io::Result<Vec<u8>>;
    /// Not every failure is seen here, see `is_complete`.
    fn write_in_place(&self, path: &str, bytes: &[u8]) -> io::Result<()>;
    /// Not every app can do that. And Android 9 does it, but then looks for the old name and
    /// fails: false only means that nobody knows.
    fn rename(&self, path: &str, name: &str) -> bool;
    fn remove(&self, path: &str) -> bool;
}

/// Android does not give the name of a file that is there to another one. So the old file is
/// removed when the new one is complete, and [`finish_writing`] helps if the app ends just then.
fn write(files: &impl Files, path: &str, bytes: &[u8]) -> io::Result<()> {
    let is_there = files.is_file(path)?;
    let new = [path, if is_there { REPLACEMENT } else { UNFINISHED }].concat();
    files.write_in_place(&new, bytes).inspect_err(|_| {
        files.remove(&new);
    })?;
    let (_, name) = path::split(path);
    let is_complete = files.is_complete(&new, bytes);
    match is_complete {
        Some(true) => {
            if (!is_there || files.remove(path)) && files.rename(&new, &name) {
                return Ok(());
            }
            if !files.is_file(&new)? {
                // It has the name all the same, or nothing works any more. Writing again could
                // destroy the only complete one
                return match files.read(path)? == bytes {
                    true => Ok(()),
                    false => Err(io::ErrorKind::AlreadyExists.into()),
                };
            }
        }
        // Then there is no room for it in the place of the old one either
        Some(false) => {
            files.remove(&new);
            return Err(io::ErrorKind::WriteZero.into());
        }
        // The app that has the folder may have chosen another name for the new file
        None => {}
    }
    if !is_there && !matches!(files.is_file(path), Ok(false)) {
        // Somebody else has made it meanwhile. It has to stay
        files.remove(&new);
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    output::debug(format_args!("{path} cannot be replaced, only written"));
    if is_there && is_complete.is_some() {
        return write_over(files, path, &new, bytes);
    }
    let result = write_completely(files, path, bytes);
    if !is_there && result.is_err() {
        // Half of it is of no use
        files.remove(path);
    }
    files.remove(&new);
    result
}

fn has_moved(files: &impl Files, from: &str, to: &str) -> bool {
    matches!(
        (files.is_file(from), files.is_file(to)),
        (Ok(false), Ok(true))
    )
}

fn write_completely(files: &impl Files, path: &str, bytes: &[u8]) -> io::Result<()> {
    files.write_in_place(path, bytes)?;
    match files.is_complete(path, bytes) {
        Some(true) => Ok(()),
        _ => Err(io::ErrorKind::WriteZero.into()),
    }
}

/// Copies a complete replacement that cannot get the name. It stays until the copy is complete,
/// and an empty file tells [`finish_writing`] that the replacement is the good one of both.
fn write_over(files: &impl Files, path: &str, new: &str, bytes: &[u8]) -> io::Result<()> {
    let mark = [path, UNFINISHED].concat();
    files.write_in_place(&mark, b"")?;
    write_completely(files, path, bytes).inspect_err(|_| {
        // Else the next `write` takes half of a file for the old one, and writes over the
        // replacement
        files.remove(path);
    })?;
    files.remove(new);
    files.remove(&mark);
    Ok(())
}

/// Tidies up if the app was closed while [`write`] was at work, or if it failed. A replacement
/// without the old file or with the mark of [`write_over`] is complete, all others are not
/// needed.
fn finish_writing(files: &impl Files, folder: &str, entries: &mut Vec<Entry>) {
    let is_ours = |entry: &Entry| {
        [REPLACEMENT, UNFINISHED]
            .iter()
            .any(|end| entry.name.ends_with(end))
    };
    if !entries.iter().any(is_ours) {
        return;
    }
    let (ours, others): (Vec<_>, Vec<_>) = entries.drain(..).partition(is_ours);
    *entries = others;
    let mut marks = Vec::new();
    for entry in &ours {
        let Some(name) = entry.name.strip_suffix(REPLACEMENT) else {
            continue;
        };
        let new = path::join(folder, &entry.name);
        let mark = [name, UNFINISHED].concat();
        let is_there = entries.iter().any(|entry| entry.name == name);
        if is_there && ours.iter().all(|entry| entry.name != mark) {
            files.remove(&new);
            continue;
        }
        let path = path::join(folder, name);
        let rename = || files.rename(&new, name) || has_moved(files, &new, &path);
        let copy = || {
            let bytes = files.read(&new)?;
            write_over(files, &path, &new, &bytes)
        };
        if !(!is_there && rename() || copy().is_ok()) {
            // Next time
            marks.push(mark);
        } else if !is_there {
            entries.push(Entry {
                name: name.to_owned(),
                is_folder: false,
            });
        }
    }
    for entry in ours {
        if entry.name.ends_with(UNFINISHED) && !marks.contains(&entry.name) {
            files.remove(&path::join(folder, &entry.name));
        }
    }
}

impl Files for SafStorage {
    fn is_file(&self, path: &str) -> io::Result<bool> {
        self.with_file(path, |env, file| ask(env, file, jni_str!("isFile")))
    }

    fn is_complete(&self, path: &str, bytes: &[u8]) -> Option<bool> {
        // Behind a pipe the end of the file can come a moment later
        for _ in 0..20 {
            if self.file_size(path)? == bytes.len() as u64 {
                return Some(true);
            }
            thread::sleep(Duration::from_millis(50));
        }
        // Not every app tells the size
        let found = self.open(path).and_then(Stream::into_bytes);
        Some(found.is_ok_and(|found| found == bytes))
    }

    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        self.open(path)?.into_bytes()
    }

    fn write_in_place(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.open_to_write(path, false)?;
        file.write_all(bytes)?;
        // An app with files somewhere else can give a pipe. That has no disk to wait for
        file.sync_all().or_else(|error| match error.kind() {
            io::ErrorKind::InvalidInput => Ok(()),
            _ => Err(error),
        })
    }

    fn rename(&self, path: &str, name: &str) -> bool {
        let method = jni_str!("renameTo");
        let renamed = self.with_file(path, |env, file| {
            let name = env.new_string(name)?;
            let sig = jni_sig!("(Ljava/lang/String;)Z");
            env.call_method(file, method, sig, &[(&name).into()])?.z()
        });
        renamed.unwrap_or(false)
    }

    fn remove(&self, path: &str) -> bool {
        self.ask(path, jni_str!("delete"))
    }
}

fn ask(env: &mut Env, file: &JObject, method: &JNIStr) -> Result<bool, Error> {
    env.call_method(file, method, jni_sig!("()Z"), &[])?.z()
}

fn read_entries(env: &mut Env, file: &JObject) -> Result<Option<Vec<Entry>>, Error> {
    let tree = env.call_method(
        file,
        jni_str!("getDirectoryContent"),
        jni_sig!("()Lorg/easyrpg/player/player/DirectoryTree;"),
        &[],
    )?;
    let tree = tree.l()?;
    let names = env.get_field(&tree, jni_str!("names"), jni_sig!("[Ljava/lang/String;"))?;
    let names = env.cast_local::<JObjectArray<JString>>(names.l()?)?;
    let types = env.get_field(&tree, jni_str!("types"), jni_sig!("[Z"))?;
    let types = env.cast_local::<JBooleanArray>(types.l()?)?;
    let mut are_folders = vec![false; names.len(env)?];
    if are_folders.is_empty() && !ask(env, file, jni_str!("isDirectory"))? {
        // Android gives an empty list for a file
        return Ok(None);
    }
    types.get_region(env, 0, &mut are_folders)?;
    let mut entries = Vec::with_capacity(are_folders.len());
    for (index, is_folder) in are_folders.into_iter().enumerate() {
        let name = names.get_element(env, index)?;
        if name.is_null() {
            continue;
        }
        entries.push(Entry {
            name: name.try_to_string(env)?,
            is_folder,
        });
        // A folder can have more files than Java allows references
        env.delete_local_ref(name);
    }
    Ok(Some(entries))
}

impl Storage for SafStorage {
    fn is_file(&self, path: &str) -> bool {
        self.ask(path, jni_str!("isFile"))
    }

    fn is_folder(&self, path: &str) -> bool {
        self.ask(path, jni_str!("isDirectory"))
    }

    fn file_size(&self, path: &str) -> Option<u64> {
        let size = self.with_file(path, |env, file| {
            let size = env.call_method(file, jni_str!("getFilesize"), jni_sig!("()J"), &[])?;
            Ok((size.j()?, ask(env, file, jni_str!("exists"))?))
        });
        let (size, exists) = size.ok()?;
        u64::try_from(size).ok().filter(|_| exists)
    }

    fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
        let mut entries = self.with_file(path, read_entries).ok()??;
        finish_writing(self, path, &mut entries);
        Some(entries)
    }

    /// Java only gives the descriptor of the file.
    fn open(&self, path: &str) -> io::Result<Stream> {
        let method = jni_str!("createInputFileDescriptor");
        let descriptor = self.with_file(path, |env, file| {
            env.call_method(file, method, jni_sig!("()I"), &[])?.i()
        })?;
        let mut file = take_file(descriptor)?;
        if file.metadata()?.is_dir() {
            // It also opens folders
            return Err(io::ErrorKind::NotFound.into());
        }
        if file.stream_position().is_err() {
            // An app that offers files of its own can send them through a pipe
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            return Ok(Stream::Memory(Cursor::new(bytes)));
        }
        Ok(Stream::File(BufReader::new(file)))
    }

    fn make_folder(&self, path: &str) -> io::Result<()> {
        let make = || self.ask(path, jni_str!("makeDirectory"));
        if make() {
            return Ok(());
        }
        // The one above is missing, too. The folder that Android has given is there
        let (above, _) = path::split(path);
        if below_document(path).is_none_or(|(_, below)| below.is_empty()) {
            return Err(io::ErrorKind::NotFound.into());
        }
        self.make_folder(&above)?;
        match make() {
            true => Ok(()),
            false => Err(io::ErrorKind::PermissionDenied.into()),
        }
    }

    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        write(self, path, bytes)
    }

    fn append(&self, path: &str) -> io::Result<File> {
        self.open_to_write(path, true)
    }
}

/// Java gives a negative number if there is no such file.
fn take_file(descriptor: i32) -> io::Result<File> {
    if descriptor < 0 {
        return Err(io::ErrorKind::NotFound.into());
    }
    // SAFETY: `detachFd` has given the descriptor away, so nobody else closes it.
    Ok(unsafe { File::from_raw_fd(descriptor) })
}

/// Splits a path into the address from Android and what is below this folder.
fn below_document(path: &str) -> Option<(&str, &str)> {
    let mut slashes = path.match_indices('/').map(|(at, _)| at);
    let is_document = path.split('/').nth(3) == Some("document");
    slashes.nth(3).filter(|_| is_document)?;
    Some(match slashes.next() {
        Some(end) => (&path[..end], &path[end + 1..]),
        None => (path, ""),
    })
}

/// The address of a file for Android.
fn address(path: &str) -> String {
    let (document, below) = below_document(path).unwrap_or((path, ""));
    let mut address = [SafStorage::START, document].concat();
    if below.is_empty() {
        return address;
    }
    address += "%2F";
    for byte in below.bytes() {
        // Those that `Uri.encode` keeps
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => address.push(byte.into()),
            b'_' | b'-' | b'!' | b'.' | b'~' | b'\'' | b'(' | b')' | b'*' => {
                address.push(byte.into())
            }
            _ => address += &format!("%{byte:02X}"),
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use super::*;

    /// A folder of another app. After some steps everything fails.
    #[derive(Default)]
    struct Folder {
        files: RefCell<BTreeMap<String, Vec<u8>>>,
        can_rename: bool,
        /// Says that it cannot, but only after it has done it
        hides_rename: bool,
        can_remove: bool,
        /// Steps until it fails. The step that fails has done half of its work.
        steps: Cell<usize>,
        /// Fails once and not from then on
        once: bool,
        /// A file that is not complete is no error, as behind a pipe
        is_pipe: bool,
        /// How much can still be written, until the place is full. Then all the rest works.
        writes: Cell<Option<usize>>,
    }

    impl Folder {
        fn step(&self) -> bool {
            let steps = self.steps.get();
            self.steps.set(match (steps, self.once) {
                (0, true) => usize::MAX,
                _ => steps.saturating_sub(1),
            });
            steps > 0
        }

        fn list(&self) -> Vec<Entry> {
            let files = self.files.borrow();
            let entries = files.keys().map(|name| Entry {
                name: name.clone(),
                is_folder: false,
            });
            entries.collect()
        }
    }

    impl Files for Folder {
        fn is_file(&self, path: &str) -> io::Result<bool> {
            match self.step() {
                true => Ok(self.files.borrow().contains_key(path)),
                false => Err(io::ErrorKind::Other.into()),
            }
        }

        fn is_complete(&self, path: &str, bytes: &[u8]) -> Option<bool> {
            Some(self.files.borrow().get(path)? == bytes)
        }

        fn read(&self, path: &str) -> io::Result<Vec<u8>> {
            let files = self.files.borrow();
            let bytes = files.get(path).filter(|_| self.step());
            Ok(bytes.ok_or(io::ErrorKind::NotFound)?.clone())
        }

        fn write_in_place(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
            let writes = self.writes.get();
            self.writes.set(writes.map(|left| left.saturating_sub(1)));
            let is_ok = self.step() && writes != Some(0);
            let bytes = &bytes[..if is_ok { bytes.len() } else { bytes.len() / 2 }];
            self.files.borrow_mut().insert(path.into(), bytes.into());
            match is_ok || self.is_pipe {
                true => Ok(()),
                false => Err(io::ErrorKind::StorageFull.into()),
            }
        }

        fn rename(&self, path: &str, name: &str) -> bool {
            if !self.step() || !self.can_rename {
                return false;
            }
            assert!(
                !self.files.borrow().contains_key(name),
                "Android would choose another name"
            );
            let mut files = self.files.borrow_mut();
            let bytes = files.remove(path);
            bytes.is_some_and(|bytes| files.insert(name.into(), bytes).is_none())
                && !self.hides_rename
        }

        fn remove(&self, path: &str) -> bool {
            self.step() && self.can_remove && self.files.borrow_mut().remove(path).is_some()
        }
    }

    /// One step fails, or the app ends there and starts again: one of both saved games is
    /// there and complete, and it is the new one if the player was told so.
    #[test]
    fn a_failure_at_every_step_keeps_a_saved_game() {
        const NAME: &str = "Save01.lsd";
        let (old, new) = (b"old game".to_vec(), b"new saved game".to_vec());
        for options in 0..128 {
            let is_set = |bit: usize| options & bit != 0;
            for steps in 0..=20 {
                let folder = Folder {
                    can_rename: is_set(1),
                    can_remove: is_set(2) || !is_set(1),
                    steps: Cell::new(steps),
                    once: is_set(4),
                    is_pipe: is_set(32),
                    hides_rename: is_set(64),
                    ..Default::default()
                };
                let had_old = is_set(8);
                if had_old {
                    folder.files.borrow_mut().insert(NAME.into(), old.clone());
                }
                let result = write(&folder, NAME, &new);
                if is_set(16) {
                    // The next start does not work better at first
                    folder.steps.set(steps / 2);
                    finish_writing(&folder, "", &mut folder.list());
                }
                folder.steps.set(usize::MAX);
                let mut entries = folder.list();
                finish_writing(&folder, "", &mut entries);

                let case = format!("options {options}, steps {steps}: {result:?}");
                if steps == 20 {
                    assert!(result.is_ok(), "nothing has failed, {case}");
                }
                let files = folder.files.borrow();
                let content = files.get(NAME);
                match result {
                    Ok(()) => assert_eq!(content, Some(&new), "{case}"),
                    Err(_) if had_old => {
                        assert!(content == Some(&old) || content == Some(&new), "{case}");
                    }
                    Err(_) => {}
                }
                if had_old || result.is_ok() {
                    let names: Vec<_> = entries.iter().map(|entry| &entry.name[..]).collect();
                    assert_eq!(names, [NAME], "{case}");
                }
                if folder.can_remove {
                    assert!(files.keys().all(|name| name == NAME), "{case}");
                }
            }
        }
    }

    /// The place is full, and the player tries it again.
    #[test]
    fn saving_twice_into_a_full_place_keeps_a_saved_game() {
        const NAME: &str = "Save01.lsd";
        for options in 0..128 {
            let (first, second, third) = (options % 4, options / 4 % 4, options / 16 % 4);
            let folder = Folder {
                is_pipe: options >= 64,
                can_remove: true,
                steps: Cell::new(usize::MAX),
                ..Default::default()
            };
            let games = [
                &b"old game"[..],
                b"new saved game",
                b"another one",
                b"the last one",
            ];
            folder
                .files
                .borrow_mut()
                .insert(NAME.into(), games[0].into());
            for (game, writes) in games[1..].iter().zip([first, second, third]) {
                folder.writes.set(Some(writes));
                finish_writing(&folder, "", &mut folder.list());
                let _ = write(&folder, NAME, game);
            }
            folder.writes.set(None);
            finish_writing(&folder, "", &mut folder.list());
            let files = folder.files.borrow();
            let content = files.get(NAME).map(Vec::as_slice);
            assert!(
                content.is_some_and(|content| games.contains(&content)),
                "{first}, {second} and {third} writes: {content:?}"
            );
        }
    }

    const GAMES: &str = "com.a/tree/primary%3Aeasyrpg/document/primary%3Aeasyrpg%2Fgames";

    #[test]
    fn what_is_below_the_folder_gets_encoded() {
        assert_eq!(address(GAMES), format!("content://{GAMES}"));
        assert_eq!(
            address(&format!("{GAMES}/My Game/50%/게임.txt")),
            format!("content://{GAMES}%2FMy%20Game%2F50%25%2F%EA%B2%8C%EC%9E%84.txt")
        );
        // In the top folder of a card
        let card = "a/tree/12-34%3A/document/12-34%3Agames";
        assert_eq!(
            address(&format!("{card}/(A)")),
            format!("content://{card}%2F(A)")
        );
    }

    #[test]
    fn the_end_of_the_document_is_found() {
        assert_eq!(below_document(GAMES), Some((GAMES, "")));
        let path = format!("{GAMES}/a/b");
        assert_eq!(below_document(&path), Some((GAMES, "a/b")));
        assert_eq!(below_document("a/tree/b/c/d"), None);
        assert_eq!(below_document("a"), None);
    }
}
