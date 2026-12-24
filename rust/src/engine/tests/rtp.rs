//! Games that use files of the Run Time Package

use super::drawing_windows::noise;
use super::messages::message;
use super::*;
use crate::files::zip_for_tests;
use flate2::{Compression, write::DeflateEncoder};
use std::io::Write;

/// A folder with an RTP that has only these files. Pictures are `(folder, name)`.
fn rtp_folder(name: &str, files: &[&str]) -> TestFolder {
    let folder = TestFolder::new(name);
    for (seed, file) in files.iter().enumerate() {
        let (width, height) = match file.split_once('/').unwrap().0 {
            "System" => (160, 80),
            "ChipSet" => (480, 256),
            "CharSet" => (288, 256),
            "FaceSet" => (192, 192),
            _ => (100, 60),
        };
        let path = folder.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, noise(width, height, seed).png()).unwrap();
    }
    folder
}

fn named(code: i32, name: &str, parameters: &[i32]) -> EventCommand {
    text_command(code, 0, name, parameters)
}

fn picture(id: i32, name: &str) -> EventCommand {
    let x = 40 * id;
    let parameters = [id, 0, x, 120, 0, 100, 0, 100, 100, 100, 100, 100, 0, 0];
    named(EventCommand::SHOW_PICTURE, name, &parameters)
}

/// The names of system, tiles, player, face and three pictures
type Names = [&'static str; 7];

fn play(name: &str, ldb_id: i32, names: Names, ini: &str, options: &[&str]) {
    let [system, tiles, player, face, pictures @ ..] = names;
    let mut database = database_of(ldb_id);
    database.system.system_name = system.into();
    database.chipsets[0].chipset_name = tiles.into();
    database.system.party = vec![1];
    database.actors = vec![lcf::Actor {
        id: 1,
        character_name: player.into(),
        ..Default::default()
    }];
    let mut list = vec![
        named(EventCommand::CHANGE_FACE_GRAPHIC, face, &[3, 0, 0]),
        message("Hello"),
    ];
    list.extend((1..).zip(pictures).map(|(id, name)| picture(id, name)));
    list.push(wait(5));
    list.push(command(EventCommand::ERASE_EVENT, &[]));
    let start = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 8, 3, start, list)]);
    let ini = format!("[RPG_RT]\n{ini}\n[EasyRPG]\nEncoding=932\n");
    let game = compare_with_original(&Case {
        pixels: Some(0),
        title: true,
        frames: 350,
        keys: |frame| match frame {
            // Title
            90 => vec![Button::Decision],
            0..90 => vec![],
            _ => taps(frame),
        },
        encoding: "932",
        files: vec![("RPG_RT.ini", ini.into_bytes())],
        options,
        ..Case::new(name, &database, vec![map])
    });
    assert!(!game.map.events[0].data.base.active, "too few frames");
}

const JAPANESE: Names = [
    "システム",
    "基本",
    "主人公1",
    "主人公1",
    "extra",
    "cloud",
    "ＥＸＴＲＡ",
];

/// Those of the official one in English, and a picture that belongs to none
const ENGLISH_FILES: [&str; 7] = [
    "System/system.png",
    "ChipSet/world.png",
    "CharSet/Actor1.png",
    "FaceSet/actor1.PNG",
    "FaceSet/people1.png",
    "Picture/extra.png",
    "CharSet/people2.png",
];

/// The files have other names in the RTP that is installed. A game that says that it needs
/// none gets a warning.
#[test]
fn names_of_another_rtp() {
    let folder = rtp_folder("rtp-english", &ENGLISH_FILES);
    let options = ["--rtp-path", folder.0.to_str().unwrap()];
    for flag in ["FullPackageFlag=1", "FullPackageFlag=0", ""] {
        play("rtp", 2000, JAPANESE, flag, &options);
    }
}

/// The warnings are about each file, not about the RTP.
#[test]
fn no_rtp() {
    let folder = rtp_folder("rtp-unused", &ENGLISH_FILES);
    let path = folder.0.to_str().unwrap();
    play("rtp-missing", 2000, JAPANESE, "FullPackageFlag=0", &[]);
    play(
        "rtp-missing",
        2003,
        JAPANESE,
        "",
        &["--rtp-path", "missing"],
    );
    let options = ["--no-rtp", "--rtp-path", path];
    play("rtp-disabled", 2000, JAPANESE, "", &options);
}

