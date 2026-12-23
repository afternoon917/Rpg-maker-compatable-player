//! Sizes of pictures. Only these can change the state before drawing is ported (M3).

use super::game::Game;
use super::output;
use crate::gfx::image::ImageInfo;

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
/// if there is none or it is damaged. Reads the file each time.
pub fn size(game: &Game, kind: Kind, name: &str) -> (i32, i32) {
    // The largest size of both kinds
    const DUMMY: (i32, i32) = (640, 480);

    let folder = kind.folder();
    let Ok(file) = game.files.open_image(folder, name) else {
        output::warning(format_args!("Image not found: {folder}/{name}"));
        return DUMMY;
    };
    let bytes = file.into_bytes().unwrap_or_default();
    let Some(image) = ImageInfo::read(&bytes) else {
        output::warning(format_args!("Invalid image: {folder}/{name}"));
        return DUMMY;
    };
    // An active translation allows them too (M6)
    let allows_colors = game.env.has_easyrpg_extensions() || game.env.is_patch_maniac();
    if image.bits_per_pixel > 8 && !allows_colors {
        output::warning(format_args!(
            "Image {folder}/{name} has a bit depth of {} that is not supported by RPG_RT. Enable \
             EasyRPG Extensions or Maniac Patch to load such images.",
            image.bits_per_pixel
        ));
        return DUMMY;
    }
    (image.width, image.height)
}
