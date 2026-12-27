//! `Save.lgs`, switches and variables of all saved games together: `ManiacPatch::GlobalSave` of
//! `src/maniac_patch.cpp`.

use super::game::Game;
use super::output;
use super::switches::Switches;
use super::variables::Variables;
use crate::lcf::{self, Engine, Reader, Writer};
use crate::text::Encoding;

pub(super) const FILE_NAME: &str = "Save.lgs";
const HEADER: &str = "LcfGlobalSave";
const CHUNK_SWITCHES: i32 = 1;
const CHUNK_VARIABLES: i32 = 2;

/// `game_switches_global` and `game_variables_global`
pub struct GlobalSave {
    pub switches: Switches,
    pub variables: Variables,
    /// The file was read, or there is none.
    pub is_open: bool,
}

impl GlobalSave {
    pub fn new(variables: Variables) -> Self {
        Self {
            switches: Switches::default(),
            variables,
            is_open: false,
        }
    }

    /// `Load(lgs_in)`: a list that the file does not have stays as it is.
    fn read(&mut self, bytes: &[u8], encoding: Encoding) -> lcf::Result<()> {
        let mut reader = Reader::new(bytes, encoding);
        let size = reader.int();
        if reader.text(size.into())? != HEADER {
            output::debug(format_args!("This is not a valid global save."));
            return Ok(());
        }
        while !reader.eof() {
            let id = reader.int();
            let size = reader.int() as u32;
            match id {
                CHUNK_SWITCHES => {
                    let switches = reader.items(size, |[byte]: [u8; 1]| byte > 0)?;
                    self.switches.set_data(switches);
                }
                CHUNK_VARIABLES => {
                    let mut variables = reader.items(size / 4, i32::from_le_bytes)?;
                    if !size.is_multiple_of(4) {
                        reader.skip(size % 4);
                        variables.push(0);
                    }
                    self.variables.set_data(variables);
                }
                _ => reader.skip(size),
            }
        }
        Ok(())
    }

    /// `Save(lgs_out)`. The original writes nothing at the end, not even a chunk with ID 0.
    pub(super) fn write(&self, encoding: Encoding) -> Vec<u8> {
        let (switches, variables) = (self.switches.data(), self.variables.data());
        let mut writer = Writer::new(Engine::Rm2k3, encoding);
        writer.sized(|writer| writer.text(HEADER));
        writer.int(CHUNK_SWITCHES);
        writer.int(switches.len() as i32);
        writer.out.extend(switches.iter().map(|on| u8::from(*on)));
        writer.int(CHUNK_VARIABLES);
        writer.int(variables.len() as i32 * 4);
        writer
            .out
            .extend(variables.iter().flat_map(|value| value.to_le_bytes()));
        writer.out
    }
}

/// `GlobalSave::Load`: reads the file if it is not open. It also counts as open if there is none:
/// saving makes it.
pub fn load(game: &mut Game) {
    if !game.env.is_patch_maniac() || game.global_save.is_open {
        return;
    }
    game.global_save.is_open = true;
    let bytes = game.files.save.open(FILE_NAME);
    let Ok(bytes) = bytes.and_then(|file| file.into_bytes()) else {
        return;
    };
    if let Err(error) = game.global_save.read(&bytes, game.env.encoding) {
        // The original ends
        output::debug(format_args!("{error}"));
    }
}

/// `GlobalSave::Save`: writes the file if it is open. False if that failed.
pub fn save(game: &mut Game, close: bool) -> bool {
    if !game.env.is_patch_maniac() || !game.global_save.is_open {
        return true;
    }
    let bytes = game.global_save.write(game.env.encoding);
    if let Err(error) = game.files.save.write(FILE_NAME, &bytes) {
        output::debug(format_args!("{error}"));
        output::warning(format_args!("Maniac ControlGlobalSave: Saving failed"));
        return false;
    }
    game.global_save.is_open = !close;
    true
}

/// `GlobalSave::Close`: without saving. The values stay until the file is read again.
pub fn close(game: &mut Game) {
    game.global_save.is_open = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn global_save() -> GlobalSave {
        GlobalSave::new(Variables::new(-99_999_999, 99_999_999).unwrap())
    }

    fn encoding() -> Encoding {
        Encoding::for_name("1252").unwrap()
    }

    #[test]
    fn a_file_has_both_lists_and_no_end() {
        let mut save = global_save();
        save.switches.set_data(vec![true, false, true]);
        save.variables.set_data(vec![-1, 300]);
        let bytes = save.write(encoding());
        let expected = b"\x0DLcfGlobalSave\x01\x03\x01\x00\x01\x02\x08\xFF\xFF\xFF\xFF\x2C\x01\0\0";
        assert_eq!(bytes, expected);

        let mut other = global_save();
        other.read(&bytes, encoding()).unwrap();
        assert_eq!(other.switches.data(), [true, false, true]);
        assert_eq!(other.variables.data(), [-1, 300]);
    }

    #[test]
    fn damaged_files_are_read_as_far_as_they_go() {
        let mut save = global_save();
        save.variables.set_data(vec![7]);
        // Not a global save
        save.read(b"\x0BLcfSaveData\x02\x00", encoding()).unwrap();
        assert_eq!(save.variables.data(), [7]);
        // An unknown chunk, and a list with a size that no list has
        let bytes = b"\x0DLcfGlobalSave\x09\x02ab\x02\x05\x05\0\0\0\xFF";
        save.read(bytes, encoding()).unwrap();
        assert_eq!(save.variables.data(), [5, 0]);
        // Sizes that nobody has memory for
        for size in [&b"\x8F\xFF\xFF\xFF\x7F"[..], b"\x87\xFF\xFF\xFF\x7F"] {
            let mut bytes = b"\x0DLcfGlobalSave\x01".to_vec();
            bytes.extend(size);
            assert!(save.read(&bytes, encoding()).is_err());
            assert!(save.read(size, encoding()).is_err());
        }
    }
}
