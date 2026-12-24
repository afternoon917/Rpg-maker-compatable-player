//! What the drawing itself does, with the frame around the map: images, order, transitions
//! of scenes.

use super::*;
use crate::engine::testing::Image;

const PALETTE: [[u8; 3]; 4] = [[255, 0, 255], [200, 40, 10], [10, 220, 60], [5, 30, 250]];

/// Stripes with holes, larger than the screen in one direction and smaller in the other
fn frame_image() -> Image {
    Image::new(330, 200, &PALETTE, |x, y| (x / 7 + y / 5) % 4)
}

fn database_with_frame() -> Database {
    let mut database = database_of(2003);
    database.system.show_frame = true;
    database.system.frame_name = "frame".into();
    database
}

#[test]
fn frame_of_all_kinds_of_files() {
    let database = database_with_frame();
    let image = frame_image();
    for (file, bytes) in [
        ("Frame/frame.png", image.png()),
        ("Frame/frame.bmp", image.bmp()),
        ("Frame/frame.xyz", image.xyz()),
    ] {
        compare_with_original(&Case {
            pixels: Some(2),
            frames: 20,
            files: vec![(file, bytes)],
            ..Case::new("frame", &database, vec![map_with(vec![])])
        });
    }
}

/// Neither RPG Maker 2000 nor a switched off frame loads a file.
#[test]
fn no_frame() {
    let mut hidden = database_with_frame();
    hidden.system.show_frame = false;
    let mut old = database_with_frame();
    old.system.ldb_id = 2000;
    for database in [hidden, old] {
        let game = compare_with_original(&Case {
            pixels: Some(2),
            frames: 20,
            files: vec![("Frame/frame.png", frame_image().png())],
            ..Case::new("no-frame", &database, vec![map_with(vec![])])
        });
        let screen = game.view.screen().unwrap();
        assert!(screen.pixels().iter().all(|pixel| pixel & 0xFF_FFFF == 0));
    }
}
