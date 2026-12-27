//! Fonts in the folder `Font` of a game, in messages and in text pictures of the Maniac patch,
//! and those of the settings

use super::drawing_windows::noise;
use super::maniac_pictures::{self, TextPicture};
use super::messages::{line, message};
use super::scene_menu::{menu_case, menu_database, presses};
use super::*;
use crate::engine::scene::SceneKind;
use crate::fontfile::shape::tests::make;

/// Letters of any size: `fi` becomes one glyph, `V` moves to `A`. The original cannot open a font
/// without a name.
fn letters() -> Vec<u8> {
    letters_with(Vec::new())
}

fn letters_with(more: Vec<make::Table>) -> Vec<u8> {
    let name = make::words(&[0, 1, 18, 3, 1, 0x409, 1, 2, 0, 0x41]);
    let tables = vec![make::ligature(), make::pair(), (b"name", name)];
    make::font(make::LATIN, &[tables, more].concat())
}

/// Letters where one glyph is a drawing in SVG, which the original cannot show
fn letters_with_drawing(glyph: i32) -> Vec<u8> {
    let list = [0, 0, 10, 0, 0, 1, glyph, glyph, 0, 14, 0, 6];
    let table = [make::words(&list), b"<svg/>".to_vec()].concat();
    letters_with(vec![(b"SVG ", table)])
}

/// A font of bitmaps that only has the small letters, 16 pixels high
pub(super) fn dots() -> Vec<u8> {
    dots_with(14, 3)
}

/// The same with `height` pixels for each letter, `below` of them below the line
fn dots_with(height: usize, below: usize) -> Vec<u8> {
    let ascent = height - 1;
    let mut font = format!(
        "STARTFONT 2.1\nFONT dots\nSIZE 16 75 75\nFONTBOUNDINGBOX 9 {height} 0 -{below}\n\
         STARTPROPERTIES 3\nFAMILY_NAME \"Dots\"\nFONT_ASCENT {ascent}\nFONT_DESCENT 3\n\
         ENDPROPERTIES\nCHARS 26\n",
    );
    for letter in b'a'..=b'z' {
        let width = 4 + letter % 6;
        font += &format!("STARTCHAR {letter}\nENCODING {letter}\nSWIDTH 500 0\n");
        font += &format!(
            "DWIDTH {} 0\nBBX {width} {height} 0 -{below}\nBITMAP\n",
            width + 1
        );
        for row in 0..height {
            let bits = u32::from(letter).wrapping_mul(2_654_435_761) >> row;
            font += &format!("{:04X}\n", (bits | 0x100) << (16 - width) & 0xFFFF);
        }
        font += "ENDCHAR\n";
    }
    (font + "ENDFONT\n").into_bytes()
}

fn files<'a>() -> Vec<(&'a str, Vec<u8>)> {
    vec![
        ("System/system.png", noise(160, 80, 1).png()),
        ("Font/letters.ttf", letters()),
        ("Font/dots.bdf", dots()),
        ("Font/broken.ttf", letters()[..200].to_vec()),
    ]
}

/// "\u{1}" stands for a name that is not in a variable.
fn with_font(font: &str, mut text: TextPicture) -> TextPicture {
    text.font = format!("\u{1}{font}");
    text
}

const TEXT: &str = "AV fi\u{e9} $A\\C[3]xe\nVA$$";

fn play(name: &str, more: Vec<(&str, Vec<u8>)>, commands: Vec<EventCommand>) {
    let database = maniac_pictures::maniac_database();
    maniac_pictures::play(&Case {
        files: [files(), more].concat(),
        ..maniac_pictures::case(name, &database, commands)
    });
}

/// Also those that no game needs, one after the other in the same place
#[test]
fn sizes_of_text_pictures() {
    let sizes = [
        12,
        0,
        -7,
        1,
        5,
        17,
        40,
        300,
        16,
        1000,
        i32::MIN,
        13,
        12,
        -1,
        11,
    ];
    for font in ["letters", "dots", "broken", ""] {
        let show = |size| {
            let text = TextPicture::new(1, TEXT).at(160, 120).with(20, size);
            [with_font(font, text).show(), wait(1)]
        };
        let commands = sizes.into_iter().flat_map(show).collect();
        play("font_sizes", Vec::new(), commands);
    }
}

