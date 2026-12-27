//! The program from its arguments to its end, with small games. The time is made up.

use std::cell::RefCell;
use std::time::Duration;

use super::keys::Key;
use super::{App, Request, Stage};
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::output::{self, Level};
use crate::engine::player_settings::ShowFps;
use crate::engine::save;
use crate::engine::scene::SceneKind;
use crate::engine::testing::{
    self, Case, TestFolder, command, count_in, event, map_with, text_command,
};
use crate::files::{PhoneForTests, View, zip_for_tests as zip};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::image::Image;
use crate::lcf::{self, Database, EventCommand, EventPage};
use crate::probe::play;
use crate::sound::speaker::Speaker;

/// Somebody who plays
struct Session {
    app: App,
    now: Duration,
    /// Pictures in a second
    rate: u32,
    _folder: TestFolder,
}

impl Session {
    /// `options` follow after the path of the game.
    fn new(case: &Case, options: &[&str]) -> Self {
        let folder = TestFolder::new(case.name);
        testing::write_game(&folder.0, case);
        let mut args = vec!["--project-path".into(), folder.0.display().to_string()];
        args.extend(options.iter().map(|&option| option.into()));
        Self {
            app: App::new(args, |_| None),
            now: Duration::from_secs(100),
            rate: 60,
            _folder: folder,
        }
    }

    /// Without the title
    fn with_events(name: &str, database: &Database, commands: Vec<EventCommand>) -> Self {
        let trigger = EventPage::TRIGGER_AUTO_START;
        let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
        Self::new(&Case::new(name, database, vec![map]), &["--new-game"])
    }

    /// One picture. False at the end
    fn picture(&mut self) -> bool {
        self.now += Duration::from_secs(1) / self.rate;
        self.app.next_picture(self.now)
    }

    fn pictures(&mut self, count: u32) {
        for number in 0..count {
            assert!(self.picture(), "ended in picture {number}");
        }
    }

    /// Whether the program ends by itself soon
    fn ends(&mut self) -> bool {
        (0..300).any(|_| !self.picture())
    }

    fn hold(&mut self, key: Key, pictures: u32) {
        self.app.devices.keys.set(key, true);
        self.pictures(pictures);
        self.app.devices.keys.set(key, false);
        self.pictures(1);
    }

    fn game(&self) -> &Game {
        match &self.app.stage {
            Stage::Playing(game) => game,
            _ => panic!("no game"),
        }
    }

    fn until(&mut self, scene: SceneKind) {
        let is_there = |game: &Game| {
            let scenes = [game.scenes.shown, game.scenes.current()];
            scenes == [scene; 2] && !game.transition.is_active()
        };
        for _ in 0..900 {
            self.pictures(1);
            if is_there(self.game()) {
                return;
            }
        }
        panic!("{scene:?} never came");
    }

    /// Reads everything in a battle until it is over.
    fn fight(&mut self) {
        self.until(SceneKind::Battle);
        for _ in 0..100 {
            if self.game().scenes.current() != SceneKind::Battle {
                return;
            }
            self.hold(Key::RETURN, 2);
            self.pictures(10);
        }
        panic!("the battle has no end");
    }

    /// Leaves the scenes until this one is back.
    fn back_to(&mut self, scene: SceneKind) {
        for _ in 0..100 {
            self.pictures(10);
            let game = self.game();
            let scenes = [game.scenes.shown, game.scenes.current()];
            if scenes[0] != scenes[1] || game.transition.is_active() {
                continue;
            }
            if scenes[0] == scene {
                return;
            }
            if scenes[0] != SceneKind::Name {
                self.hold(Key::ESCAPE, 2);
                continue;
            }
            // The input of a name has no way back: "Done" is at the bottom right
            for key in [Key::LEFT, Key::UP, Key::RETURN] {
                self.hold(key, 2);
            }
        }
        panic!("{scene:?} never came back");
    }

    fn has_failed(&self) -> bool {
        matches!(self.app.stage, Stage::Failed)
    }
}

/// A recorded input: the frame of the game and the names of the buttons
fn recording(frames: &[(i32, &str)]) -> String {
    let mut log = String::from("H EasyRPG Player Recording\nV 2 test\n");
    log.extend(
        frames
            .iter()
            .map(|(frame, keys)| format!("F {frame}{keys}\n")),
    );
    log
}

