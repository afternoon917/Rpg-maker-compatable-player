//! What is decided before a game runs, for small games with other files and options.
//! `reference/check_setup.py` and `check_exe.py` compare many more with the original.

use super::exe_reader::utf16;
use super::*;
use crate::engine::env::engine_type::{ENGLISH, MAJOR_UPDATED, RPG2K, RPG2K3};
use crate::engine::testing::{
    self, Case, TestFolder, compare_with_original, map_with, tree, write_game,
};
use crate::lcf::{Sound, TestBattler, Troop};

type Files<'a> = Vec<(&'a str, Vec<u8>)>;

/// Loads a game with map 1 and these files. `name` is for the temporary folder.
fn load_game(
    name: &str,
    db: &Database,
    files: Files,
    options: &[&str],
) -> Result<GameSetup, String> {
    let folder = TestFolder::new(name);
    let case = Case {
        files,
        ..Case::new(name, db, vec![map_with(Vec::new())])
    };
    write_game(&folder.0, &case);
    load_folder(&folder, options)
}

fn load_folder(folder: &TestFolder, options: &[&str]) -> Result<GameSetup, String> {
    let project = ["--project-path", folder.0.to_str().unwrap()];
    let options = [&project, options].concat();
    let options: Vec<String> = options.into_iter().map(str::to_owned).collect();
    let command_line = command_line::parse(&options);
    load(
        Folders::open(&command_line, None, &Storages::default())?,
        &command_line,
    )
}

/// `RPG_RT.ini` without an encoding, so that it has to be found
const INI: &[u8] = b"[RPG_RT]\nGameTitle=test\n";

fn database(ldb_id: i32) -> Database {
    let mut db = testing::database();
    db.system.ldb_id = ldb_id;
    db
}

/// The original finds only some of them, because it searches a list that is not sorted.
#[test]
fn folders_that_exist_twice() {
    let files = vec![("Music/a", vec![]), ("MUSIC/b", vec![])];
    let setup = load_game("twice", &database(2000), files, &[]).unwrap();
    let [first, second] = &setup.messages[..] else {
        panic!("{:?}", setup.messages);
    };
    assert!(first.text.to_lowercase() == "the folder \"music\" exists twice.");
    assert!(
        second
            .text
            .starts_with("This can lead to file not found errors.")
    );
}

