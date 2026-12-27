//! `config.ini` and the options of the command line that set the same: the reading and writing
//! of `src/game_config.cpp`. The Java side of the app reads and writes the file too
//! (`IniFile.java`).

use std::fmt::Display;
use std::io::Read;

use super::game::Game;
use super::input::Button;
use super::keys::Key;
use super::output;
use super::player_settings::{AudioSettings, Choice, PlayerSettings, ShowFps, Ui};
use crate::files::{Storages, View, path};
use crate::setup::command_line::{Argument, Parser};
use crate::text::Ini;

/// `EASYRPG_CONFIG_NAME`
const FILE_NAME: &str = "config.ini";

/// What `Game_Config::Create` makes
pub struct Loaded {
    pub settings: PlayerSettings,
    /// `--log-file`
    pub log_file: Option<String>,
}

/// The defaults of the platform, then the file in the folder of `--config-path`, then the
/// command line.
pub fn load(ui: Ui, args: &[String], storages: &Storages) -> Loaded {
    let mut settings = PlayerSettings::new(ui);
    settings.folder = text_option(args, &["--config-path", "-c"])
        .filter(|path| !path.is_empty())
        .and_then(|path| open_folder(storages, path));
    if let Some(folder) = &settings.folder
        && let Some(file) = read_file(folder)
    {
        let ini = Ini::parse_long_lines(&file);
        if ini.error_line() == 0 {
            read_ini(&mut settings, &ini);
        } else {
            // The original has no keys at all then
            let name = full_name(folder);
            output::debug(format_args!("Failed to parse ini config file {name}"));
        }
    }
    let log_file = read_args(&mut settings, args);
    Loaded { settings, log_file }
}

/// The folder is made if it is not there.
fn open_folder(storages: &Storages, path: &str) -> Option<View> {
    let (top, path) = storages.locate(path);
    let folder = top.make_folder(&path).ok().and_then(|()| top.enter(&path));
    if folder.is_none() {
        output::debug(format_args!(
            "Could not create global config directory {path}"
        ));
    }
    folder
}

