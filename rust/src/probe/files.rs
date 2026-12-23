//! `headless files`: folders, archives and the search for files.

use std::io::{self, BufRead, Write};

use super::{Failure, Outcome, fnv1a};
use crate::files::{self, GameFiles, Stream, View, path};
use crate::text::Encoding;

const USAGE: &str = "usage: headless files list|find|read|project PATH [--encoding E]";

pub fn run(args: &[String]) -> Outcome {
    let usage = || Failure::Usage(USAGE.to_owned());
    let (command, path, encoding) = match args {
        [command, path] => (command, path, "UTF-8"),
        [command, path, option, encoding] if option == "--encoding" => {
            (command, path, encoding.as_str())
        }
        _ => return Err(usage()),
    };
    let command = match command.as_str() {
        "list" => list,
        "find" => find,
        "read" => read,
        "project" => project,
        _ => return Err(usage()),
    };
    let encoding = match encoding {
        "UTF-8" => None,
        name => Some(Encoding::for_name(name).ok_or_else(usage)?),
    };
    let view = View::disk(encoding)
        .enter(&path::canonical(path))
        .ok_or_else(|| Failure::Refused(format!("cannot open {path}")))?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    command(&view, &mut out)?;
    Ok(out.flush()?)
}

fn list(view: &View, out: &mut dyn Write) -> io::Result<()> {
    let mut todo = vec![String::new()];
    while let Some(folder) = todo.pop() {
        let Some(entries) = view.list(&folder) else {
            continue;
        };
        writeln!(out, "{folder}: {}", entries.len())?;
        let mut folders = Vec::new();
        for (_, entry) in entries.iter() {
            let path = path::join(&folder, &entry.name);
            if entry.is_folder {
                writeln!(out, "d\t-\t{path}")?;
                folders.push(path);
            } else {
                let size = view.file_size(&path);
                let size = size.map_or("-".to_owned(), |size| size.to_string());
                writeln!(out, "f\t{size}\t{path}")?;
            }
        }
        todo.extend(folders.into_iter().rev());
    }
    Ok(())
}

/// Calls `answer` for every line of the input.
fn queries(mut answer: impl FnMut(&str) -> io::Result<()>) -> io::Result<()> {
    for line in io::stdin().lock().split(b'\n') {
        answer(&String::from_utf8_lossy(&line?))?;
    }
    Ok(())
}

fn find(view: &View, out: &mut dyn Write) -> io::Result<()> {
    let game = GameFiles::new(view.clone());
    queries(|line| {
        let mut parts = line.splitn(3, '\t');
        let mut part = || parts.next().unwrap_or_default();
        let (kind, folder, name) = (part(), part(), part());
        let answer = match kind {
            "image" => game.find_image(folder, name),
            "music" => game.find_music(name),
            "sound" => game.find_sound(name),
            "font" => game.find_font(name),
            "file" => view.find(&path::join(folder, name), &[]),
            "pattern" => view.find_pattern(&path::join(folder, name)),
            "open-image" => describe(game.open_image(folder, name)),
            "open-music" => describe(game.open_music(name)),
            "open-sound" => describe(game.open_sound(name)),
            "open-font" => describe(game.open_font(name)),
            "open-text" => describe(game.open_text(name)),
            "enter" => view.enter(&path::join(folder, name)).map(|v| v.full_path()),
            "canonical" => Some(path::canonical(name)),
            "join" => Some(path::join(folder, name)),
            "prefixes" => Some(path::prefixes(name).join("|")),
            "split" => {
                let (folder, name) = path::split(name);
                Some(format!("{folder}|{name}"))
            }
            // Changes the disk behind the back of the cache.
            "create" => {
                std::fs::write(name, "new")?;
                Some(String::new())
            }
            "mkdir" => {
                std::fs::create_dir(name)?;
                Some(String::new())
            }
            "remove" => {
                std::fs::remove_file(name)?;
                Some(String::new())
            }
            "clear" => {
                if let Some(folder) = view.subfolder(folder) {
                    folder.clear_cache();
                }
                Some(String::new())
            }
            _ => Some("unknown query".to_owned()),
        };
        writeln!(out, "{}", answer.as_deref().unwrap_or("-"))
    })
}

fn read(view: &View, out: &mut dyn Write) -> io::Result<()> {
    queries(|name| {
        let answer = describe(view.open(name, &[]));
        writeln!(out, "{}", answer.as_deref().unwrap_or("-"))
    })
}

/// Size and checksum of a file.
fn describe(file: io::Result<Stream>) -> Option<String> {
    let file = file.inspect_err(|error| eprintln!("{error}")).ok()?;
    // A link to a folder can be opened, but there is nothing to read.
    let bytes = file.into_bytes().unwrap_or_default();
    Some(format!("{} {:016x}", bytes.len(), fnv1a(&bytes)))
}

fn project(view: &View, out: &mut dyn Write) -> io::Result<()> {
    writeln!(out, "folder {}", view.full_path())?;
    writeln!(out, "type {}", files::project_type(view).name())?;
    writeln!(out, "valid {}", files::is_valid_project(view))?;
    writeln!(out, "2k {}", files::is_rpg2k_project(view))?;
    writeln!(out, "easyrpg {}", files::is_easyrpg_project(view))?;
    let renamed = files::guess_extensions(view)
        .map_or("-".to_owned(), |e| format!("{} {}", e.database, e.map_tree));
    writeln!(out, "renamed {renamed}")?;
    let maps = files::guess_map_extension(view);
    writeln!(out, "maps {}", maps.as_deref().unwrap_or("-"))?;
    for (is_2003, is_japanese) in [(false, false), (false, true), (true, false), (true, true)] {
        let updated = files::is_major_updated(view, is_2003, is_japanese);
        writeln!(out, "updated {updated}")?;
    }
    let archive = files::open_easyrpg_archive(view);
    let archive = archive.map_or("-".to_owned(), |archive| archive.full_path());
    writeln!(out, "archive {archive}")?;
    for game in files::find_games(view, 3, 5) {
        writeln!(out, "game {} {}", game.folder.full_path(), game.kind.name())?;
    }
    Ok(())
}