/// Two folders, and a game whose RTP is only known after some files: at first some names are in
/// more than one, and others in none.
#[test]
fn several_folders() {
    let known = rtp_folder(
        "rtp-korean",
        &[
            "System/시스템.png",
            "ChipSet/배.png",
            "CharSet/주인공1.png",
            "FaceSet/일반1.png",
            "Panorama/새벽1.png",
        ],
    );
    let other = rtp_folder("rtp-other", &["CharSet/mine.png", "Picture/extra.png"]);
    let paths = [&other, &known].map(|folder| folder.0.to_str().unwrap());
    let list = format!("{};;{}/../nothing:{}", paths[0], paths[0], paths[1]);
    for names in [
        ["system", "ship", "hero1", "faces1", "extra", "x", "y"],
        ["system", "ship", "mine", "people", "extra", "x", "y"],
        ["", "boat", "protagonist1", "general1", "extra", "x", "y"],
        ["系統", "船", "主角1", "一般1", "extra", "x", "y"],
        ["system2", "", "actor1", "hero1", "extra", "x", "y"],
    ] {
        play("rtp-several", 2003, names, "", &["--rtp-path", &list]);
    }
}

/// Puts numbers of 32 bits into a file.
fn write(bytes: &mut [u8], places: [usize; 2], value: u32) {
    for at in places {
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
}

/// The original opens an RTP in an archive too. The names tell what is wrong with the files.
#[test]
fn damaged_archives() {
    let content = noise(100, 60, 3).png();
    let mut deflated = DeflateEncoder::new(Vec::new(), Compression::fast());
    deflated.write_all(&content).unwrap();
    let deflated = deflated.finish().unwrap();
    let files = [
        ("Picture/good.png", &content),
        ("Picture/deflated.png", &deflated),
        ("Picture/compressed.png", &content),
        ("Picture/uncompressed.png", &content),
        ("Picture/zip64.png", &content),
        ("Picture/method.png", &content),
        ("Picture/cut.png", &deflated),
        ("Picture/empty.png", &deflated),
        // With only one folder in it, that would be the RTP
        ("Panorama/other.png", &content),
    ];
    let mut zip = zip_for_tests(&files.map(|(name, bytes)| (name, &bytes[..])));
    let headers = |signature: &[u8]| -> Vec<usize> {
        let at = (0..zip.len()).filter(|at| zip[*at..].starts_with(signature));
        at.collect()
    };
    let (local, central) = (headers(b"PK\x03\x04"), headers(b"PK\x01\x02"));
    // Both headers of a file have both sizes.
    let compressed = |file: usize| [local[file] + 18, central[file] + 20];
    let uncompressed = |file: usize| [local[file] + 22, central[file] + 24];
    write(&mut zip, [compressed(2)[0]; 2], 5);
    write(&mut zip, [uncompressed(3)[0]; 2], 6);
    write(&mut zip, uncompressed(4), u32::MAX);
    write(&mut zip, compressed(6), 40);
    for (file, size) in [(1, content.len()), (6, content.len()), (7, 0)] {
        write(&mut zip, uncompressed(file), size as u32);
    }
    for (file, method) in [(1, 8), (5, 12), (6, 8), (7, 8)] {
        zip[local[file] + 8] = method;
    }

    let folder = TestFolder::new("rtp-damaged");
    std::fs::write(folder.0.join("rtp.zip"), zip).unwrap();
    // Without its end
    let tar = [b"no archive".to_vec(), vec![0; 90]].concat();
    std::fs::write(folder.0.join("empty.tar"), tar).unwrap();
    let path = |name| folder.0.join(name).to_str().unwrap().to_owned();
    let names = { files.iter() }.filter_map(|(name, _)| name.strip_prefix("Picture/"));
    let list = names.flat_map(|name| [picture(1, name.strip_suffix(".png").unwrap()), wait(8)]);
    let mut list: Vec<_> = list.collect();
    list.push(command(EventCommand::ERASE_EVENT, &[]));
    let start = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 8, 3, start, list)]);
    let rtp = [path("rtp.zip"), path("empty.tar")].join(";");
    let game = compare_with_original(&Case {
        pixels: Some(0),
        title: true,
        frames: 700,
        keys: |frame| match frame {
            90 => vec![Button::Decision],
            _ => vec![],
        },
        options: &["--rtp-path", &rtp],
        ..Case::new("rtp-archives", &database_of(2003), vec![map])
    });
    assert!(!game.map.events[0].data.base.active, "too few frames");
}