/// An empty file is made if there is none, as by `OpenOrCreateInputStream`.
fn read_file(folder: &View) -> Option<Vec<u8>> {
    if folder.find(FILE_NAME, &[]).is_none() {
        folder.write(FILE_NAME, &[]).ok()?;
    }
    let mut bytes = Vec::new();
    let mut file = folder.open(FILE_NAME, &[]).ok()?;
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn full_name(folder: &View) -> String {
    path::join(&folder.full_path(), FILE_NAME)
}

/// `Game_Config::LoadFromStream`. What is not there or not allowed keeps its value.
fn read_ini(settings: &mut PlayerSettings, ini: &Ini) {
    // A value that is no boolean is false, one that is no number is 0
    let flag = |value: &mut bool, section, name| {
        if ini.get(section, name).is_some() {
            *value = ini.get_boolean(section, name).unwrap_or(false);
        }
    };
    let number = |value: &mut i32, section, name, range: std::ops::RangeInclusive<i32>| {
        if ini.get(section, name).is_some() {
            // What is too large for `int` loses its upper bits
            let number = ini.get_integer(section, name).unwrap_or(0) as i32;
            if range.contains(&number) {
                *value = number;
            }
        }
    };
    let text = |value: &mut String, section, name| {
        if let Some(text) = ini.get(section, name) {
            *value = String::from_utf8_lossy(text).into_owned();
        }
    };

    let video = &mut settings.video;
    flag(&mut video.vsync, "Video", "Vsync");
    flag(&mut video.fullscreen, "Video", "Fullscreen");
    choose(&mut video.fps, ini, "Video", "Fps");
    number(&mut video.fps_limit, "Video", "FpsLimit", 0..=99999);
    number(
        &mut video.window_zoom,
        "Video",
        "WindowZoom",
        i32::MIN..=i32::MAX,
    );
    choose(&mut video.scaling, ini, "Video", "ScalingMode");
    flag(&mut video.stretch, "Video", "Stretch");
    flag(&mut video.touch_ui, "Video", "TouchUi");
    let pause = &mut video.pause_when_focus_lost;
    flag(pause, "Video", "PauseWhenFocusLost");
    choose(&mut video.resolution, ini, "Video", "GameResolution");
    number(&mut video.screen_scale, "Video", "ScreenScale", 50..=150);
    let place = ["WindowX", "WindowY", "WindowWidth", "WindowHeight"];
    if place.iter().all(|name| ini.get("Video", name).is_some()) {
        for (value, name) in video.window_place.iter_mut().zip(place) {
            number(value, "Video", name, i32::MIN..=i32::MAX);
        }
    }

    let audio = &mut settings.audio;
    number(&mut audio.music_volume, "Audio", "MusicVolume", 0..=100);
    number(&mut audio.sound_volume, "Audio", "SoundVolume", 0..=100);
    flag(&mut audio.fluidsynth, "Audio", "Fluidsynth");
    flag(&mut audio.wildmidi, "Audio", "WildMidi");
    text(&mut audio.soundfont, "Audio", "Soundfont");

    let input = &mut settings.input;
    for (button, name) in Button::ALL.into_iter().zip(Button::NAMES) {
        if let Some(keys) = ini.get("Input", name) {
            input.mapping.set(button, &String::from_utf8_lossy(keys));
        }
    }
    flag(&mut input.swap_analog, "Input", "GamepadSwapAnalog");
    flag(
        &mut input.swap_dpad_with_buttons,
        "Input",
        "GamepadSwapDpad",
    );
    flag(&mut input.swap_ab_and_xy, "Input", "GamepadSwapAbxy");
    number(&mut input.speed_a, "Input", "SpeedModifierA", 2..=100);
    number(&mut input.speed_b, "Input", "SpeedModifierB", 2..=100);

    flag(
        &mut settings.settings_autosave,
        "Player",
        "SettingsAutosave",
    );
    flag(&mut settings.settings_in_title, "Player", "SettingsInTitle");
    flag(&mut settings.settings_in_menu, "Player", "SettingsInMenu");
    let language = &mut settings.language_at_start;
    choose(language, ini, "Player", "StartupLangSelect");
    flag(&mut settings.language_in_title, "Player", "LanguageInTitle");
    choose(&mut settings.startup_logos, ini, "Player", "StartupLogos");
    text(&mut settings.font1, "Player", "Font1");
    number(&mut settings.font1_size, "Player", "Font1Size", 6..=16);
    text(&mut settings.font2, "Player", "Font2");
    number(&mut settings.font2_size, "Player", "Font2Size", 6..=16);
    flag(&mut settings.log_enabled, "Player", "Logging");
    let scale = &mut settings.screenshot_scale;
    number(scale, "Player", "ScreenshotScale", 1..=24);
    let timestamp = &mut settings.screenshot_timestamp;
    flag(timestamp, "Player", "ScreenshotTimestamp");
    let automatic = &mut settings.automatic_screenshots;
    flag(automatic, "Player", "AutomaticScreenshots");
    let interval = &mut settings.automatic_screenshots_interval;
    number(
        interval,
        "Player",
        "AutomaticScreenshotsInterval",
        1..=999999,
    );
    let prefer = &mut settings.prefer_easyrpg_map_files;
    flag(prefer, "Player", "PreferEasyRpgMapFiles");
}

fn choose<T: Choice>(value: &mut T, ini: &Ini, section: &str, name: &str) {
    if let Some(chosen) = ini.get(section, name).and_then(T::of_tag) {
        *value = chosen;
    }
}

/// `Game_Config::LoadFromArgs`. Returns the file of `--log-file`.
fn read_args(settings: &mut PlayerSettings, args: &[String]) -> Option<String> {
    let mut log_file = None;
    let mut parser = Parser::new(args);
    let number = |value: &mut i32, arg: &Argument, range: std::ops::RangeInclusive<i32>| {
        if let Some(number) = arg.number(0).filter(|number| range.contains(number)) {
            *value = number;
        }
    };
    let text = |value: &mut String, arg: &Argument| {
        if let Some(text) = arg.values.first() {
            value.clone_from(text);
        }
    };
    while !parser.is_done() {
        let video = &mut settings.video;
        let audio = &mut settings.audio;
        if let Some(arg) = parser.next(&["--vsync", "--no-vsync"], 0) {
            video.vsync = arg.is_on();
        } else if let Some(arg) = parser.next(&["--fps-limit"], 1) {
            number(&mut video.fps_limit, &arg, 0..=99999);
        } else if parser.next(&["--no-fps-limit"], 0).is_some() {
            video.fps_limit = 0;
        } else if parser.next(&["--show-fps"], 0).is_some() {
            video.fps = ShowFps::On;
        } else if parser.next(&["--no-show-fps"], 0).is_some() {
            video.fps = ShowFps::Off;
        } else if parser.next(&["--fps-render-window"], 0).is_some() {
            video.fps = ShowFps::Overlay;
        } else if let Some(arg) = parser.next(&["--pause-focus-lost", "--no-pause-focus-lost"], 0) {
            video.pause_when_focus_lost = arg.is_on();
        } else if parser.next(&["--window"], 0).is_some() {
            video.fullscreen = false;
        } else if parser.next(&["--fullscreen"], 0).is_some() {
            video.fullscreen = true;
        } else if let Some(arg) = parser.next(&["--window-zoom"], 1) {
            number(&mut video.window_zoom, &arg, i32::MIN..=i32::MAX);
        } else if let Some(arg) = parser.next(&["--stretch", "--no-stretch"], 0) {
            video.stretch = arg.is_on();
        } else if let Some(arg) = parser.next(&["--scaling"], 1) {
            choose_arg(&mut video.scaling, &arg);
        } else if let Some(arg) = parser.next(&["--game-resolution"], 1) {
            choose_arg(&mut video.resolution, &arg);
        } else if let Some(arg) = parser.next(&["--autobattle-algo"], 1) {
            text(&mut settings.auto_battle, &arg);
        } else if let Some(arg) = parser.next(&["--enemyai-algo"], 1) {
            text(&mut settings.enemy_ai, &arg);
        } else if parser.next(&["--soundfont-path"], 1).is_some()
            || parser.next(&["--font-path"], 1).is_some()
        {
            // Only the settings of the original look there, and the app does not pass these
        } else if let Some(arg) = parser.next(&["--music-volume"], 1) {
            number(&mut audio.music_volume, &arg, 0..=100);
        } else if let Some(arg) = parser.next(&["--sound-volume"], 1) {
            number(&mut audio.sound_volume, &arg, 0..=100);
        } else if let Some(arg) = parser.next(&["--soundfont"], 1) {
            text(&mut audio.soundfont, &arg);
        } else if let Some(arg) = parser.next(&["--font1"], 1) {
            text(&mut settings.font1, &arg);
        } else if let Some(arg) = parser.next(&["--font1-size"], 1) {
            number(&mut settings.font1_size, &arg, 6..=16);
        } else if let Some(arg) = parser.next(&["--font2"], 1) {
            text(&mut settings.font2, &arg);
        } else if let Some(arg) = parser.next(&["--font2-size"], 1) {
            number(&mut settings.font2_size, &arg, 6..=16);
        } else if let Some(arg) = parser.next(&["--log-file"], 1) {
            log_file = arg.values.first().cloned().or(log_file);
        } else {
            parser.skip();
        }
    }
    log_file
}

fn choose_arg<T: Choice>(value: &mut T, arg: &Argument) {
    let tag = arg.values.first().map(String::as_bytes);
    if let Some(chosen) = tag.and_then(T::of_tag) {
        *value = chosen;
    }
}

/// The value of an option, the last one if it is there more than once
fn text_option<'a>(args: &'a [String], names: &[&str]) -> Option<&'a str> {
    let mut parser = Parser::new(args);
    let mut text = None;
    while !parser.is_done() {
        match parser.next(names, 1) {
            Some(arg) => text = arg.values.first().map(String::as_str).or(text),
            None => parser.skip(),
        }
    }
    text
}