/// Two sizes and looks of the same font are on the screen together with others, and the font of
/// the game is used in another size.
#[test]
fn looks_of_text_pictures() {
    for font in ["letters", "dots", ""] {
        let mut commands = Vec::new();
        for (id, size) in (1..).zip([12, 30, 16, 17, 12, 9]) {
            // Without the gradient, the shadow or both, then bold; without the margin
            let look = [0, 1 << 13, 1 << 14, 3 << 13, 1 << 15, 1 << 16][id as usize - 1];
            let text = TextPicture::new(id, TEXT)
                .at(60 + 100 * (id % 3), 40 + 80 * (id / 3))
                .with(13, look)
                .with(14, (id % 2) | ((id * 3) << 8) | ((id * 5) << 16))
                .with(20, size);
            commands.extend([with_font(font, text).show(), wait(id % 2)]);
        }
        let of_the_game = [("Font/Font.ttf", letters()), ("Font/Font2.bdf", dots())];
        play("font_looks", Vec::new(), commands.clone());
        play("font_looks", of_the_game.to_vec(), commands);
    }
}

/// The first font of the game becomes the second one and back while a message is written, also
/// if only one of them is there.
#[test]
fn another_font_during_a_message() {
    let text = [
        message("AVAV fi fix\\|\\.f\\c[2]i$A V\\.A"),
        line("abc\u{e9} \\s[9]fififi $B$c AV"),
        line("\\>iVA\\<   \\$AVAVAVAVAVAVAV"),
        message("again"),
    ];
    let graphic = |font| {
        let name = "system";
        text_command(EventCommand::CHANGE_SYSTEM_GRAPHICS, 0, name, &[0, font])
    };
    let change = (0..30).flat_map(|number| [wait(1), graphic(1 - number % 2)]);
    let events = vec![
        event(1, 8, 3, EventPage::TRIGGER_AUTO_START, text.to_vec()),
        event(2, 8, 3, EventPage::TRIGGER_PARALLEL, change.collect()),
    ];
    let first = ("Font/Font.ttf", letters());
    let second = ("Font/Font2.bdf", dots());
    let broken = ("Font/Font2.ttf", letters()[..200].to_vec());
    for fonts in [
        vec![first.clone(), second.clone()],
        vec![second],
        vec![first, broken],
    ] {
        for ldb_id in [2000, 2003] {
            let mut database = database_of(ldb_id);
            database.system.system_name = "system".into();
            compare_with_original(&Case {
                pixels: Some(2),
                frames: 400,
                keys: taps,
                files: [files(), fonts.clone()].concat(),
                ..Case::new("font_message", &database, vec![map_with(events.clone())])
            });
        }
    }
}

