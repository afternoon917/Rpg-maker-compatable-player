//! The settings of the player, and the file that they are saved in.

use super::drawing_map::screen_of_size;
use super::scene_menu::{ENGINES, images, menu_case, menu_database, presses};
use super::*;
use crate::engine::scene::SceneKind;
use crate::engine::testing;

use Button::{Cancel, Decision, Down, Left, Right, SettingsMenu, Up};

/// The settings are opened on the map, and these keys follow.
fn settings<'a>(name: &'a str, database: &'a Database) -> Case<'a> {
    Case {
        config: Some(""),
        ..menu_case(name, database, vec![])
    }
}

/// Every page from the map: video, audio without sound, input, engine, license and about.
#[test]
fn pages() {
    for (number, (ldb_id, options)) in (0..).zip(ENGINES) {
        let database = menu_database(ldb_id);
        let game = compare_with_original(&Case {
            frames: 500,
            options,
            keys: match number {
                0 => |frame| {
                    // Video: the counter of pictures and the resolution, both ways
                    let video = [Decision, Down, Right, Right, Left, Decision, Down, Cancel];
                    let picked = [Down, Decision, Down, Down, Decision, Cancel];
                    let audio = [Down, Decision, Down, Up, Up, Decision];
                    presses(
                        frame,
                        &[&[SettingsMenu, Decision][..], &video[1..], &picked, &audio].concat(),
                    )
                },
                1 => |frame| {
                    // Engine: all of it, with a change of each kind
                    let open = [SettingsMenu, Down, Down, Down, Decision];
                    let logos = [Right, Right, Left, Decision, Down, Decision, Cancel];
                    let toggles = [Down, Decision, Down, Left, Down, Right, Down, Right, Down];
                    let others = [Right, Down, Decision, Down, Decision, Down, Right, Down];
                    let rest = [Decision, Down, Decision, Decision, Down, Decision, Down];
                    let end = [Decision, Cancel, Up, Cancel, Cancel];
                    presses(
                        frame,
                        &[&open[..], &logos, &toggles, &others, &rest, &end].concat(),
                    )
                },
                _ => |frame| {
                    // License and about, and back to the main list
                    let open = [SettingsMenu, Up, Up, Decision];
                    let about = [Decision, Cancel, Up, Up, Down, Down, Decision, Up];
                    let end = [Decision, Cancel, Cancel];
                    presses(frame, &[&open[..], &about, &end].concat())
                },
            },
            ..settings(&format!("settings-pages-{number}"), &database)
        });
        let last = [SceneKind::Settings, SceneKind::Menu, SceneKind::Map][number];
        assert_eq!(game.scenes.shown, last, "{number}");
    }
}

/// Does nothing in the settings, to wait for six frames
const WAIT: Button = Button::Period;

/// The sound options: both volumes are changed in all ways, and the players for MIDI.
#[test]
fn audio() {
    let (ldb_id, options) = ENGINES[0];
    let database = menu_database(ldb_id);
    let options = [options, &["--audio"]].concat();
    let game = compare_with_original(&Case {
        frames: 420,
        options: &options,
        config: Some("[Audio]\nMusicVolume=50\nSoundVolume=7\nNativeMidi=0\n"),
        keys: |frame| {
            use Button::{N0, N5};
            // Typed: more than the largest, then less. Around the ends with the sides
            let open = [SettingsMenu, Down, Decision, Decision, Up, Up, Left, Left];
            let music = [Down, Down, Decision, Right, Right, Left, Left, Left];
            let sound = [Down, Decision, N5, N5, N0, Cancel, Decision, N0, N0, N5];
            let midi = [Decision, Down, Decision, Decision, Right, Down, Decision];
            let rest = [Left, Down, Decision, Right, Down, Up, Cancel, Cancel];
            let save = [Down, Down, Down, Down, Decision, WAIT, Cancel];
            let keys = [&open[..], &music, &sound, &midi, &rest, &save].concat();
            presses(frame, &keys)
        },
        ..settings("settings-audio", &database)
    });
    assert_eq!(game.scenes.shown, SceneKind::Map);
    let audio = &game.player_settings.audio;
    assert_eq!((audio.music_volume, audio.sound_volume), (99, 50));
}