/// A file that is being written
#[derive(Default)]
struct Writer(String);

impl Writer {
    fn section(&mut self, name: &str) {
        if !self.0.is_empty() {
            self.0 += "\n";
        }
        self.0 += &format!("[{name}]\n");
    }

    fn line(&mut self, name: &str, value: impl Display) {
        self.0 += &format!("{name}={value}\n");
    }

    /// A boolean is `1` or `0`
    fn flag(&mut self, name: &str, value: bool) {
        self.line(name, u8::from(value));
    }
}

/// `Game_Config::WriteToStream` with what the user interface has (`Scene_Settings::SaveConfig`)
pub fn write(settings: &PlayerSettings) -> Vec<u8> {
    let is_app = settings.ui == Ui::Android;
    let mut file = Writer::default();

    file.section("Video");
    let video = &settings.video;
    if is_app {
        file.flag("Vsync", video.vsync);
        file.flag("Fullscreen", video.fullscreen);
    }
    // Without windows there is no overlay to choose: the counter is off
    let fps = match video.fps {
        ShowFps::Overlay if !is_app => ShowFps::Off,
        fps => fps,
    };
    file.line("Fps", fps.tag());
    if is_app {
        file.line("FpsLimit", video.fps_limit);
        file.line("ScalingMode", video.scaling.tag());
        file.flag("Stretch", video.stretch);
        file.flag("PauseWhenFocusLost", video.pause_when_focus_lost);
    }
    file.line("GameResolution", video.resolution.tag());
    if is_app {
        file.line("ScreenScale", video.screen_scale);
        let names = ["WindowX", "WindowY", "WindowWidth", "WindowHeight"];
        for (name, value) in names.into_iter().zip(video.window_place) {
            file.line(name, value);
        }
    }

    file.section("Audio");
    // Without sound the original writes what its silent player has: the defaults
    let silent = AudioSettings::default();
    let audio = match settings.has_audio {
        true => &settings.audio,
        false => &silent,
    };
    file.line("MusicVolume", audio.music_volume);
    file.line("SoundVolume", audio.sound_volume);
    file.flag("Fluidsynth", audio.fluidsynth);
    file.flag("WildMidi", audio.wildmidi);
    if is_app {
        // It and the fonts are chosen in the Java settings. The original loses them here
        file.line("Soundfont", &audio.soundfont);
    }

    file.section("Input");
    let input = &settings.input;
    for (button, name) in Button::ALL.into_iter().zip(Button::NAMES) {
        let keys: Vec<_> = input.mapping.keys(button).map(Key::name).collect();
        file.line(name, keys.join(","));
    }
    file.flag("GamepadSwapAnalog", input.swap_analog);
    file.flag("GamepadSwapDpad", input.swap_dpad_with_buttons);
    file.flag("GamepadSwapAbxy", input.swap_ab_and_xy);
    file.line("SpeedModifierA", input.speed_a);
    file.line("SpeedModifierB", input.speed_b);

    file.section("Player");
    file.flag("SettingsAutosave", settings.settings_autosave);
    file.flag("SettingsInTitle", settings.settings_in_title);
    file.flag("SettingsInMenu", settings.settings_in_menu);
    file.line("StartupLangSelect", settings.language_at_start.tag());
    file.flag("LanguageInTitle", settings.language_in_title);
    file.line("StartupLogos", settings.startup_logos.tag());
    if is_app || !settings.hides_fonts {
        file.line("Font1", &settings.font1);
        file.line("Font1Size", settings.font1_size);
        file.line("Font2", &settings.font2);
        file.line("Font2Size", settings.font2_size);
    }
    file.flag("Logging", settings.log_enabled);
    file.line("ScreenshotScale", settings.screenshot_scale);
    file.flag("ScreenshotTimestamp", settings.screenshot_timestamp);
    file.flag("AutomaticScreenshots", settings.automatic_screenshots);
    let interval = settings.automatic_screenshots_interval;
    file.line("AutomaticScreenshotsInterval", interval);
    file.flag("PreferEasyRpgMapFiles", settings.prefer_easyrpg_map_files);
    file.0 += "\n";
    file.0.into_bytes()
}

