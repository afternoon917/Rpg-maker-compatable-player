//! Settings of the player that are the same for all games: `config.ini` and options of the
//! command line, see `src/game_config.cpp`.
//!
//! Only what concerns the picture, the keys and the log is here.

use std::path::{Path, PathBuf};

use super::keys::Mapping;
use crate::engine::input::Button;
use crate::engine::output;
use crate::setup::command_line::Parser;
use crate::text::Ini;

/// `EASYRPG_CONFIG_NAME`
const FILE_NAME: &str = "config.ini";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub video: VideoConfig,
    pub input: InputConfig,
    has_log: bool,
    /// File for the messages of the engine
    pub log_file: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            video: VideoConfig::default(),
            input: InputConfig::default(),
            has_log: true,
            log_file: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scaling {
    /// Pixels of different sizes
    Nearest,
    /// Only whole multiples
    Integer,
    /// Pixels of the same size, the edges between them are blurred
    Bilinear,
}

/// Width of the picture for games that do not set it themselves
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    Original,
    Widescreen,
    Ultrawide,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoConfig {
    /// On a phone without the bars of the system
    pub fullscreen: bool,
    pub vsync: bool,
    /// Pictures in a second without `vsync`, 0 for no limit
    pub fps_limit: u32,
    pub show_fps: bool,
    pub scaling: Scaling,
    /// To the width of the window
    pub stretch: bool,
    pub pause_when_focus_lost: bool,
    pub resolution: Resolution,
    /// Percent of the window
    pub screen_scale: i32,
}