/// `RPG_RT.exe` with logos, a version for the product and further texts of the resources
fn program(logos: &[&str], version: Option<[u16; 4]>, texts: &str, code_size: u32) -> Vec<u8> {
    const RVA: u32 = 0x1000;
    let u32s = |numbers: &[u32]| -> Vec<u8> {
        numbers
            .iter()
            .flat_map(|number| number.to_le_bytes())
            .collect()
    };
    // Tables have 16 bytes and 8 for each entry. Numbers of the upper half are places
    let table = |names: u32, ids: u32, entries: &[(u32, u32)]| {
        let entries = entries.iter().flat_map(|&(id, value)| [id, value]);
        let entries: Vec<u32> = entries.collect();
        [u32s(&[0, 0, 0, ids << 16 | names]), u32s(&entries)].concat()
    };
    const PLACE: u32 = 1 << 31;
    let mut data = Vec::new();
    let mut put = |bytes: Vec<u8>| {
        let place = 0x400 + data.len() as u32;
        data.extend(bytes);
        place
    };
    let name = |text: &str| [vec![text.len() as u8, 0], utf16(text)].concat();
    // A resource has a table of its languages
    let resource = |content: Vec<u8>, put: &mut dyn FnMut(Vec<u8>) -> u32| {
        let size = content.len() as u32;
        let content = put(content);
        let content = put(u32s(&[RVA + content, size, 0, 0]));
        PLACE | put(table(0, 1, &[(1033, content)]))
    };
    let mut top = Vec::new();
    if !logos.is_empty() {
        let mut entries = Vec::new();
        for logo in logos {
            let content = [&b"XYZ1"[..], logo.as_bytes()].concat();
            entries.push((PLACE | put(name(logo)), resource(content, &mut put)));
        }
        let table = table(logos.len() as u32, 0, &entries);
        top.push((PLACE | put(name("XYZ")), PLACE | put(table)));
    }
    if let Some(version) = version {
        let [a, b, c, d] = version.map(u32::from);
        let numbers = [0xFEEF_04BD, 0x10000, 0, 0, a << 16 | b, c << 16 | d];
        let content = [utf16("VS"), u32s(&numbers), utf16(texts)].concat();
        let content = resource(content, &mut put);
        top.push((16, PLACE | put(table(0, 1, &[(1, content)]))));
    }
    let names = u32::from(!logos.is_empty());
    let mut resources = table(names, top.len() as u32 - names, &top);
    resources.resize(0x400, 0);
    resources.extend(data);

    let mut file = vec![0; 0x3C];
    file.extend(u32s(&[0x40]));
    file.extend(b"PE\0\0\x4c\x01\x02\0");
    file.extend([0; 12]);
    file.extend(b"\xe0\0\0\0\x0b\x01");
    file.resize(0x58 + 0x60 + 16, 0);
    file.extend(u32s(&[RVA, resources.len() as u32]));
    file.resize(0x58 + 0xE0, 0);
    let first = file.len() as u32 + 80;
    let size = resources.len() as u32;
    for (name, fields) in [
        (b".rsrc\0\0\0", [size, RVA, size, first]),
        (b"CODE\0\0\0\0", [code_size, 0x100000, 0, first + size]),
    ] {
        file.extend(name);
        file.extend(u32s(&fields));
        file.extend([0; 16]);
    }
    file.extend(resources);
    file
}

#[test]
fn engine_of_a_program() {
    let english = RPG2K3 | MAJOR_UPDATED | ENGLISH;
    let one = &["LOGO1"][..];
    let three = &["LOGO1", "LOGO2", "LOGO3"][..];
    for (logos, version, texts, code_size, expected) in [
        (three, None, "", 0, (RPG2K, 0)),
        (one, None, "", 0xB0000, (RPG2K | MAJOR_UPDATED, 0)),
        (one, None, "", 0xB0001, (RPG2K3, 0)),
        (one, None, "", 0xC7400, (RPG2K3 | MAJOR_UPDATED, 0)),
        (
            one,
            Some([1, 6, 0, 0]),
            "",
            0,
            (RPG2K | MAJOR_UPDATED | ENGLISH, 0),
        ),
        (one, Some([1, 0, 4, 9]), "", 0, (RPG2K3, 0)),
        (one, Some([1, 0, 8, 0]), "", 0, (RPG2K3 | MAJOR_UPDATED, 0)),
        (one, Some([1, 1, 2, 1]), "", 0, (english, 0)),
        (&[], Some([1, 1, 2, 1]), "", 0, (english, 1)),
        (
            &[],
            Some([1, 1, 2, 1]),
            "StringFileInfo Maniacs, v220618",
            0,
            (english, 220618),
        ),
        (
            one,
            Some([1, 0, 8, 0]),
            "StringFileInfo EasyRPGPlayer",
            0,
            (0, 0),
        ),
        (one, Some([2, 0, 0, 0]), "", 0, (0, 0)),
    ] {
        let program = program(logos, version, texts, code_size);
        let program = ExeReader::new(&program);
        let info = program.file_info();
        assert_eq!(info.engine_type(), expected, "{info}");
        assert_eq!(program.logos().len(), logos.len());
    }
    for damaged in [&b""[..], b"MZ", &[0xFF; 0x200]] {
        let program = ExeReader::new(damaged);
        assert_eq!(program.file_info(), Default::default());
        assert!(program.logos().is_empty());
    }
}