/// The options of the input and the keys of the buttons
#[test]
fn input() {
    let (ldb_id, options) = ENGINES[1];
    let database = menu_database(ldb_id);
    let game = compare_with_original(&Case {
        frames: 980,
        options,
        keys: |frame| {
            let open = [SettingsMenu, Down, Down, Decision];
            // The three swaps, and both speeds typed and stepped
            let swaps = [Down, Decision, Down, Right, Down, Left];
            let speed_a = [Down, Decision, Up, Left, Up, Decision, Left, Right];
            let speed_b = [Down, Decision, Up, Cancel, Left, Right, Right];
            let mapping = [Up, Up, Up, Up, Up, Decision, Decision];
            // "Decision": wait for a new key, then remove one, then the first keys again
            let add = [Down, Down, Down, Down, Decision, Decision];
            let wait = [WAIT; 32];
            let remove = [Right, Decision, Down, Right, Decision, Right, Right];
            let reset = [Decision, Cancel];
            // The end of the list with pages, and back
            let pages = [Button::PageDown, Button::PageDown, Button::PageDown];
            let ends = [Down, Up, Up, Button::PageUp, Cancel];
            // "Settings menu" needs a key
            let engine = [Down, Decision, Decision, Right, Decision, Right, Decision];
            let back = [Cancel, Cancel];
            // "Debug menu" may lose its only key
            let developer = [Down, Decision, Decision, Right, Decision, Decision];
            let gone = [Decision, Left, Cancel, Cancel, Cancel, Cancel];
            let save = [Down, Down, Down, Decision, WAIT];
            let keys = [
                &open[..],
                &swaps,
                &speed_a,
                &speed_b,
                &mapping,
                &add,
                &wait,
                &remove,
                &reset,
                &pages,
                &ends,
                &engine,
                &back,
                &developer,
                &gone,
                &save,
            ];
            presses(frame, &keys.concat())
        },
        ..settings("settings-input", &database)
    });
    assert_eq!(game.scenes.shown, SceneKind::Settings);
}

/// More keys for a button than are shown, and a value that does not fit in its line
#[test]
fn many_keys() {
    let database = menu_database(2003);
    let config = "[Input]\nDECISION=A,B,C,D,E,F,G,H,I,J,K,L,M,N,O,P,Q,R\n\
                  CANCEL=BACKSPACE,ESCAPE,JOY_STICK_PRIMARY,KP_PERIOD,PGDN,RSHIFT,RCTRL,KP_ENTER\n\
                  UP=\nSHIFT=JOY_DPAD_UP,JOY_A,JOY_B,JOY_X,JOY_Y,JOY_SHOULDER_LEFT,JOY_BACK\n";
    compare_with_original(&Case {
        frames: 300,
        config: Some(config),
        keys: |frame| {
            let open = [SettingsMenu, Down, Down, Decision, Decision, Decision];
            let decision = [Down, Down, Down, Down, Decision, Decision, Right, Decision];
            let cursor = [Down, Down, Down, Right, Up, Button::PageDown, Decision];
            let back = [Decision, Cancel, Cancel, Cancel, Cancel];
            let save = [Down, Down, Down, Decision];
            presses(
                frame,
                &[&open[..], &decision, &cursor, &back, &save].concat(),
            )
        },
        ..settings("settings-many-keys", &database)
    });
}