impl Default for VideoConfig {
    fn default() -> Self {
        Self {
            fullscreen: true,
            vsync: true,
            fps_limit: 60,
            show_fps: false,
            scaling: Scaling::Bilinear,
            stretch: false,
            pause_when_focus_lost: true,
            resolution: Resolution::Original,
            screen_scale: 100,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputConfig {
    pub mapping: Mapping,
    /// Speed while the buttons `FastForwardA` and `FastForwardB` are down
    pub speed_a: u32,
    pub speed_b: u32,
    pub swap_sticks: bool,
    pub swap_dpad_with_buttons: bool,
    pub swap_ab_and_xy: bool,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self {
            mapping: Mapping::default(),
            speed_a: 3,
            speed_b: 10,
            swap_sticks: false,
            swap_dpad_with_buttons: false,
            swap_ab_and_xy: false,
        }
    }
}

impl Config {
    /// `Game_Config::Create`: the file in the folder of `--config-path`, then the command
    /// line.
    pub fn load(args: &[String]) -> Self {
        let mut config = Self::default();
        if let Some(folder) = text_option(args, &["--config-path", "-c"])
            && let Ok(file) = std::fs::read(Path::new(folder).join(FILE_NAME))
        {
            let ini = Ini::parse(&file);
            if ini.error_line() == 0 {
                config.read_ini(&ini);
            } else {
                output::debug(format_args!("Failed to parse ini config file {folder}"));
            }
        }
        config.read_args(args);
        config
    }

    fn read_ini(&mut self, ini: &Ini) {
        let text = |section, name| {
            let value = ini.get(section, name)?;
            Some(String::from_utf8_lossy(value))
        };
        let read_bool = |value: &mut bool, section, name| {
            *value = ini.get_boolean(section, name).unwrap_or(*value);
        };
        // What is out of range does not count
        let read_number = |value: &mut u32, section, name, range: std::ops::RangeInclusive<u32>| {
            let number = ini.get_integer(section, name);
            let number = number.and_then(|number| u32::try_from(number).ok());
            *value = number
                .filter(|number| range.contains(number))
                .unwrap_or(*value);
        };

        let video = &mut self.video;
        read_bool(&mut video.fullscreen, "Video", "Fullscreen");
        read_bool(&mut video.vsync, "Video", "Vsync");
        read_number(&mut video.fps_limit, "Video", "FpsLimit", 0..=99999);
        if let Some(fps) = text("Video", "Fps") {
            // The original shows "on" in the title of the window if there is one
            video.show_fps = matches!(&*fps, "on" | "overlay");
        }
        if let Some(scaling) = text("Video", "ScalingMode") {
            video.set_scaling(&scaling);
        }
        read_bool(&mut video.stretch, "Video", "Stretch");
        read_bool(
            &mut video.pause_when_focus_lost,
            "Video",
            "PauseWhenFocusLost",
        );
        if let Some(resolution) = text("Video", "GameResolution") {
            video.set_resolution(&resolution);
        }
        let mut screen_scale = video.screen_scale as u32;
        read_number(&mut screen_scale, "Video", "ScreenScale", 50..=150);
        video.screen_scale = screen_scale as i32;

        let input = &mut self.input;
        for (button, name) in Button::ALL.into_iter().zip(Button::NAMES) {
            if let Some(keys) = text("Input", name) {
                input.mapping.set(button, &keys);
            }
        }
        read_number(&mut input.speed_a, "Input", "SpeedModifierA", 2..=100);
        read_number(&mut input.speed_b, "Input", "SpeedModifierB", 2..=100);
        read_bool(&mut input.swap_sticks, "Input", "GamepadSwapAnalog");
        read_bool(
            &mut input.swap_dpad_with_buttons,
            "Input",
            "GamepadSwapDpad",
        );
        read_bool(&mut input.swap_ab_and_xy, "Input", "GamepadSwapAbxy");
        read_bool(&mut self.has_log, "Player", "Logging");
    }

    /// `LoadFromArgs`
    fn read_args(&mut self, args: &[String]) {
        let video = &mut self.video;
        let mut parser = Parser::new(args);
        while !parser.is_done() {
            if let Some(arg) = parser.next(&["--vsync", "--no-vsync"], 0) {
                video.vsync = arg.is_on();
            } else if let Some(arg) = parser.next(&["--fps-limit"], 1) {
                let limit = arg.number(0).and_then(|limit| u32::try_from(limit).ok());
                video.fps_limit = limit.unwrap_or(video.fps_limit);
            } else if parser.next(&["--no-fps-limit"], 0).is_some() {
                video.fps_limit = 0;
            } else if let Some(arg) = parser.next(&["--show-fps", "--no-show-fps"], 0) {
                video.show_fps = arg.is_on();
            } else if parser.next(&["--fps-render-window"], 0).is_some() {
                video.show_fps = true;
            } else if let Some(arg) =
                parser.next(&["--pause-focus-lost", "--no-pause-focus-lost"], 0)
            {
                video.pause_when_focus_lost = arg.is_on();
            } else if parser.next(&["--window"], 0).is_some() {
                video.fullscreen = false;
            } else if parser.next(&["--fullscreen"], 0).is_some() {
                video.fullscreen = true;
            } else if let Some(arg) = parser.next(&["--stretch", "--no-stretch"], 0) {
                video.stretch = arg.is_on();
            } else if let Some(arg) = parser.next(&["--scaling"], 1) {
                arg.values.iter().for_each(|value| video.set_scaling(value));
            } else if let Some(arg) = parser.next(&["--game-resolution"], 1) {
                arg.values
                    .iter()
                    .for_each(|value| video.set_resolution(value));
            } else {
                parser.skip();
            }
        }
        let log_file = text_option(args, &["--log-file"]).filter(|_| self.has_log);
        self.log_file = log_file.map(PathBuf::from);
    }
}

impl VideoConfig {
    fn set_scaling(&mut self, name: &str) {
        self.scaling = match name {
            "nearest" => Scaling::Nearest,
            "integer" => Scaling::Integer,
            "bilinear" => Scaling::Bilinear,
            _ => self.scaling,
        };
    }

    fn set_resolution(&mut self, name: &str) {
        self.resolution = match name {
            "original" => Resolution::Original,
            "widescreen" => Resolution::Widescreen,
            "ultrawide" => Resolution::Ultrawide,
            _ => self.resolution,
        };
    }
}

impl Resolution {
    pub fn width(self) -> i32 {
        match self {
            Resolution::Original => 320,
            Resolution::Widescreen => 416,
            Resolution::Ultrawide => 560,
        }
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

#[cfg(test)]
mod tests {
    use super::super::keys::{Key, KeySet};
    use super::*;

    #[test]
    fn settings_from_the_file() {
        let mut config = Config::default();
        config.read_ini(&Ini::parse(
            b"[Video]\nVsync=0\nFullscreen=0\nFps=overlay\nFpsLimit=30\nScalingMode=integer\nStretch=1\n\
              ScreenScale=151\nGameResolution=wide\nPauseWhenFocusLost=false\n\
              [Input]\nSpeedModifierA=5\nSpeedModifierB=1\nGamepadSwapAbxy=true\n\
              SHIFT=Q,TAB\nUP=\n",
        ));
        assert_eq!(
            config.video,
            VideoConfig {
                fullscreen: false,
                vsync: false,
                fps_limit: 30,
                show_fps: true,
                scaling: Scaling::Integer,
                stretch: true,
                pause_when_focus_lost: false,
                resolution: Resolution::Original,
                screen_scale: 100,
            }
        );
        let input = &config.input;
        assert_eq!((input.speed_a, input.speed_b), (5, 10));
        assert!(input.swap_ab_and_xy && !input.swap_sticks);
        let mut keys = KeySet::default();
        for key in [Key::TAB, Key::LSHIFT, Key::UP] {
            keys.set(key, true);
        }
        assert_eq!(input.mapping.buttons(&keys), [Button::Up, Button::Shift]);
    }

    #[test]
    fn options_come_after_the_file() {
        let args = "--config-path /none --log-file a --log-file b.log --no-vsync --fps-limit 0 \
                    --scaling nearest --game-resolution ultrawide --stretch --show-fps x";
        let args: Vec<_> = args.split(' ').map(str::to_owned).collect();
        let config = Config::load(&args);
        assert_eq!(config.log_file.as_deref(), Some(Path::new("b.log")));
        let video = &config.video;
        assert!(!video.vsync && video.stretch && video.show_fps);
        assert_eq!(video.fps_limit, 0);
        assert_eq!(video.scaling, Scaling::Nearest);
        assert_eq!(video.resolution.width(), 560);
    }
}