#[test]
fn engine_of_a_game() {
    let engine = |ldb_id, files: Files, options: &[&str]| {
        let game = load_game("engine", &database(ldb_id), files, options).unwrap();
        game.env.config.engine
    };
    assert_eq!(engine(2000, vec![], &[]), RPG2K);
    assert_eq!(engine(2003, vec![], &[]), RPG2K3 | MAJOR_UPDATED);
    let music = || vec![("Music/a.mp3", vec![])];
    assert_eq!(engine(2000, music(), &[]), RPG2K | MAJOR_UPDATED);
    // Japanese games mostly have the newer one
    let japanese = ["--encoding", "932"];
    assert_eq!(engine(2000, vec![], &japanese), RPG2K | MAJOR_UPDATED);
    let library = vec![("Ultimate_RT_EB.dll", vec![])];
    let english = RPG2K3 | MAJOR_UPDATED | ENGLISH;
    assert_eq!(engine(2003, library, &[]), english);

    // The program knows it better, the player best
    let program = |version| program(&["LOGO1"], Some(version), "", 0);
    let files = || {
        vec![
            ("RPG_RT.exe", program([1, 1, 2, 1])),
            ("old.exe", program([1, 0, 0, 0])),
        ]
    };
    assert_eq!(engine(2000, files(), &[]), english);
    assert_eq!(engine(2000, files(), &["--engine-path", "old.exe"]), RPG2K3);
    assert_eq!(engine(2000, files(), &["--engine", "2000"]), RPG2K);
    let mut files = files();
    files.push(("EasyRPG.ini", b"[Game]\nEngine=rpg2kv150\n".to_vec()));
    assert_eq!(engine(2000, files, &[]), RPG2K | MAJOR_UPDATED);

    let mut english = database(2000);
    english.version = 1;
    let game = load_game("engine", &english, vec![], &[]).unwrap();
    assert_eq!(game.env.config.engine, RPG2K | MAJOR_UPDATED | ENGLISH);
}

#[test]
fn patches_by_files_and_options() {
    let config = |files: &[&'static str], options: &[&str]| {
        let files = files.iter().map(|&file| (file, Vec::new())).collect();
        let game = load_game("patches", &database(2003), files, options);
        game.unwrap().env.config
    };
    let found = config(
        &[
            "harmony.dll",
            "DynLoader.dll",
            "accord.dll",
            "Destiny.dll",
            "warp.dll",
        ],
        &[],
    );
    assert!(found.patch_key_patch && found.patch_dynrpg && found.patch_destiny);
    assert_eq!((found.patch_maniac, found.patch_powermode), (1, 1));
    // An option for any patch says that nothing is to be searched
    let set = config(&["harmony.dll", "accord.dll"], &["--no-patch-dynrpg"]);
    assert!(!set.patch_key_patch && set.patch_maniac == 0);

    let aep = config(&[], &["--patch-better-aep", "2"]);
    assert!(aep.new_game && aep.patch_better_aep == 2);
    let mut config = config(
        &[],
        &[
            "--patch-monsca",
            "-atk",
            "7",
            "--patch-explus",
            "-var",
            "5",
            "-var",
            "6",
            "--patch-maniac",
        ],
    );
    assert_eq!(
        config::describe_patches(&mut config),
        "Maniac Patch (1), MonSca (1001, 1002, 7, 1004, 1005, 1006, 1007, 1008, 1009, 1010, 1001, 0), EXPlus (5, 6)"
    );
}