/// With a battle that an actor wins at once, as nobody else is there
fn database_with_troop() -> Database {
    let mut database = testing::database();
    database.system.ldb_id = 2003;
    let mut actor = lcf::Actor {
        id: 1,
        initial_level: 1,
        final_level: 1,
        battler_animation: 1,
        ..Default::default()
    };
    actor.parameters.maxhp = vec![10];
    database.actors = vec![actor];
    database.battleranimations = vec![lcf::BattlerAnimation {
        id: 1,
        poses: vec![Default::default(); 12],
        ..Default::default()
    }];
    database.system.party = vec![1];
    let member = lcf::TestBattler {
        actor_id: 1,
        level: 1,
        ..Default::default()
    };
    database.system.battletest_data = vec![member];
    database.troops = vec![lcf::Troop {
        id: 1,
        ..Default::default()
    }];
    database
}

fn erase_event() -> EventCommand {
    command(EventCommand::ERASE_EVENT, &[])
}

#[test]
fn title_map_and_back() {
    let database = testing::database();
    let case = Case::new("app-title", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &[]);
    session.until(SceneKind::Title);
    session.hold(Key::SPACE, 2);
    session.until(SceneKind::Map);

    // 4 frames for a tile with a normal speed: 16 pixels, 2 in each frame
    session.hold(Key::RIGHT, 30);
    session.hold(Key::KP2, 30);
    let player = &session.game().player.data.base;
    assert!(player.position_x >= 3 && player.position_y >= 3);

    session.app.request(Request::Reset);
    session.until(SceneKind::Title);
    session.app.request(Request::End);
    assert!(session.ends());
}

/// The global save of the Maniac patch is written when it is closed, and at the end.
#[test]
fn the_end_writes_the_global_save() {
    let database = testing::database();
    let commands = vec![
        command(EventCommand::MANIAC_CONTROL_GLOBAL_SAVE, &[0; 6]),
        erase_event(),
    ];
    let map = map_with(vec![event(
        1,
        8,
        3,
        EventPage::TRIGGER_AUTO_START,
        commands,
    )]);
    let case = Case::new("app-global-save", &database, vec![map]);
    let mut session = Session::new(&case, &["--new-game", "--patch-maniac"]);
    session.until(SceneKind::Map);
    session.pictures(10);
    let file = session._folder.0.join("Save.lgs");
    assert!(session.game().global_save.is_open && !file.exists());
    session.app.request(Request::End);
    assert!(session.ends() && file.exists());
}

#[test]
fn frames_of_the_game_do_not_depend_on_the_display() {
    let database = testing::database();
    let case = Case::new("app-frames", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &["--new-game", "--game-resolution", "widescreen"]);
    session.until(SceneKind::Map);
    assert_eq!(session.app.picture().width(), 416);
    for (rate, key, expected) in [
        (60, None, 120),
        (30, None, 120),
        (144, None, 120),
        (60, Some(Key::F), 360),
        (60, Some(Key::G), 1200),
    ] {
        session.rate = rate;
        if let Some(key) = key {
            session.app.devices.keys.set(key, true);
            // The speed is known from the next picture on
            session.pictures(2);
        }
        let before = session.game().frames;
        session.pictures(2 * rate);
        let frames = session.game().frames - before;
        assert!((frames - expected).abs() <= 2, "{rate} {key:?}: {frames}");
        session.app.devices.keys = Default::default();
        session.pictures(2);
    }

    // The program was in the background with a key down
    session.app.devices.keys.set(Key::RIGHT, true);
    session.pictures(3);
    session.now += Duration::from_secs(60);
    session.app.resume();
    let before = session.game().frames;
    session.pictures(4);
    assert!(session.game().frames - before <= 4);
    assert_eq!(session.game().input.dir4, 0);
}

/// The Maniac patch can leave out pictures. The original counts all of the display, also those
/// between two frames of the game.
#[test]
fn left_out_pictures() {
    let database = testing::database();
    let option = |kind, value| command(EventCommand::MANIAC_SET_GAME_OPTION, &[0, kind, value, 0]);
    for (fps, rate, mode, percentage) in [
        (60, 60, 0, 100),
        (60, 60, 1, 20),
        (60, 60, 2, 33),
        (60, 120, 1, 20),
        (60, 120, 2, 33),
        (60, 120, 3, 50),
        (60, 90, 1, 20),
        (30, 60, 1, 20),
    ] {
        let commands = vec![option(1, fps), option(3, mode), erase_event()];
        let trigger = EventPage::TRIGGER_AUTO_START;
        let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
        let case = Case::new("app-left-out", &database, vec![map]);
        let mut session = Session::new(&case, &["--new-game", "--patch-maniac"]);
        session.until(SceneKind::Map);
        session.rate = rate;
        session.pictures(10);
        let mut drawn = 0;
        for _ in 0..rate {
            // The next one that is drawn takes its place
            session.app.picture = Bitmap::new(1, 1, false).unwrap();
            session.pictures(1);
            drawn += u32::from(session.app.picture.width() > 1);
        }
        let expected = rate * percentage / 100;
        assert!(
            drawn.abs_diff(expected) <= 1,
            "{fps} {rate} {mode}: {drawn} and not {expected}"
        );
    }
}