/// "Add" and cancel in the same frame, in each of the three lists of buttons. The original
/// closes the page of the button first, and then adds a key to the button with the number of
/// the list.
#[test]
fn add_and_cancel_at_once() {
    const BOTH: Button = Button::Shift;
    let database = menu_database(2003);
    let game = compare_with_original(&Case {
        frames: 800,
        keys: |frame| {
            let open = [SettingsMenu, Down, Down, Decision, Decision];
            let add = [Decision, Down, Down, Down, Decision, BOTH];
            let next = [Cancel, Down];
            let list = [&add[..], &[WAIT; 32], &next].concat();
            let pressed = presses(frame, &[&open[..], &list, &list, &list].concat());
            match pressed[..] {
                [BOTH] => vec![Decision, Cancel],
                _ => pressed,
            }
        },
        ..settings("settings-both", &database)
    });
    assert_eq!(game.scenes.shown, SceneKind::Settings);
}

/// Every option of the engine, saved by hand and again at the end
#[test]
fn engine() {
    let (ldb_id, options) = ENGINES[2];
    let database = menu_database(ldb_id);
    compare_with_original(&Case {
        frames: 600,
        options,
        config: Some("[Player]\nScreenshotTimestamp=0\nFont1=a.ttf\n"),
        keys: |frame| {
            let open = [SettingsMenu, Down, Down, Down, Decision];
            let logos = [Decision, Down, Decision, Right, Left, Left];
            // Autosave, title, menu
            let toggles = [Down, Decision, Down, Right, Down, Left];
            let language = [Down, Decision, Down, Decision, Left, Down, Decision];
            // Logging, scale
            let others = [
                Down,
                Decision,
                Down,
                Right,
                Right,
                Decision,
                Button::N2,
                Decision,
            ];
            // The interval is locked without the screenshots
            let shots = [Down, Down, Decision, Down, Decision, Left, Up, Decision];
            let interval = [Down, Decision, Left, Up, Decision, Left];
            let save = [Cancel, Up, Up, Decision, Down, Right];
            let keys = [
                &open[..],
                &logos,
                &toggles,
                &language,
                &others,
                &shots,
                &interval,
                &save,
            ];
            presses(frame, &keys.concat())
        },
        ..settings("settings-engine", &database)
    });
}

/// With the settings that put them into the title and into the menu
const SHOWN: &str = "[Player]\nSettingsInTitle=1\nSettingsInMenu=1\nLanguageInTitle=0\n";

/// From the title, where the game can also be left
#[test]
fn from_title() {
    for (number, (ldb_id, options)) in (0..).zip(ENGINES) {
        let database = menu_database(ldb_id);
        compare_with_original(&Case {
            frames: 500,
            options,
            title: true,
            config: Some(SHOWN),
            keys: |frame| {
                // "Settings" below "Continue". "Exit Game", and back with "No"
                let open = [Down, Down, Decision, Up, Decision, Down, Down, Decision];
                // Back to the title, and here again by the key
                let again = [Cancel, SettingsMenu, Cancel];
                // At last the game is left from the settings
                let quit = [Decision, Up, Decision, Up, Decision];
                presses(frame - 70, &[&open[..], &again, &quit].concat())
            },
            ..settings(&format!("settings-title-{number}"), &database)
        });
    }
}

/// From the menu of the game, and by the key from the map
#[test]
fn from_menu() {
    for (number, (ldb_id, options)) in (0..).zip(ENGINES) {
        let database = menu_database(ldb_id);
        let game = compare_with_original(&Case {
            frames: 400,
            options,
            config: Some(SHOWN),
            keys: |frame| {
                // "Settings" is above "Quit". The settings are saved
                let menu = [Cancel, Up, Up, Decision, Up, Up, Decision, Cancel];
                // By the key: "Exit Game", which is there after a title, and "No"
                let map = [Cancel, WAIT, SettingsMenu, Up, Decision, Cancel, Cancel];
                presses(frame, &[&menu[..], &map].concat())
            },
            ..settings(&format!("settings-menu-{number}"), &database)
        });
        assert_eq!(game.scenes.shown, SceneKind::Map, "{number}");
    }
}