/// `Scene_Settings::SaveConfig`: writes `config.ini`. `silent` keeps the messages off the
/// screen.
pub fn save(game: &Game, silent: bool) -> bool {
    let settings = &game.player_settings;
    let written = settings.folder.as_ref().and_then(|folder| {
        let name = folder.find(FILE_NAME, &[]);
        let name = name.as_deref().unwrap_or(FILE_NAME);
        folder.write(name, &write(settings)).ok()?;
        Some(full_name(folder))
    });
    match (&written, silent) {
        (None, true) => output::debug(format_args!("Saving configuration file failed!")),
        (None, false) => output::warning(format_args!("Saving configuration file failed!")),
        (Some(name), true) => output::debug(format_args!("Configuration saved to {name}")),
        (Some(name), false) => output::info(format_args!("Configuration saved to {name}")),
    }
    written.is_some()
}

#[cfg(test)]
mod tests {
    use super::super::keys::KeySet;
    use super::super::player_settings::{LanguageAtStart, Resolution, Scaling};
    use super::super::testing::TestFolder;
    use super::*;

    fn read(file: &str) -> PlayerSettings {
        let mut settings = PlayerSettings::new(Ui::Android);
        read_ini(&mut settings, &Ini::parse(file.as_bytes()));
        settings
    }