/// The game sees where the screen was touched, also after the program was in the background.
#[test]
fn touched_place() {
    let database = testing::database();
    let mut session = Session::with_events("app-mouse", &database, vec![]);
    session.pictures(3);
    assert_eq!(session.game().input.mouse, (0, 0));
    session.app.devices.mouse = (-7, 250);
    session.pictures(3);
    assert_eq!(session.game().input.mouse, (-7, 250));
    session.app.resume();
    session.pictures(3);
    assert_eq!(session.game().input.mouse, (-7, 250));
}

/// With the KeyPatch letters are no directions any more, but the game still sees the keys.
#[test]
fn keys_that_a_patch_takes_away() {
    let database = testing::database();
    let script = b"[Execute]\nAction=EnableKeySupport\nEnable=true\n";
    let sound = text_command(EventCommand::PLAY_SOUND, 0, "keys.script", &[100, 100, 50]);
    let trigger = EventPage::TRIGGER_AUTO_START;
    for (option, is_masked) in [("--no-patch", false), ("--patch-key-patch", true)] {
        let commands = vec![sound.clone(), command(EventCommand::ERASE_EVENT, &[])];
        let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
        let case = Case {
            files: vec![("Sound/keys.script.wav", script.to_vec())],
            ..Case::new("app-masked", &database, vec![map])
        };
        let mut session = Session::new(&case, &["--new-game", option]);
        session.until(SceneKind::Map);
        session.pictures(30);
        for (key, dir4) in [(Key::W, 8), (Key::S, 2), (Key::A, 4), (Key::D, 6)] {
            session.app.devices.keys.set(key, true);
            session.pictures(3);
            let input = &session.game().input;
            assert!(input.raw_pressed.contains(key));
            assert_eq!(input.dir4, if is_masked { 0 } else { dir4 }, "{key:?}");
            session.app.devices.keys.set(key, false);
            session.pictures(1);
        }
        session.app.devices.keys.set(Key::UP, true);
        session.pictures(2);
        assert_eq!(session.game().input.dir4, 8);
    }
}

/// With 120 pictures in a second every second one has no frame of the game.
#[test]
fn keys_between_two_frames() {
    let database = testing::database();
    let case = Case::new("app-between", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &["--new-game"]);
    session.until(SceneKind::Map);
    for rate in [60, 90, 120, 144, 240] {
        session.rate = rate;
        for wait in 1..6 {
            session.pictures(wait);
            let before = session.app.settings().video.fps;
            session.hold(Key::F2, 20);
            let after = session.app.settings().video.fps;
            assert_ne!(before, after, "{rate} {wait}");
        }
    }
}

#[test]
fn screenshots() {
    let database = testing::database();
    let case = Case::new("app-screenshots", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &["--new-game"]);
    session.until(SceneKind::Map);
    let settings = session.app.settings_mut();
    settings.screenshot_timestamp = false;
    settings.screenshot_scale = 3;
    // Something to see. The numbers stay the same after a while
    settings.video.fps = ShowFps::Overlay;
    session.pictures(180);
    session.hold(Key::F7, 20);
    session.hold(Key::F7, 20);
    let read = |session: &Session, name: &str| {
        let bytes = std::fs::read(session._folder.0.join(name)).ok()?;
        Some(Image::read(&bytes, "", false).unwrap())
    };
    let image = read(&session, "screenshot_0.png").unwrap();
    assert!(read(&session, "screenshot_1.png").is_some());
    assert!(read(&session, "screenshot_2.png").is_none());
    let picture = session.app.picture();
    let (width, height) = (picture.width(), picture.height());
    assert_eq!((image.width, image.height), (3 * width, 3 * height));
    assert!(image.pixels.iter().any(|&pixel| pixel != image.pixels[0]));
    let pixels = (0..3 * height).flat_map(|y| (0..3 * width).map(move |x| (x / 3, y / 3)));
    for (pixel, (x, y)) in image.pixels.iter().zip(pixels) {
        let expected = picture.pixels()[(y * width + x) as usize];
        assert_eq!(pixel & 0xFF_FFFF, expected & 0xFF_FFFF, "{x} {y}");
    }

    let settings = session.app.settings_mut();
    settings.automatic_screenshots = true;
    settings.automatic_screenshots_interval = 2;
    session.pictures(5 * 60);
    assert!(read(&session, "auto_1.png").is_some());
    let last = [3, 4].map(|number| read(&session, &format!("auto_{number}.png")));
    assert!(last.iter().all(|image| image.is_none()));
}

