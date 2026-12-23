//! What `RPG_RT.exe` says about the engine: `src/exe_reader.cpp`.

use crate::engine::constants::ConstantOverrides;

pub struct ExeReader<'a> {
    pub data: &'a [u8],
}

/// `FileInfo`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo {
    pub version: u64,
    pub logos: i32,
    pub version_str: String,
    pub code_size: u32,
    pub cherry_size: u32,
    pub geep_size: u32,
    pub is_amd64: bool,
    pub is_easyrpg_player: bool,
    pub maniac_patch_version: i32,
    pub code_ofs: u32,
}

impl FileInfo {
    /// `GetEngineType`: bits of [`engine_type`](crate::engine::env::engine_type) and the
    /// version of the Maniac patch.
    pub fn engine_type(&self) -> (i32, i32) {
        todo!("Setup")
    }
}

impl<'a> ExeReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub fn file_info(&self) -> FileInfo {
        todo!("Setup")
    }

    pub fn overridden_game_constants(&self) -> ConstantOverrides {
        todo!("Setup")
    }
}