/// A file with all kinds of values is read, saved and read again at the next title. A game
/// with its own resolution locks that option.
#[test]
fn file() {
    let database = menu_database(2000);
    let config = "[Video]\nFps=overlay\nVsync=0\nGameResolution=widescreen\n\
                  ScalingMode=integer\nWindowX=3\n\
                  [Audio]\nMusicVolume=abc\nSoundVolume=200\nNativeMidi=no\nSoundfont=x\n\
                  [input]\nSHIFT=Q,TAB,Q\nUP=\nDOWN=nothing,,S\nSpeedModifierA=101\n\
                  SpeedModifierB=0x20\nGamepadSwapAbxy=Yes\n\
                  [Player]\nSettingsAutosave=on\nStartupLangSelect=Never\nStartupLogos=all\n\
                  Font1=/a/b\nFont1Size=8\nFont2Size=99\nLogging=true\nScreenshotScale= 3 \n\
                  ScreenshotTimestamp=false\nAutomaticScreenshotsInterval=-1\nOther=1\n";
    let game = compare_with_original(&Case {
        frames: 220,
        title: true,
        // Before that the original counts no pictures in a second yet
        pixels: Some(70),
        config: Some(config),
        keys: |frame| {
            let save = [SettingsMenu, Up, Up, Decision, WAIT, Cancel];
            presses(frame - 70, &save)
        },
        ..settings("settings-file", &database)
    });
    assert_eq!(game.env.screen_width, 416);

    let mut case = settings("settings-custom", &database);
    case.files.push(screen_of_size(416, 288));
    case.frames = 120;
    case.keys = |frame| {
        let resolution = [SettingsMenu, Decision, Down, Down, Decision, Right];
        presses(frame, &resolution)
    };
    compare_with_original(&case);
}

/// A game with translations: whether the player is asked at the start, whether the title has
/// "Translate", and "Language" in the settings of the menu.
#[test]
fn languages() {
    let database = menu_database(2000);
    let meta = b"[Language]\nName=Deutsch\nDescription=German\nTerm=Sprache".to_vec();
    for (number, at_start) in ["always", "never", "FirstStartup"].into_iter().enumerate() {
        let config = format!(
            "[Player]\nStartupLangSelect={at_start}\nLanguageInTitle={}\nStartupLogos=none\n",
            number % 2
        );
        let mut case = settings("settings-languages", &database);
        case.name = ["settings-asked", "settings-not-asked", "settings-first"][number];
        case.files.push(("Language/de/Meta.ini", meta.clone()));
        // The word of the game itself for "Language" in the title, in the last case
        if number == 2 {
            case.files.push(("Language/default/Meta.ini", meta.clone()));
        }
        case.files.push(("Logo/LOGO1.png", images()[0].1.clone()));
        case.config = Some(&config);
        case.title = true;
        case.frames = 420;
        case.keys = |frame| {
            // The default language, then down the title: its length shows what it has
            let title = [Cancel, Decision, Down, Down, Down, Down, Up, Up];
            // Settings by the key: "Language" is not offered here
            let shown = [SettingsMenu, Down, Down, Down, Cancel, Up, Up, Up];
            presses(frame - 70, &[&title[..], &shown].concat())
        };
        compare_with_original(&case);
    }
    let game = compare_with_original(&Case {
        frames: 330,
        files: vec![("Language/de/Meta.ini", meta)],
        config: Some("[Player]\nStartupLangSelect=never\n"),
        keys: |frame| {
            let open = [SettingsMenu, Down, Down, Down, Decision, WAIT, Down];
            let closed = [Cancel, WAIT, Decision, WAIT, Decision, WAIT, Cancel];
            presses(frame, &[&open[..], &closed].concat())
        },
        ..settings("settings-language", &database)
    });
    assert_eq!(game.scenes.shown, SceneKind::Map);
}

/// A game of the English 2003 asks whether it has the whole screen.
fn question_for_fullscreen() -> Vec<EventCommand> {
    vec![
        command(EventCommand::CONDITIONAL_BRANCH, &[11, 3, 0, 0, 0, 0]),
        count_in(1, 1),
        command(EventCommand::ELSE_BRANCH, &[]),
        count_in(1, 2),
        command(EventCommand::END_BRANCH, &[]),
    ]
}