#[test]
fn a_game_with_its_own_screen_size_keeps_it() {
    let database = testing::database();
    let mut case = Case::new("app-own-size", &database, vec![map_with(vec![])]);
    // The size that games have without these lines
    let ini = b"[RPG_RT]\nGameTitle=test\nFullPackageFlag=1\nWinW=320\nWinH=240\n";
    case.files = vec![("RPG_RT.ini", ini.to_vec())];
    let mut session = Session::new(&case, &["--new-game", "--game-resolution", "widescreen"]);
    session.until(SceneKind::Map);
    assert_eq!(session.app.picture().width(), 320);
}

/// The original writes an empty file and goes on.
#[test]
fn a_screen_without_pixels_has_no_screenshots() {
    let database = testing::database();
    for size in [(0, 240), (320, 0), (0, 0)] {
        let mut case = Case::new("app-no-pixels", &database, vec![map_with(vec![])]);
        let ini = format!("[RPG_RT]\nWinW={}\nWinH={}\n", size.0, size.1);
        case.files = vec![("RPG_RT.ini", ini.into_bytes())];
        let mut session = Session::new(&case, &["--new-game"]);
        session.until(SceneKind::Map);
        let picture = session.app.picture();
        assert_eq!((picture.width(), picture.height()), size);
        session.hold(Key::F7, 20);
        session.until(SceneKind::Map);
    }
}

#[test]
fn everything_is_up_after_a_break() {
    let database = testing::database();
    let case = Case::new("app-break", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &["--new-game"]);
    session.until(SceneKind::Map);
    session.app.devices.left_stick.x = 1.0;
    session.app.devices.finger_down(1, session.now);
    session.pictures(3);
    assert_eq!(session.game().input.dir4, 6);
    // Nobody tells what happens to them meanwhile
    session.now += Duration::from_secs(60);
    session.app.resume();
    session.pictures(3);
    assert_eq!(session.game().input.dir4, 0);
    session.app.devices.finger_down(1, session.now);
    session.pictures(3);
    session.app.devices.finger_up(1, session.now);
    session.pictures(2);
    assert!(session.game().input.is_pressed(Button::MouseLeft));
}