    #[test]
    fn settings_from_the_file() {
        let settings = read(
            "[Video]\nVsync=0\nFullscreen=no\nFps=overlay\nFpsLimit=30\nScalingMode=integer\n\
             Stretch=1\nScreenScale=151\nGameResolution=wide\nPauseWhenFocusLost=what\n\
             WindowX=4\nWindowY=5\nWindowWidth=6\n\
             [Input]\nSpeedModifierA=5\nSpeedModifierB=1\nGamepadSwapAbxy=true\n\
             SHIFT=Q,TAB\nUP=\n[Player]\nStartupLangSelect=always\nFont1Size=x\n",
        );
        let video = &settings.video;
        assert!(!video.vsync && !video.fullscreen && video.stretch);
        // What is no boolean is false, what is no choice or out of range changes nothing
        assert!(!video.pause_when_focus_lost);
        assert_eq!((video.fps, video.fps_limit), (ShowFps::Overlay, 30));
        assert_eq!((video.scaling, video.screen_scale), (Scaling::Integer, 100));
        assert_eq!(video.resolution, Resolution::Original);
        assert_eq!(video.window_place, [-1; 4]);
        assert_eq!(settings.language_at_start, LanguageAtStart::Always);
        assert_eq!(settings.font1_size, 12);
        let input = &settings.input;
        assert_eq!((input.speed_a, input.speed_b), (5, 10));
        assert!(input.swap_ab_and_xy && !input.swap_analog);
        let mut keys = KeySet::default();
        for key in [Key::TAB, Key::LSHIFT, Key::UP] {
            keys.set(key, true);
        }
        assert_eq!(input.mapping.buttons(&keys), [Button::Shift]);
    }

    #[test]
    fn options_come_after_the_file() {
        let args = "--log-file a --log-file b.log --no-vsync --fps-limit 0 --scaling nearest \
                    --game-resolution ultrawide --stretch --show-fps x --music-volume 101 \
                    --sound-volume 7 --autobattle-algo attack --enemyai-algo RPG_RT+";
        let args: Vec<_> = args.split_whitespace().map(str::to_owned).collect();
        let loaded = load(Ui::Android, &args, &Storages::default());
        assert_eq!(loaded.log_file.as_deref(), Some("b.log"));
        assert!(loaded.settings.folder.is_none());
        let video = &loaded.settings.video;
        assert!(!video.vsync && video.stretch);
        assert_eq!((video.fps, video.fps_limit), (ShowFps::On, 0));
        assert_eq!(video.scaling, Scaling::Nearest);
        assert_eq!(video.resolution.width(), 560);
        let audio = &loaded.settings.audio;
        assert_eq!((audio.music_volume, audio.sound_volume), (100, 7));
        assert_eq!(loaded.settings.auto_battle, "attack");
        assert_eq!(loaded.settings.enemy_ai, "RPG_RT+");
    }

    #[test]
    fn what_is_written_is_read_again() {
        for ui in [Ui::Libretro, Ui::Android] {
            let mut settings = PlayerSettings::new(ui);
            settings.has_audio = true;
            settings.settings_in_menu = true;
            if ui == Ui::Android {
                // The original loses the end of a long line
                let name = "%EC%82%AC%EC%9A%B4%EB%93%9C".repeat(10);
                settings.audio.soundfont = format!("content://a/tree/b%2F{name}.sf2");
                settings.font1 = "content://a/tree/b%2Fc.ttf".into();
                settings.hides_fonts = true;
            }
            settings.input.speed_b = 40;
            settings.input.mapping.add(Button::Decision, Key::Q);
            let file = String::from_utf8(write(&settings)).unwrap();
            let folder = TestFolder::new("config-file");
            std::fs::write(folder.0.join("config.ini"), &file).unwrap();
            let args = ["--config-path".into(), folder.0.display().to_string()];
            let mut again = load(ui, &args, &Storages::default()).settings;
            again.has_audio = true;
            assert_eq!(String::from_utf8(write(&again)).unwrap(), file);
            assert_eq!(again.audio.soundfont, settings.audio.soundfont);
            assert_eq!(again.font1, settings.font1);
            // The keys are in the order of the original, not in that of the adding
            let keys = if ui == Ui::Android {
                "DECISION=RETURN,SPACE,Q,Z,SELECT,JOY_A\n"
            } else {
                "DECISION=Q,JOY_A\n"
            };
            assert!(file.contains(keys), "{file}");
        }
    }
}