/// Without a window of its own the answer is always yes.
#[test]
fn a_game_asks_for_fullscreen() {
    let database = menu_database(2003);
    let game = compare_with_original(&Case {
        config: Some("[Video]\nFullscreen=0\n"),
        options: ENGINES[2].1,
        ..menu_case("settings-fullscreen", &database, question_for_fullscreen())
    });
    assert_eq!([1, 2].map(|id| game.variables.get(id)), [1, 0]);
}

/// The keys behind the buttons and the pages of the app cannot be compared: a replay has no
/// keys, and the original in the comparison is another program. So these go without it.
mod alone {
    use super::super::super::game::Game;
    use super::super::super::keys::{Key, KeySet, Mapping};
    use super::super::super::player_settings::{PlayerSettings, Resolution, Scaling, Ui};
    use super::super::super::program;
    use super::super::super::scene::{self, SceneKind, SceneRequest};
    use super::*;

    fn open() -> Game {
        let mut game = testing::game(vec![]);
        game.player_settings = PlayerSettings::new(Ui::Android);
        scene::push(&mut game, SceneRequest::Settings);
        frames(&mut game, 20);
        game
    }

    fn frames(game: &mut Game, count: i32) {
        for _ in 0..count {
            program::next_frame(game);
        }
    }

    /// One button after the other, with time for the pages to change
    fn press(game: &mut Game, buttons: &[Button]) {
        for &button in buttons {
            game.input.held = vec![button];
            frames(game, 1);
            game.input.held.clear();
            frames(game, 15);
        }
    }

    fn keys(game: &mut Game, down: &[Key]) {
        let mut set = KeySet::default();
        for &key in down {
            set.set(key, true);
        }
        game.input.keys = set;
    }

    fn has(game: &Game, button: Button, key: Key) -> bool {
        game.player_settings
            .input
            .mapping
            .keys(button)
            .any(|k| k == key)
    }

    /// To "Add" for the decision button: Input, Key/Button mapping, Game
    const ADD: [Button; 11] = [
        Down, Down, Decision, Decision, Decision, Down, Down, Down, Down, Decision, Decision,
    ];

    #[test]
    fn a_new_key() {
        let mut game = open();
        // The key that has chosen "Add" is still down: it is not taken
        keys(&mut game, &[Key::RETURN]);
        press(&mut game, &ADD);
        assert!(!has(&game, Decision, Key::Q));
        keys(&mut game, &[]);
        frames(&mut game, 2);
        keys(&mut game, &[Key::Q]);
        frames(&mut game, 2);
        keys(&mut game, &[]);
        assert!(has(&game, Decision, Key::Q));

        // Without a key the program waits for three seconds
        press(&mut game, &[Decision]);
        frames(&mut game, 200);
        keys(&mut game, &[Key::W]);
        frames(&mut game, 2);
        assert!(!has(&game, Decision, Key::W));
    }

    /// Four keys that are held for three seconds
    #[test]
    fn emergency_reset() {
        let four = [Key::F1, Key::F2, Key::F3, Key::F4];
        let mut game = open();
        game.player_settings.input.mapping.add(Decision, Key::Q);
        keys(&mut game, &four);
        frames(&mut game, 170);
        assert!(has(&game, Decision, Key::Q));
        frames(&mut game, 20);
        assert_eq!(game.player_settings.input.mapping, Mapping::of(Ui::Android));

        // From the page of one button on only that one gets its keys back
        let mut game = open();
        let mapping = &mut game.player_settings.input.mapping;
        mapping.add(Decision, Key::Q);
        mapping.add(Cancel, Key::W);
        press(&mut game, &ADD[..10]);
        keys(&mut game, &four);
        frames(&mut game, 190);
        assert!(!has(&game, Decision, Key::Q) && has(&game, Cancel, Key::W));
    }