#[test]
fn encodings_with_and_without_files() {
    let encode = |page: &str, text: &str| Encoding::for_name(page).unwrap().encode(text);
    // As the bytes are in the file: here every byte is a character
    let raw = |page: &str, text: &str| Encoding::BYTES.decode(&encode(page, text));
    let mut db = database(2003);
    db.system.system_name = raw("932", "システム");
    db.system.cursor_se = Sound {
        name: raw("932", "カーソル"),
        ..Default::default()
    };
    db.terms.encounter = raw("932", "モンスターが現れた！");
    let page = |name: &str, files: &[&str], options: &[&str]| {
        let folder = TestFolder::new(name);
        let case = Case::new(name, &db, vec![]);
        write_game(&folder.0, &case);
        std::fs::write(folder.0.join("RPG_RT.ldb"), db.write(Encoding::BYTES)).unwrap();
        std::fs::write(folder.0.join("RPG_RT.ini"), INI).unwrap();
        for file in files {
            let file = folder.0.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"").unwrap();
        }
        let game = load_folder(&folder, options).unwrap();
        (
            game.env.encoding.code_page(),
            game.env.db.system.system_name.clone(),
        )
    };
    let japanese = (Some(932), "システム".to_owned());
    assert_eq!(page("encoding", &[], &[]), japanese);
    assert_eq!(page("encoding", &[], &["--encoding", "auto"]), japanese);
    let (number, _) = page("encoding", &[], &["--encoding", "1252"]);
    assert_eq!(number, Some(1252));
    // Files in another encoding that is possible, too
    let chinese = Encoding::for_name("936").unwrap();
    let [system, cursor] = [&db.system.system_name, &db.system.cursor_se.name]
        .map(|name| chinese.decode(&Encoding::BYTES.encode(name)));
    let files = [
        format!("System/{system}.png"),
        format!("Sound/{cursor}.wav"),
    ];
    let (number, _) = page("encoding", &[&files[0], &files[1]], &[]);
    assert_eq!(number, Some(936));
    let (number, _) = page("encoding", &[&files[0]], &[]);
    assert_eq!(number, Some(932), "one is missing");
}

#[test]
fn errors() {
    let db = database(2003);
    let error = |files, options: &[&str]| load_game("errors", &db, files, options).err().unwrap();
    let option = |option, value| error(vec![], &[option, value]);
    assert_eq!(option("--encoding", "xyz"), "Invalid encoding: xyz.");
    assert_eq!(option("--save-path", "/none"), "Invalid --save-path /none");
    assert_eq!(
        option("--language-path", "/none"),
        "Invalid --language-path /none"
    );
    let file = |name, bytes: &[u8]| error(vec![(name, bytes.to_vec())], &[]);
    let wrong = "This is not a valid RPG2000 ";
    assert_eq!(
        file("RPG_RT.ldb", b"\x05Hello"),
        format!("{wrong}database.")
    );
    assert_eq!(
        file("RPG_RT.lmt", b"\x05Hello"),
        format!("{wrong}map tree.")
    );

    let empty = TestFolder::new("no-game");
    let error = load_folder(&empty, &[]).err().unwrap();
    assert!(error.starts_with("No valid game was found."));
}

/// "Sacred Tears TRUE" has 1 added to every byte of the map tree.
#[test]
fn changed_map_tree() {
    let engine = crate::lcf::Engine::Rm2k3;
    let tree = tree().write(engine, Encoding::BYTES);
    let hidden = tree.iter().map(|byte| byte.wrapping_add(1)).collect();
    let files = vec![("RPG_RT.lmt", hidden)];
    let game = load_game("tears", &database(2003), files, &[]).unwrap();
    assert_eq!(game.env.tree.start.party_map_id, 1);
}

#[test]
fn languages_and_saved_games() {
    let load = |files: &[&'static str]| {
        let files = files.iter().map(|&file| (file, Vec::new())).collect();
        let game = load_game("languages", &database(2003), files, &[]).unwrap();
        let names = game.env.languages.into_iter();
        let names: Vec<_> = names.map(|language| language.name).collect();
        (names, game.files.save.has_savegame())
    };
    let meta = "Language/default/Meta.ini";
    let (languages, has_savegame) = load(&["Language/de/x.po", meta, "Save16.lsd"]);
    assert_eq!((languages, has_savegame), (vec!["de".to_owned()], false));
    let (languages, has_savegame) = load(&["LANGUAGE/Default/x.po", "save15.LSD"]);
    assert_eq!(
        (languages, has_savegame),
        (vec!["Default".to_owned()], true)
    );
}

