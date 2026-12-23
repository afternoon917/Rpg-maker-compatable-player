//! Sizes of pictures. Only these can change the state before drawing is ported (M3).

use super::game::Game;

/// Folder of a picture
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Panorama,
    Picture,
}

impl Kind {
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Panorama => "Panorama",
            Kind::Picture => "Picture",
        }
    }
}

/// Width and height; those of the picture that the original shows instead (`src/cache.cpp`)
/// if there is none or it is damaged.
pub fn size(game: &Game, kind: Kind, name: &str) -> (i32, i32) {
    todo!("Map and screen: read the header with gfx, keep the result")
}