/// The player can choose fonts for all games. Those of a game come before them.
#[test]
fn fonts_of_the_settings() {
    let graphic = text_command(EventCommand::CHANGE_SYSTEM_GRAPHICS, 0, "system", &[0, 1]);
    let commands = vec![
        message("AVAV fi abc"),
        graphic,
        message("AVAV fi abc"),
        command(EventCommand::ERASE_EVENT, &[]),
    ];
    let start = EventPage::TRIGGER_AUTO_START;
    let map = map_with(vec![event(1, 8, 3, start, commands)]);
    let mut database = database_of(2003);
    database.system.system_name = "system".into();
    let name = format!("easyrpg-test-font_settings-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    let path = |file: &str| folder.join(file).display().to_string();
    let of_the_game = ("Font/Font2.bdf", dots());
    for (first, size, second, more) in [
        ("Font/letters.ttf", 16, "Font/dots.bdf", None),
        ("Font/letters.ttf", 99, "Font/missing.ttf", None),
        ("Font/broken.ttf", 7, "Font/letters.ttf", Some(of_the_game)),
    ] {
        let (first, second) = (path(first), path(second));
        let config = format!("[Player]\nFont1={first}\nFont1Size={size}\nFont2={second}\n");
        let options = ["--font1", &first, "--font2", &second, "--font2-size", "6"];
        let case = Case {
            pixels: Some(2),
            frames: 250,
            keys: taps,
            files: files().into_iter().chain(more).collect(),
            ..Case::new("font_settings", &database, vec![map.clone()])
        };
        compare_with_original(&Case {
            config: Some(&config),
            ..case.clone()
        });
        compare_with_original(&Case {
            options: &options,
            ..case
        });
    }
}

/// A font that is higher than a row reaches into the next one, which is made empty before its own
/// text is drawn: in a shop and in the list of keys in the settings.
#[test]
fn a_font_that_is_too_high() {
    use Button::{Cancel, Decision, Down, SettingsMenu};
    fn keys(frame: i32) -> Vec<Button> {
        let shop = [Down, Down, Cancel];
        let input = [SettingsMenu, Down, Down, Decision];
        let mapping = [Decision; 3];
        presses(frame - 30, &[&shop[..], &input, &mapping].concat())
    }
    let mut database = menu_database(2003);
    for (item, name) in (database.items.iter_mut()).zip(["sword", "shield", "ring", "potion"]) {
        item.name = name.into();
    }
    let shop = command(EventCommand::OPEN_SHOP, &[1, 0, 0, 0, 1, 2, 3, 4]);
    let mut case = menu_case("high-font", &database, vec![shop]);
    case.files.push(("Font/Font.bdf", dots_with(24, 12)));
    // Two keys beside each other, two below them
    let config = "[Input]\nUP=JOY_DPAD_UP,JOY_DPAD_DOWN,JOY_DPAD_LEFT,JOY_DPAD_RIGHT\n";
    let game = compare_with_original(&Case {
        frames: 200,
        keys,
        config: Some(config),
        ..case
    });
    assert_eq!(game.scenes.shown, SceneKind::Settings);
}

/// Letters that the font of a text does not have are those of the built-in font as long as the
/// messages use the font, too. In a language with the built-in fonts this goes on until the
/// original throws the font away: after 3 seconds, or at once if there are too many.
#[test]
fn a_font_of_the_game_after_another_language() {
    let text = |id, font| with_font(font, TextPicture::new(id, "ab A").at(60 * id, 40 * id));
    let first = |id| text(id, "Font2").show();
    let after_a_while = vec![first(1), wait(29), first(2), wait(31), first(3), first(4)];
    let too_many = vec![
        first(1),
        wait(1),
        text(2, "dots").show(),
        text(3, "letters").show(),
        text(4, "dots").with(20, 30).show(),
        first(5),
    ];
    let of_the_game = ("Font/Font2.bdf", dots());
    let builtin = b"[Language]\nFont=Builtin\n".to_vec();
    let language = ("Language/en/Meta.ini", builtin);
    let database = maniac_pictures::maniac_database();
    for (options, more) in [
        (&["--patch-maniac"][..], vec![of_the_game.clone()]),
        (
            &["--patch-maniac", "--language", "en"],
            vec![of_the_game, language],
        ),
    ] {
        for commands in [&after_a_while, &too_many] {
            maniac_pictures::play(&Case {
                files: [files(), more.clone()].concat(),
                options,
                ..maniac_pictures::case("font_language", &database, commands.clone())
            });
        }
    }
}

/// Texts are drawn again when a game is loaded.
#[test]
fn saved_text_pictures() {
    let database = maniac_pictures::maniac_database();
    let mut commands = Vec::new();
    for (id, font) in (1..).zip(["letters", "dots", "", "broken", "missing"]) {
        let text = TextPicture::new(id, TEXT).at(50 * id, 40 * id);
        commands.push(with_font(font, text.with(20, 10 + 3 * id)).show());
    }
    commands.push(wait(100));
    let case = maniac_pictures::case("font_saved", &database, commands);
    let of_the_game = [("Font/Font.ttf", letters())];
    let case = Case {
        files: [files(), of_the_game.to_vec()].concat(),
        ..case
    };
    save_and_go_on(&case, &[70]);
}

/// The original ends the game if a glyph with colors is damaged, or if a glyph is too large for
/// the colors of a system graphic and these cannot be made larger.
#[test]
fn fonts_that_end_the_game() {
    let database = maniac_pictures::maniac_database();
    let picture = |text, size| {
        let text = TextPicture::new(1, text).at(160, 120).with(20, size);
        vec![wait(3), with_font("bad", text).show(), wait(5)]
    };
    let texts = || vec![wait(3), message("fi AV\\|A"), wait(5)];
    let dots = || ("Font/bad.bdf", dots_with(20, 3));
    // The glyphs of `A` and `V`
    let (a, v) = (letters_with_drawing(2), letters_with_drawing(3));
    for (file, commands, error) in [
        (dots(), picture("abc", 16), None),
        (dots(), picture("abc", i32::MIN), None),
        (
            dots(),
            picture("abc", -16),
            Some("Couldn't create -32x-16 image."),
        ),
        (("Font/bad.ttf", a.clone()), picture("fiV", 16), None),
        (
            ("Font/bad.ttf", a.clone()),
            picture("fiVA", 16),
            Some("Broken color font for glyph 0x2"),
        ),
        (
            ("Font/Font.ttf", a),
            texts(),
            Some("Broken color font for glyph 0x2"),
        ),
        (
            ("Font/Font.ttf", v),
            texts(),
            Some("Broken color font for glyph 0x3"),
        ),
    ] {
        let case = maniac_pictures::case("font_error", &database, commands);
        let game = compare_with_original(&Case {
            files: [files(), vec![file]].concat(),
            ..case
        });
        assert_eq!(game.report.error.as_deref(), error);
    }
}