#[test]
fn size_and_title_of_the_window() {
    let load = |ini: &[u8]| {
        let files = vec![("RPG_RT.ini", ini.to_vec())];
        let game = load_game("window", &database(2003), files, &[]).unwrap();
        (game.env.screen_width, game.env.screen_height, game.title)
    };
    assert_eq!(load(INI), (320, 240, "test".into()));
    let ini = b"[RPG_RT]\nWinW=416\nWinH=x\n";
    assert_eq!(load(ini), (416, 240, "EasyRPG Player".into()));
}

/// The original decides the same: engine, patches, limits, logos and encoding show in the
/// state and in the length of the start.
#[test]
fn starts_like_the_original() {
    let program = |version| program(&["LOGO1"], Some(version), "", 0);
    let logos = vec![("Logo/LOGO1.png", vec![]), ("Logo/LOGO2.bmp", vec![])];
    for (name, ldb_id, title, files, options) in [
        (
            "english",
            2003,
            false,
            vec![("RPG_RT.exe", program([1, 1, 2, 1]))],
            &[][..],
        ),
        (
            "old",
            2003,
            false,
            vec![("RPG_RT.exe", program([1, 0, 0, 0]))],
            &[],
        ),
        ("rpg2000", 2003, false, vec![], &["--engine", "2000"]),
        ("maniac", 2003, false, vec![("accord.dll", vec![])], &[]),
        (
            "powermode",
            2003,
            true,
            vec![("warp.dll", vec![]), ("Save02.lsd", vec![])],
            &[],
        ),
        ("logos", 2000, true, logos, &[]),
        (
            "position",
            2000,
            false,
            vec![],
            &["--start-position", "3", "--start-map-id", "2"],
        ),
        (
            "party",
            2000,
            false,
            vec![],
            &["--start-party", "2", "9", "1"],
        ),
        ("hidden", 2003, true, vec![], &["--hide-title"]),
    ] {
        let mut db = database(ldb_id);
        db.actors = (1..=2)
            .map(|id| crate::lcf::Actor {
                id,
                name: format!("actor {id}"),
                ..Default::default()
            })
            .collect();
        compare_with_original(&Case {
            frames: if title { 400 } else { 20 },
            title,
            files,
            options,
            ..Case::new(name, &db, vec![map_with(vec![]), map_with(vec![])])
        });
    }
}

/// `--battle-test` up to the battle itself, which is not ported yet
#[test]
fn battle_test() {
    let mut db = database(2003);
    db.troops = vec![Troop {
        id: 1,
        ..Default::default()
    }];
    db.actors = vec![crate::lcf::Actor {
        id: 1,
        final_level: 50,
        ..Default::default()
    }];
    db.system.battletest_data = vec![TestBattler {
        id: 1,
        level: 7,
        weapon_id: 0x1234_0005,
        ..Default::default()
    }];
    let play = |troop_id| {
        compare_with_original(&Case {
            title: true,
            options: &["--battle-test", troop_id],
            ..Case::new("battle", &db, vec![])
        })
    };
    let game = play("1");
    assert_eq!(game.report.missing_scene, Some("Battle"));
    assert_eq!(game.party.data.party, [1]);
    assert_eq!(game.actors.get(1).unwrap().level(), 7);
    assert!(game.env.debug_flag);
    let game = play("2");
    let error = "BattleTest: Invalid Monster Party ID 2";
    assert_eq!(game.report.error.as_deref(), Some(error));
}

#[test]
fn extra_font_of_a_game() {
    let width = |files: Files| {
        let game = load_game("exfont", &database(2000), files, &[]).unwrap();
        game.env.fonts.exfont().width()
    };
    let picture = crate::gfx::image::files::png;
    assert_eq!(width(vec![]), 156);
    assert_eq!(width(vec![("ExFont.png", picture(24, 12))]), 24);
    let both = vec![
        ("ExFont.png", picture(24, 12)),
        ("Font/ExFont.png", picture(36, 12)),
    ];
    assert_eq!(width(both), 36);
    // A file that is no picture leaves the built-in one
    assert_eq!(width(vec![("Font/ExFont.png", b"text".to_vec())]), 156);
}
