//! The Run Time Package (RTP): pictures and sounds that come with RPG Maker. A game may use them
//! without having them in its folder. `src/filefinder_rtp.cpp` and `src/rtp.cpp`.
//!
//! There are several RTP in different languages, with other names for the same files. So a game
//! made with one of them also runs with another one.

use std::cell::{Cell, RefCell};
use std::io;

use super::path;
use super::stream::Stream;
use super::view::View;
use crate::engine::output;
use crate::text::normalize;

/// Written by `tools/generate_rtp.py`, which describes it.
static NAMES: &str = include_str!("rtp.tsv");

/// It adds files to another RTP, so no game was made with this one alone.
const ADDON: &str = "Don Miguel RTP Addon";

/// Files of one RTP in one folder. The same file has the same place in all of them.
#[derive(Debug)]
struct Files {
    rtp: &'static str,
    folder: &'static str,
    /// Normalised, empty for a file that this one lacks
    names: Vec<&'static str>,
}

/// How much of an RTP is in a folder (`RtpHitInfo`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoundRtp {
    pub name: &'static str,
    /// Files that are there, and how many it has
    pub hits: usize,
    pub count: usize,
}

impl FoundRtp {
    /// Looks which RTP is in a folder. `version` is 2000 or 2003.
    pub fn detect(folder: &View, version: &str) -> Option<Self> {
        detect(&known(version), folder).into_iter().next()
    }

    fn rate(&self) -> f32 {
        self.hits as f32 / self.count as f32
    }
}

fn known(version: &str) -> Vec<Files> {
    let lines = NAMES.lines().map(|line| line.split('\t'));
    let known = lines.filter_map(|mut line| {
        (line.next()? == version).then_some(Files {
            rtp: line.next()?,
            folder: line.next()?,
            names: line.collect(),
        })
    });
    known.collect()
}

/// The RTP in a folder: the one with the largest part of its files there, or more if they are
/// equal (`RTP::Detect`).
fn detect(known: &[Files], view: &View) -> Vec<FoundRtp> {
    let mut found: Vec<FoundRtp> = Vec::new();
    for files in known {
        let index = found.iter().position(|rtp| rtp.name == files.rtp);
        let index = index.unwrap_or_else(|| {
            found.push(FoundRtp {
                name: files.rtp,
                hits: 0,
                count: 0,
            });
            found.len() - 1
        });
        let rtp = &mut found[index];
        let extensions: &[&str] = match files.folder {
            "sound" => &[".wav", ".mp3"],
            "music" => &[".wav", ".mid"],
            "movie" => &[".avi"],
            _ => &[".png"],
        };
        let names = files.names.iter().filter(|name| !name.is_empty());
        rtp.count += names.clone().count();
        let mut misses = 0;
        for name in names {
            match view.find(&path::join(files.folder, name), extensions) {
                Some(_) => rtp.hits += 1,
                None => misses += 1,
            }
            // Not this one
            if misses > 10 {
                break;
            }
        }
    }
    let best = found.iter().map(FoundRtp::rate).fold(0.0, f32::max);
    found.retain(|rtp| rtp.hits > 0 && rtp.rate() == best);
    for FoundRtp { name, hits, count } in &found {
        output::debug(format_args!("RTP is \"{name}\" ({hits}/{count})"));
    }
    found
}

/// The RTP that are installed, for one version of RPG Maker (`FileFinder_RTP`)
#[derive(Debug)]
pub struct Rtp {
    version: &'static str,
    known: Vec<Files>,
    folders: Vec<View>,
    /// What was found in the folders
    installed: Vec<(&'static str, View)>,
    /// Those the game can be made with (`game_rtp`): they have all files it has asked for. One
    /// is left soon.
    of_game: RefCell<Vec<&'static str>>,
    /// The game says that it needs no RTP (`FullPackageFlag`).
    is_full_package: bool,
    was_warned: Cell<bool>,
}

impl Rtp {
    /// `version` is 2000 or 2003. `None` if there is nothing in the folders.
    pub fn new(
        folders: impl IntoIterator<Item = View>,
        version: &'static str,
        is_full_package: bool,
    ) -> Option<Self> {
        let mut rtp = Self {
            version,
            known: known(version),
            folders: Vec::new(),
            installed: Vec::new(),
            of_game: RefCell::default(),
            is_full_package,
            was_warned: Cell::new(false),
        };
        for view in folders {
            if view.list("").is_none_or(|list| list.is_empty()) {
                output::debug(format_args!("No RTP in {}", view.full_path()));
                continue;
            }
            let found = detect(&rtp.known, &view).into_iter();
            let found = found.map(|found| (found.name, view.clone()));
            rtp.installed.extend(found);
            rtp.folders.push(view);
        }
        (!rtp.folders.is_empty()).then_some(rtp)
    }