#[test]
fn a_mistake_of_the_engine_is_in_the_log() {
    thread_local! {
        static ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    output::set_callback(|level, message| match level {
        Level::Error => ERRORS.with_borrow_mut(|errors| errors.push(message.to_owned())),
        _ => eprintln!("{}: {message}", level.name()),
    });
    let errors_with = |read_asset| {
        let args = vec!["--project-path".into(), "apk://a".into()];
        let mut app = App::new(args, read_asset);
        assert!(app.next_picture(Duration::ZERO) && matches!(app.stage, Stage::Failed));
        ERRORS.take()
    };
    let errors = errors_with(|_| panic!("a mistake"));
    assert!(
        errors.len() == 1 && errors[0].contains("a mistake"),
        "{errors:?}"
    );
    assert_eq!(errors_with(|_| None), ["apk://a was not found."]);
}

/// The music waits while the program is in the background, and ends with the game.
#[test]
fn music_waits_for_the_player() {
    let database = testing::database();
    let trigger = EventPage::TRIGGER_AUTO_START;
    let play = testing::text_command(EventCommand::PLAY_BGM, 0, "music", &[0, 100, 100, 50]);
    let map = map_with(vec![event(1, 8, 3, trigger, vec![play, erase_event()])]);
    let mut case = Case::new("app-music", &database, vec![map]);
    case.files = vec![("Music/music.wav", testing::wave(22050, 2, 60000))];
    let mut session = Session::new(&case, &["--new-game"]);
    let speaker = Speaker::new(44100);
    session.app.speaker = Some(speaker.clone());
    let is_heard = || {
        let mut samples = [0; 2000];
        speaker.play(&mut samples);
        samples.iter().any(|&sample| sample != 0)
    };
    session.until(SceneKind::Map);
    session.pictures(10);
    // The volume begins at 0, and the first samples are made with it
    is_heard();
    assert!(is_heard());
    session.app.pause();
    assert!(!is_heard());
    session.app.resume();
    session.pictures(1);
    assert!(is_heard());
    assert!(session.app.settings().has_audio);
    session.app.fail("the end");
    assert!(!is_heard());
}

/// Sounds do not go on in the title, unlike music, which fades out.
#[test]
fn a_reset_ends_the_sounds() {
    let database = testing::database();
    let trigger = EventPage::TRIGGER_AUTO_START;
    let play = testing::text_command(EventCommand::PLAY_SOUND, 0, "long", &[100, 100, 50]);
    let map = map_with(vec![event(1, 8, 3, trigger, vec![play, erase_event()])]);
    let mut case = Case::new("app-sound", &database, vec![map]);
    case.files = vec![("Sound/long.wav", testing::wave(22050, 2, 60000))];
    let mut session = Session::new(&case, &["--new-game"]);
    let speaker = Speaker::new(44100);
    session.app.speaker = Some(speaker.clone());
    let is_heard = || {
        let mut samples = [0; 2000];
        speaker.play(&mut samples);
        samples.iter().any(|&sample| sample != 0)
    };
    session.until(SceneKind::Map);
    session.pictures(10);
    assert!(is_heard());
    session.app.request(Request::Reset);
    session.until(SceneKind::Title);
    assert!(!is_heard());

    let app = App::new(vec!["--no-audio".into()], |_| None);
    assert!(!app.settings().has_audio);
}

/// The Java page writes the address of the file into the settings.
#[test]
fn soundfont_in_a_folder_of_the_phone() {
    let (phone, storages) = PhoneForTests::new("app-soundfont");
    phone.add(
        "easyrpg/soundfonts/좋은 사운드폰트.sf2",
        &testing::soundfont(),
    );
    let database = testing::database();
    let case = Case::new("app-with-soundfont", &database, vec![map_with(vec![])]);
    for (name, is_there) in [("좋은 사운드폰트", true), ("none", false)] {
        let mut session = Session::new(&case, &["--new-game"]);
        let path = format!("content://easyrpg/soundfonts/{name}.sf2");
        session.app.storages = storages.clone();
        session.app.settings.audio.soundfont.clone_from(&path);
        session.until(SceneKind::Map);
        let Stage::Playing(game) = &mut session.app.stage else {
            panic!("no game");
        };
        let settings = (&game.player_settings.audio, &game.files);
        let text = match is_there {
            true => format!("Using soundfont {path}"),
            false => "Could not load soundfont.".into(),
        };
        let status = game.audio.soundfonts.check(settings.0, settings.1);
        assert_eq!(status, (is_there, text));
    }
}

/// "Logging" of the settings counts at once.
#[test]
fn the_log_follows_the_settings() {
    let database = testing::database();
    let case = Case::new("app-log", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &["--new-game", "--log-file", "a.log"]);
    assert_eq!(session.app.log_file(), Some("a.log"));
    session.until(SceneKind::Map);
    for expected in [None, Some("a.log")] {
        session.hold(Key::F1, 2);
        session.until(SceneKind::Settings);
        // Engine, and there the seventh line
        for key in [Key::DOWN; 3].into_iter().chain([Key::RETURN]) {
            session.hold(key, 2);
        }
        for key in [Key::DOWN; 6].into_iter().chain([Key::RETURN]) {
            session.hold(key, 2);
        }
        assert_eq!(session.app.log_file(), expected);
        session.back_to(SceneKind::Map);
    }
}

/// The counter and an error have the font that the game has chosen.
#[test]
fn texts_of_the_program_in_the_font_of_the_game() {
    let pictures = [0, 1].map(|font_id| {
        let mut database = testing::database();
        database.system.font_id = font_id;
        // Map 9 has no file
        let teleport = command(EventCommand::TELEPORT, &[9, 5, 5]);
        let commands = vec![testing::wait(20), teleport];
        let mut session = Session::with_events("app-font", &database, commands);
        session.app.settings_mut().video.fps = ShowFps::Overlay;
        session.until(SceneKind::Map);
        session.pictures(70);
        let counter = session.app.picture().pixels().to_vec();
        // A transition begins with what the player sees
        assert!(session.game().view.screen().unwrap().pixels() == counter);
        session.app.settings_mut().video.fps = ShowFps::Off;
        while !session.has_failed() {
            session.pictures(1);
        }
        [counter, session.app.picture().pixels().to_vec()]
    });
    let [gothic, mincho] = &pictures;
    assert!(gothic[0] != mincho[0], "the counter");
    assert!(gothic[1] != mincho[1], "the error");
}

#[test]
fn an_error_is_shown_until_a_key_is_pressed() {
    let database = testing::database();
    // Map 9 has no file
    let teleport = command(EventCommand::TELEPORT, &[9, 5, 5]);
    let mut session = Session::with_events("app-error", &database, vec![teleport]);
    while !session.has_failed() {
        session.pictures(1);
    }
    let picture = session.app.picture();
    let count = |color| {
        let pixels = picture.pixels().iter();
        pixels.filter(|pixel| **pixel & 0xFF_FFFF == color).count()
    };
    assert!(count(0x7F_0000) > picture.pixels().len() / 2);
    assert!(count(0xFF_FFFF) > 300, "a text");
    session.pictures(300);
    session.app.devices.finger_down(1, session.now);
    session.pictures(3);
    session.app.devices.finger_up(1, session.now);
    assert!(!session.picture());

    // No game at all
    let folder = TestFolder::new("app-nothing");
    let path = folder.0.display().to_string();
    let mut app = App::new(vec!["--project-path".into(), path], |_| None);
    let now = Duration::from_secs(1);
    assert!(app.next_picture(now) && matches!(app.stage, Stage::Failed));
    app.devices.keys.set(Key::RETURN, true);
    assert!(!app.next_picture(now));
    let mut app = App::new(vec!["--project-path".into(), "apk://a".into()], |_| None);
    assert!(app.next_picture(now) && matches!(app.stage, Stage::Failed));
    app.request(Request::End);
    assert!(!app.next_picture(now));

    // A mistake in the program itself
    let mut app = App::new(
        vec!["--project-path".into(), "apk://a".into()],
        |_| panic!(),
    );
    for _ in 0..100 {
        assert!(app.next_picture(now) && matches!(app.stage, Stage::Failed));
    }
    app.devices.keys.set(Key::JOY_A, true);
    assert!(!app.next_picture(now));
}

#[test]
fn events_go_on_after_other_scenes() {
    let mut database = database_with_troop();
    database.actors = vec![lcf::Actor {
        id: 1,
        name: "Name".into(),
        ..Default::default()
    }];
    let battle = &[0, 1, 0, 0, 1, 1, 0, 0, 0, 0];
    let branches = |first, all: &[i32], end| {
        let mut commands = vec![first];
        for (number, code) in (1..).zip(all) {
            commands.push(command(*code, &[]));
            commands.push(count_in(1, number));
        }
        commands.push(command(end, &[]));
        commands
    };
    let results = [
        EventCommand::VICTORY_HANDLER,
        EventCommand::ESCAPE_HANDLER,
        EventCommand::DEFEAT_HANDLER,
    ];
    let trades = [EventCommand::TRANSACTION, EventCommand::NO_TRANSACTION];
    // The commands, and the variable of the branch that runs
    let cases = [
        (
            branches(
                command(EventCommand::ENEMY_ENCOUNTER, battle),
                &results,
                EventCommand::END_BATTLE,
            ),
            1,
        ),
        (
            branches(
                command(EventCommand::OPEN_SHOP, &[0, 0, 0, 0, 1]),
                &trades,
                EventCommand::END_SHOP,
            ),
            2,
        ),
        (vec![command(EventCommand::ENTER_HERO_NAME, &[1, 0, 1])], 0),
        (vec![command(EventCommand::OPEN_SAVE_MENU, &[])], 0),
        (vec![command(EventCommand::OPEN_MAIN_MENU, &[])], 0),
    ];
    for (number, (mut commands, branch)) in cases.into_iter().enumerate() {
        // Also from a dark screen
        if number % 2 == 1 {
            commands.insert(0, command(EventCommand::ERASE_SCREEN, &[0]));
            commands.push(command(EventCommand::SHOW_SCREEN, &[0]));
        }
        commands.extend([testing::count(9), erase_event()]);
        let name = format!("app-missing-{number}");
        let mut session = Session::with_events(&name, &database, commands);
        session.pictures(60);
        session.back_to(SceneKind::Map);
        session.pictures(60);
        let game = session.game();
        assert_eq!(game.scenes.current(), SceneKind::Map, "{number}");
        assert_eq!(game.variables.get(9), 1, "{number}");
        for variable in 1..=3 {
            let expected = i32::from(variable == branch);
            assert_eq!(game.variables.get(variable), expected, "{number}");
        }
        assert_eq!(game.party.data.victories, i32::from(number == 0));
        assert!(!game.transition.is_active() && !game.transition.is_erased_not_active());
    }
}

#[test]
fn a_battle_ends_pictures() {
    let database = database_with_troop();
    for (flags, stays) in [(1, true), (2, false)] {
        let mut picture = [0; 30];
        picture[..7].copy_from_slice(&[1, 0, 160, 120, 0, 100, 0]);
        picture[8..12].fill(100);
        // Above all of the map
        (picture[27], picture[29]) = (7, flags);
        // The file is missing, so it is a chessboard
        let show = testing::text_command(EventCommand::SHOW_PICTURE, 0, "no", &picture);
        let battle = command(
            EventCommand::ENEMY_ENCOUNTER,
            &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        );
        let wait = testing::wait(5);
        let commands = vec![wait.clone(), show, wait, battle, erase_event()];
        let trigger = EventPage::TRIGGER_AUTO_START;
        let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
        let case = Case::new("app-battle-picture", &database, vec![map]);
        let mut session = Session::new(&case, &["--new-game", "--engine", "rpg2k3e"]);
        session.until(SceneKind::Map);
        // A row in the middle, warnings cover others
        let row = |session: &Session| {
            let screen = session.game().view.screen().unwrap();
            screen.pixels()[100 * 320..101 * 320].to_vec()
        };
        let empty = row(&session);
        session.pictures(50);
        let shown = row(&session);
        assert!(shown != empty);
        session.fight();
        session.until(SceneKind::Map);
        let last = row(&session);
        let expected = if stays { shown } else { empty };
        assert!(last == expected, "flags {flags}");
    }
}

#[test]
fn encounters_on_the_way_are_won() {
    let database = database_with_troop();
    let mut case = Case::new("app-encounter", &database, vec![map_with(vec![])]);
    case.tree.maps[1].encounter_steps = 2;
    case.tree.maps[1].encounters = vec![lcf::Encounter { id: 1, troop_id: 1 }];
    let mut session = Session::new(&case, &["--new-game"]);
    session.until(SceneKind::Map);
    for _ in 0..8 {
        let mut keys = [Key::RIGHT, Key::LEFT].into_iter().cycle();
        while session.game().scenes.current() == SceneKind::Map {
            session.hold(keys.next().unwrap(), 20);
        }
        session.fight();
        session.until(SceneKind::Map);
    }
    let party = &session.game().party.data;
    assert_eq!([party.battles, party.victories], [8; 2]);
    assert!(party.steps > 8);
}

#[test]
fn keys_for_scenes() {
    let database = testing::database();
    let options = &["--new-game", "--test-play"];
    let case = Case::new("app-keys", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, options);
    session.until(SceneKind::Map);
    // Menu, settings, debug menu, save
    for key in [Key::ESCAPE, Key::F1, Key::F9, Key::F11] {
        session.hold(key, 2);
        assert_ne!(session.game().scenes.current(), SceneKind::Map, "{key:?}");
        session.back_to(SceneKind::Map);
    }
    session.app.request(Request::OpenSettings);
    session.until(SceneKind::Settings);
    session.back_to(SceneKind::Map);
}

#[test]
fn settings_and_a_new_game_at_the_same_time() {
    let database = testing::database();
    let case = Case::new("app-settings", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &[]);
    session.until(SceneKind::Title);
    session.app.devices.keys.set(Key::F1, true);
    session.hold(Key::RETURN, 2);
    session.app.devices.keys.set(Key::F1, false);
    session.back_to(SceneKind::Map);
    // The settings are still below the map
    session.hold(Key::F1, 2);
    session.until(SceneKind::Settings);
    session.back_to(SceneKind::Map);
    session.app.request(Request::Reset);
    session.until(SceneKind::Title);
}

#[test]
fn game_over_goes_to_the_title() {
    let database = testing::database();
    let trigger = EventPage::TRIGGER_AUTO_START;
    let commands = vec![command(EventCommand::GAME_OVER, &[])];
    let map = map_with(vec![event(1, 8, 3, trigger, commands)]);
    let mut session = Session::new(&Case::new("app-game-over", &database, vec![map]), &[]);
    for _ in 0..2 {
        session.until(SceneKind::Title);
        session.hold(Key::RETURN, 2);
        session.until(SceneKind::Gameover);
        session.hold(Key::RETURN, 2);
    }
    session.until(SceneKind::Title);
}

#[test]
fn battle_test() {
    let database = database_with_troop();
    let case = Case::new("app-battle-test", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &["--battle-test", "1"]);
    session.until(SceneKind::Battle);
    let has_ended = (0..600).any(|number| {
        session.app.devices.keys.set(Key::RETURN, number % 10 < 2);
        !session.picture()
    });
    assert!(has_ended);
}

#[test]
fn a_saved_game_goes_on() {
    let database = testing::database();
    let case = Case::new("app-save", &database, vec![map_with(vec![])]);
    let mut session = Session::new(&case, &["--test-play"]);
    session.until(SceneKind::Title);
    // The list of saved games also opens when it is empty
    session.hold(Key::DOWN, 2);
    session.hold(Key::LSHIFT, 2);
    session.until(SceneKind::Load);
    session.back_to(SceneKind::Title);
    session.hold(Key::UP, 2);
    session.hold(Key::RETURN, 2);

    session.until(SceneKind::Map);
    session.hold(Key::RIGHT, 40);
    session.hold(Key::F11, 2);
    session.until(SceneKind::Save);
    session.hold(Key::RETURN, 2);
    session.until(SceneKind::Map);
    let place = |session: &Session| session.game().player.data.base.position_x;
    let saved = place(&session);
    session.hold(Key::RIGHT, 40);
    assert_ne!(place(&session), saved);

    session.app.request(Request::Reset);
    session.until(SceneKind::Title);
    // The cursor is on the saved game
    session.hold(Key::RETURN, 2);
    session.until(SceneKind::Load);
    session.hold(Key::RETURN, 2);
    session.until(SceneKind::Map);
    assert_eq!(place(&session), saved);
}

#[test]
fn recorded_keys_play_as_without_the_app() {
    let database = testing::database();
    let random = event(1, 8, 3, EventPage::TRIGGER_ACTION, vec![]);
    let mut map = map_with(vec![random]);
    map.events[0].pages[0].move_type = EventPage::MOVE_TYPE_RANDOM;
    map.events[0].pages[0].move_frequency = 8;
    let case = Case::new("app-replay", &database, vec![map]);
    let mut keys: Vec<_> = (1..60).map(|frame| (frame, ",RIGHT")).collect();
    keys.extend((60..200).map(|frame| (frame, if frame % 3 == 0 { ",DOWN" } else { ",LEFT" })));
    keys.push((400, ""));
    let keys = recording(&[vec![(0, "")], keys].concat());
    let folder = TestFolder::new("app-replay-keys");
    let path = folder.0.join("keys");
    std::fs::write(&path, keys).unwrap();
    let options = ["--new-game", "--seed", "5", "--replay-input"];
    let options = [&options[..], &[path.to_str().unwrap()]].concat();

    let mut session = Session::new(&case, &options);
    // Some pictures are for two frames
    session.rate = 50;
    // The first picture only loads the game
    session.pictures(1);
    let mut states = Vec::new();
    while session.picture() {
        states.push(save::trace_state(session.game(), true));
    }
    assert!(states.len() > 300);

    let game = play::load(&session.app.args);
    let mut game = game.unwrap_or_else(|(_, error)| panic!("{error}"));
    let mut expected = Vec::new();
    play::play(&mut game, 5000, Default::default(), |game, _, _, _| {
        expected.push(save::trace_state(game, true));
    });
    let mut expected = expected.into_iter();
    for (picture, state) in states.iter().enumerate() {
        assert!(expected.any(|other| other == *state), "picture {picture}");
    }
}

#[test]
fn a_game_that_is_packed_into_the_app() {
    let database = testing::database();
    let case = Case::new("app-packed", &database, vec![map_with(vec![])]);
    let folder = TestFolder::new(case.name);
    testing::write_game(&folder.0, &case);
    let files = ["RPG_RT.ldb", "RPG_RT.lmt", "RPG_RT.ini", "Map0001.lmu"];
    let files = files.map(|name| {
        let bytes = std::fs::read(folder.0.join(name)).unwrap();
        (format!("My game/{name}"), bytes)
    });
    let files: Vec<_> = { files.iter() }
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    let path = folder.0.join("game.zip");
    std::fs::write(&path, zip(&files)).unwrap();

    let save = folder.0.to_str().unwrap();
    let game = format!("apk://{}", path.display());
    let args = ["--project-path", &game, "--save-path", save, "--new-game"];
    let args = args.map(String::from).to_vec();
    let mut app = App::new(args, |path| View::disk(None).open_exact(path).ok());
    for picture in 1..200 {
        assert!(app.next_picture(Duration::from_millis(17 * picture)));
    }
    let Stage::Playing(game) = &app.stage else {
        panic!("no game");
    };
    assert_eq!(game.scenes.current(), SceneKind::Map);
}
