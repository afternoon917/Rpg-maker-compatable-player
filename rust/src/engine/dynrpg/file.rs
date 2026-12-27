//! `Save01.dyn` and so on, what the plugins keep: `Game_DynRpg::LoadPluginData` and `Save`.
//!
//! `DYNSAVE1`, then for each plugin its name and its data, both with their length before them.

use super::Plugin;
use crate::engine::game::Game;

const MAGIC: &[u8; 8] = b"DYNSAVE1";

/// Longer names or data end the reading. The original asks for as much memory as the file says.
const MAX_LENGTH: u32 = 1 << 24;

pub fn make(game: &Game) -> Vec<u8> {
    let mut file = MAGIC.to_vec();
    let mut add = |bytes: &[u8]| {
        file.extend((bytes.len() as u32).to_le_bytes());
        file.extend(bytes);
    };
    for plugin in &game.dynrpg.plugins {
        add(plugin.identifier().as_bytes());
        add(&plugin.save(game));
    }
    file
}

/// The rest of the file, read like a stream of the original: a buffer that the file does not fill
/// keeps the rest of what was in it, and a plugin gets it nevertheless.
struct Reader<'a> {
    rest: &'a [u8],
    has_failed: bool,
    length: [u8; 4],
    buffer: Vec<u8>,
}

impl Reader<'_> {
    fn copy(rest: &mut &[u8], to: &mut [u8]) -> bool {
        let count = to.len().min(rest.len());
        let (bytes, after) = rest.split_at(count);
        to[..count].copy_from_slice(bytes);
        *rest = after;
        count == to.len()
    }

    /// The length of what follows. `None` if it is too large.
    fn read_length(&mut self) -> Option<u32> {
        self.has_failed |= !Self::copy(&mut self.rest, &mut self.length);
        Some(u32::from_le_bytes(self.length)).filter(|length| *length <= MAX_LENGTH)
    }

    /// Fills `buffer` with this many bytes.
    fn read(&mut self, length: u32) {
        self.buffer.resize(length as usize, 0);
        self.has_failed |= !Self::copy(&mut self.rest, &mut self.buffer);
    }
}

/// Gives each plugin its data. False if this is no such file.
pub fn load(plugins: &mut [Plugin], game: &mut Game, file: &[u8]) -> bool {
    let Some(rest) = file.strip_prefix(MAGIC) else {
        return false;
    };
    let mut reader = Reader {
        rest,
        has_failed: false,
        length: [0; 4],
        buffer: MAGIC.to_vec(),
    };
    while !reader.has_failed {
        let Some(length) = reader.read_length() else {
            break;
        };
        if reader.has_failed {
            // The end. The original goes on once more with a length that nothing has set
            break;
        }
        reader.read(length);
        let name = &reader.buffer;
        let plugin = (plugins.iter_mut()).find(|plugin| is_name(name, plugin.identifier()));
        let Some(length) = reader.read_length() else {
            break;
        };
        match plugin {
            Some(plugin) if length > 0 => {
                reader.read(length);
                plugin.load(game, &reader.buffer);
            }
            Some(_) => {}
            // Of a plugin that is not there
            None => reader.rest = reader.rest.get(length as usize..).unwrap_or_default(),
        }
    }
    true
}

/// `strncmp` with the length of `name`: the start of an identifier is enough.
fn is_name(name: &[u8], identifier: &str) -> bool {
    let mut identifier = identifier.bytes();
    for &byte in name {
        if byte != identifier.next().unwrap_or(0) {
            return false;
        }
        if byte == 0 {
            break;
        }
    }
    true
}
