//! The folders that the user has given to the app (`src/platform/android/`): Android's Storage
//! Access Framework, through `SafFile.java`.
//!
//! Every call goes to another program and takes milliseconds. So there are as few as possible;
//! `easyrpg::files` remembers what is in a folder.

use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, Write};
use std::os::fd::FromRawFd;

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

    fn write_in_place(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let mut file = self.open_to_write(path, false)?;
        file.write_all(bytes)?;
        file.sync_all()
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

    /// Tidies up if the app was closed while [`Storage::write`] was at work. A replacement
    /// without the old file is complete, all others are not needed.
    fn finish_writing(&self, folder: &str, entries: &mut Vec<Entry>) {
        let is_ours = |name: &str| {
            [REPLACEMENT, UNFINISHED]
                .iter()
                .any(|end| name.ends_with(end))
        };
        for index in (0..entries.len()).rev() {
            if !is_ours(&entries[index].name) {
                continue;
            }
            let ours = entries.swap_remove(index).name;
            let path = path::join(folder, &ours);
            match ours.strip_suffix(REPLACEMENT) {
                Some(name) if entries.iter().all(|entry| entry.name != name) => {
                    if self.rename(&path, name) {
                        entries.push(Entry {
                            name: name.to_owned(),
                            is_folder: false,
                        });
                    }
                }
                _ => {
                    self.ask(&path, jni_str!("delete"));
                }
            }
        }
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
        self.finish_writing(path, &mut entries);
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

    /// Android does not give the name of a file that is there to another one. So the old file
    /// is removed when the new one is complete, and [`SafStorage::finish_writing`] helps if the
    /// app ends just then.
    fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let is_there = self.is_file(path);
        let new = [path, if is_there { REPLACEMENT } else { UNFINISHED }].concat();
        let remove = |path: &str| self.ask(path, jni_str!("delete"));
        self.write_in_place(&new, bytes).inspect_err(|_| {
            remove(&new);
        })?;
        let (_, name) = path::split(path);
        // The app that has the folder may have chosen another name for the new file
        let is_complete = self.file_size(&new) == Some(bytes.len() as u64);
        if is_complete && (!is_there || remove(path)) && self.rename(&new, &name) {
            return Ok(());
        }
        output::debug(format_args!("{path} cannot be replaced, only written"));
        self.write_in_place(path, bytes)?;
        remove(&new);
        Ok(())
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
    use super::*;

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