    /// Only games of the English 2003 can do that.
    #[test]
    fn a_game_toggles_fullscreen() {
        let toggle = vec![command(EventCommand::TOGGLE_FULLSCREEN, &[]), count(1)];
        for (config, expected) in [(false, true), (true, false)] {
            let mut game = testing::game(vec![event(1, 1, 1, 3, toggle.clone())]);
            game.player_settings = PlayerSettings::new(Ui::Android);
            game.env.config.patch_rpg2k3_commands = config;
            testing::update_map(&mut game);
            assert_eq!(game.variables.get(1), 1);
            assert_eq!(game.player_settings.video.fullscreen, expected);
        }
    }

    #[test]
    fn a_game_asks_for_fullscreen() {
        for fullscreen in [true, false] {
            let mut game = testing::game(vec![event(1, 1, 1, 3, question_for_fullscreen())]);
            game.player_settings = PlayerSettings::new(Ui::Android);
            game.player_settings.video.fullscreen = fullscreen;
            game.env.config.patch_rpg2k3_commands = true;
            testing::update_map(&mut game);
            let found = [1, 2].map(|id| game.variables.get(id));
            assert_eq!(found, [fullscreen.into(), (!fullscreen).into()]);
        }
    }

    /// The key counts once, also in the frames in which the scene changes.
    #[test]
    fn fullscreen_key() {
        for wait in 0..20 {
            let mut game = testing::game(vec![]);
            game.player_settings = PlayerSettings::new(Ui::Android);
            scene::push(&mut game, SceneRequest::Settings);
            frames(&mut game, wait);
            // The first frame of a scene has no input
            game.input.held = vec![Button::ToggleFullscreen];
            frames(&mut game, 5);
            assert!(!game.player_settings.video.fullscreen, "{wait}");
        }
    }

    /// The question of the menu, over it the settings, and there the same question
    #[test]
    fn exit_from_settings_over_the_question() {
        let mut game = testing::game(vec![]);
        game.player_settings = PlayerSettings::new(Ui::Android);
        for request in [SceneRequest::Title, SceneRequest::End(SceneKind::Title)] {
            scene::push(&mut game, request);
            frames(&mut game, 60);
        }
        press(&mut game, &[Button::SettingsMenu, Up, Decision]);
        assert_eq!(game.scenes.current(), SceneKind::End);
        assert_eq!(game.report.error, None);
        // "No"
        press(&mut game, &[Decision]);
        assert_eq!(game.scenes.current(), SceneKind::Settings);
        press(&mut game, &[Cancel]);
        assert_eq!(game.scenes.current(), SceneKind::End);
        press(&mut game, &[Cancel]);
        assert_eq!(game.scenes.current(), SceneKind::Title);
    }

    #[test]
    fn options_of_the_app() {
        let mut game = open();
        // Video: the renderer cannot be changed. Then fullscreen, the counter
        press(&mut game, &[Decision, Down, Decision, Down, Right]);
        // V-Sync off, so that the limiter opens
        press(&mut game, &[Down, Decision, Down, Decision]);
        // To its number: 60 becomes 61
        press(&mut game, &[Up, Decision]);
        press(
            &mut game,
            &[Down, Decision, Down, Right, Down, Left, Down, Right],
        );
        let video = &game.player_settings.video;
        assert!(!video.fullscreen && !video.vsync && video.stretch);
        assert_eq!(video.fps_limit, 61);
        // From "Bilinear", which the app starts with, to the first
        assert_eq!(video.scaling, Scaling::Nearest);
        assert!(!video.pause_when_focus_lost);
        assert_eq!(video.resolution, Resolution::Widescreen);
        // Scaling is a number from 50 to 150, which the sides go around
        press(&mut game, &[Down, Right]);
        assert_eq!(game.player_settings.video.screen_scale, 101);

        press(&mut game, &[Cancel, Down, Down, Down, Down, Decision]);
        assert_eq!(game.scenes.current(), SceneKind::Settings);
        press(&mut game, &[Down, Cancel, Cancel]);
        assert_eq!(game.scenes.current(), SceneKind::Null);
    }
}