    fn files(&self, folder: &str) -> impl Iterator<Item = &Files> {
        self.known
            .iter()
            .filter(move |files| files.folder == folder)
    }

    /// Looks for a file that the game does not have. Also gives its whole path (`Lookup`).
    pub fn open(
        &self,
        folder: &str,
        name: &str,
        extensions: &[&str],
    ) -> io::Result<(String, Stream)> {
        let key = normalize(name);
        let normal_folder = normalize(folder);
        self.learn(&normal_folder, &key);
        let path = |name: &str| path::join(&normal_folder, name);
        let of_game = self.of_game.borrow();
        let names = self.installed.iter().flat_map(|(rtp, view)| {
            let names = of_game.iter();
            let names = names.filter_map(|from| self.translate(&normal_folder, &key, from, rtp));
            names.map(move |name| (view, path(name)))
        });
        let has = |view: &View, path: &str| view.find(path, extensions).is_some();
        if let Some((view, path)) = { names }.find(|(view, path)| has(view, path)) {
            let file = view.open_with_name(&path, extensions);
            if !matches!(&*normal_folder, "music" | "sound") {
                self.warn(folder, name, file.is_ok());
            }
            return file;
        }
        // Someone may have added files to the RTP
        let path = path(&key);
        let view = self.folders.iter().find(|view| has(view, &path));
        view.ok_or(io::ErrorKind::NotFound)?
            .open_with_name(&path, extensions)
    }

    /// The original also has a warning for games without any RTP, but it never comes.
    fn warn(&self, folder: &str, name: &str, is_open: bool) {
        if is_open && self.is_full_package && !self.was_warned.replace(true) {
            output::warning(format_args!(
                "This game claims it does not need the RTP, but actually uses files from it!"
            ));
        } else if !is_open && !self.is_full_package {
            let version = self.version;
            output::warning(format_args!(
                "Cannot find: {folder}/{name}. RTP {version} was probably not installed correctly."
            ));
        }
    }

    /// Finds out which RTP the game was made with.
    fn learn(&self, folder: &str, name: &str) {
        let mut of_game = self.of_game.borrow_mut();
        if of_game.len() == 1 {
            return;
        }
        let place = |files: &Files| files.names.iter().position(|known| *known == name);
        let mut candidates: Vec<_> = { self.files(folder) }
            .filter(|files| files.rtp != ADDON)
            .filter_map(|files| Some((place(files)?, files.rtp)))
            .collect();
        candidates.sort_by_key(|(place, _)| *place);
        if candidates.is_empty() {
            return;
        }
        if of_game.is_empty() {
            of_game.extend(candidates.iter().map(|(_, rtp)| *rtp));
        } else {
            of_game.retain(|rtp| candidates.iter().any(|(_, candidate)| candidate == rtp));
        }
        if let [rtp] = of_game[..] {
            output::debug(format_args!("Game uses RTP \"{rtp}\""));
        }
    }

    /// The name of a file in another RTP (`LookupRtpToRtp`)
    fn translate<'a>(&self, folder: &str, name: &'a str, from: &str, to: &str) -> Option<&'a str> {
        if from == to {
            return Some(name);
        }
        let names = |rtp| self.files(folder).find(|files| files.rtp == rtp);
        let place = names(from)?.names.iter().position(|known| *known == name)?;
        let name = names(to)?.names.get(place).copied();
        name.filter(|name| !name.is_empty())
    }
}
