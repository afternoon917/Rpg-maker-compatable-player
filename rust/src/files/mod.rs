//! Files of a game in a folder or an archive, found without regard to case.
//!
//! `View` is a folder, on the disk or inside an archive; `GameFiles` holds the
//! rules by which a game's pictures, sounds and texts are searched in it.
//! `Storage` is the disk or another place of the system, where files can also be written.
//!
//! Not ported yet: the folders of translations.

mod archive;
mod game;
mod lzh;
pub mod path;
mod rtp;
mod save_folder;
mod storage;
mod stream;
mod tar;
mod tree;
mod view;
mod zip;

pub use game::{
    Extensions, Game, GameFiles, ProjectType, find_games, guess_extensions, guess_map_extension,
    is_easyrpg_project, is_major_updated, is_rpg2k_project, is_valid_project, open_easyrpg_archive,
    project_type,
};
pub use rtp::{FoundRtp, Rtp};
pub use save_folder::{SaveFolder, savegame_name};
#[cfg(test)]
pub(crate) use storage::tests::Phone as PhoneForTests;
pub use storage::{Storage, Storages};
pub use stream::{Packed, Stream};
pub use tree::{Entry, Listing};
pub use view::View;
#[cfg(test)]
pub(crate) use view::tests::zip as zip_for_tests;
