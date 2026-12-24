//! The file with the messages of the engine, see `src/output.cpp`.

use std::fs::File;
use std::io::{self, Write};
use std::sync::Mutex;
use std::time::Instant;

use crate::engine::output::Level;
use crate::files::Storages;

/// What an old file keeps
const MAX_SIZE: usize = 1 << 20;

static LOG: Mutex<Option<Log>> = Mutex::new(None);

struct Log {
    file: File,
    start: Instant,
}

/// From now on [`write`] appends to this file. `None` closes the one before.
pub fn open(storages: &Storages, path: Option<&str>) -> io::Result<()> {
    let log = path.map(|path| {
        let (top, path) = storages.locate(path);
        // An app is often ended from outside, so the file is cut at the start
        if top
            .file_size(&path)
            .is_some_and(|size| size > MAX_SIZE as u64)
        {
            let old = top.open_exact(&path)?.into_bytes()?;
            let rest = &old[old.len().saturating_sub(MAX_SIZE)..];
            let line = rest.iter().position(|&byte| byte == b'\n');
            top.write(&path, &rest[line.map_or(0, |line| line + 1)..])?;
        }
        let mut file = top.append(&path)?;
        writeln!(file, "--- easyrpg {} ---", env!("CARGO_PKG_VERSION"))?;
        let start = Instant::now();
        Ok::<_, io::Error>(Log { file, start })
    });
    *LOG.lock().unwrap_or_else(|error| error.into_inner()) = log.transpose()?;
    Ok(())
}

/// One line: the time since the start, the kind and the message
pub fn write(level: Level, message: &str) {
    let mut log = LOG.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(Log { file, start }) = &mut *log {
        let time = start.elapsed().as_secs_f32();
        let line = format!("[{time:9.3}] {}: {message}\n", level.name());
        // There is nobody to tell that the log cannot be written
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::engine::testing::TestFolder;

    #[test]
    fn the_file_does_not_grow_for_ever() {
        let folder = TestFolder::new("log");
        let path = folder.0.join("log").display().to_string();
        let disk = Storages::default();
        fs::write(&path, b"old line\n".repeat(MAX_SIZE / 9 + 5)).unwrap();
        open(&disk, Some(&path)).unwrap();
        write(Level::Warning, "two\nlines");
        open(&disk, Some(&format!("{path}/none"))).unwrap_err();
        open(&disk, None).unwrap();
        write(Level::Warning, "nowhere");
        let log = fs::read_to_string(&path).unwrap();
        assert!(log.len() < MAX_SIZE + 100);
        assert!(log.starts_with("old line\nold line\n"));
        assert!(log.ends_with("] Warning: two\nlines\n"));
    }
}
