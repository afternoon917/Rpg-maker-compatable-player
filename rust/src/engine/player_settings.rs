//! The settings of the player, the same for all games: `Game_Config` of `src/game_config.h`.
//! [`config_file`](super::config_file) reads and writes them.
//!
//! What a platform does not have is kept as it was read, but it is not shown and not written.

use super::input::{Button, Input};
use super::keys::Mapping;
use crate::files::View;

/// The user interface that the settings belong to (`BaseUi`): what it can do decides which
/// of them exist, and it has its own keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ui {
    /// That of the headless original
    #[default]
    Libretro,
    /// That of an app: SDL on Android
    Android,
}

/// A value of an `EnumConfigParam`: what stands for it in `config.ini`
pub trait Choice: Copy + Eq + 'static {
    const ALL: &'static [Self];

    fn tag(self) -> &'static str;

    fn of_tag(tag: &[u8]) -> Option<Self> {
        let mut all = Self::ALL.iter().copied();
        all.find(|value| value.tag().as_bytes() == tag)
    }
}

macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($(#[$value_doc:meta])* $value:ident = $tag:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum $name {
            $($(#[$value_doc])* $value,)*
        }

        impl Choice for $name {
            const ALL: &[Self] = &[$(Self::$value,)*];

            fn tag(self) -> &'static str {
                match self {
                    $(Self::$value => $tag,)*
                }
            }
        }
    };
}

choice! {
    /// `ConfigEnum::ScalingMode`
    Scaling {
        /// Pixels of different sizes
        #[default]
        Nearest = "nearest",
        /// Only whole multiples
        Integer = "integer",
        /// Pixels of the same size, the edges between them are blurred
        Bilinear = "bilinear",
    }
}

choice! {
    /// Width of the picture for games that do not set it themselves
    Resolution {
        #[default]
        Original = "original",
        Widescreen = "widescreen",
        Ultrawide = "ultrawide",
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

choice! {
    /// `ConfigEnum::ShowFps`
    ShowFps {
        #[default]
        Off = "off",
        On = "on",
        /// Also inside of a window
        Overlay = "overlay",
    }
}

choice! {
    /// `ConfigEnum::StartupLangSelect`
    LanguageAtStart {
        Never = "never",
        /// When there are no saved games
        #[default]
        FirstStart = "FirstStartup",
        Always = "always",
    }
}

choice! {
    /// `ConfigEnum::StartupLogos`
    StartupLogos {
        None = "none",
        /// Those that the game brings
        #[default]
        Custom = "custom",
        All = "all",
    }
}

/// `Game_ConfigVideo`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSettings {
    pub vsync: bool,
    /// On a phone without the bars of the system
    pub fullscreen: bool,
    pub fps: ShowFps,
    /// What the key that hides the counter goes back to (`original_fps_show_state`)
    pub fps_before: ShowFps,
    /// Pictures in a second without `vsync`, 0 for no limit
    pub fps_limit: i32,
    pub window_zoom: i32,
    pub scaling: Scaling,
    /// To the width of the window
    pub stretch: bool,
    pub touch_ui: bool,
    pub pause_when_focus_lost: bool,
    pub resolution: Resolution,
    /// Percent of the window
    pub screen_scale: i32,
    /// `WindowX`, `WindowY`, `WindowWidth`, `WindowHeight`: where a window was, -1 for nowhere
    pub window_place: [i32; 4],
}

impl VideoSettings {
    /// `ToggleShowFps`
    pub fn toggle_fps(&mut self) {
        if self.fps != ShowFps::Off {
            self.fps_before = std::mem::replace(&mut self.fps, ShowFps::Off);
        } else if self.fps_before == ShowFps::Off {
            self.fps = ShowFps::On;
        } else {
            self.fps = self.fps_before;
        }
    }

    /// `SetShowFps`, by the settings
    pub fn set_fps(&mut self, fps: ShowFps) {
        self.fps = fps;
        self.fps_before = fps;
    }
}

/// `Game_ConfigAudio`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioSettings {
    /// Percent
    pub music_volume: i32,
    pub sound_volume: i32,
    /// Plays MIDI files with a soundfont if there is one.
    pub fluidsynth: bool,
    /// Otherwise GUS patches, if there is a configuration file for them
    pub wildmidi: bool,
    /// Path of a file, empty to search for one
    pub soundfont: String,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            music_volume: 100,
            sound_volume: 100,
            fluidsynth: true,
            wildmidi: true,
            soundfont: String::new(),
        }
    }
}

/// `Game_ConfigInput`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputSettings {
    pub mapping: Mapping,
    /// Speed while the buttons `FastForwardA` and `FastForwardB` are down
    pub speed_a: i32,
    pub speed_b: i32,
    pub swap_analog: bool,
    pub swap_dpad_with_buttons: bool,
    pub swap_ab_and_xy: bool,
}

impl InputSettings {
    /// How many times faster than normal the game runs with these keys down
    pub fn speed(&self, input: &Input) -> i32 {
        if input.is_pressed(Button::FastForwardB) {
            self.speed_b
        } else if input.is_pressed(Button::FastForwardA) {
            self.speed_a
        } else {
            1
        }
    }
}

/// All of `config.ini`, the fields of `Game_ConfigPlayer` directly in it.
#[derive(Clone, Debug)]
pub struct PlayerSettings {
    pub ui: Ui,
    /// The program can play sounds; `--no-audio` takes that away.
    pub has_audio: bool,
    /// The folder of `config.ini`, `None` without one: then nothing can be saved.
    pub folder: Option<View>,

    pub video: VideoSettings,
    pub audio: AudioSettings,
    pub input: InputSettings,

    pub settings_autosave: bool,
    /// The title has a command for the settings.
    pub settings_in_title: bool,
    /// The main menu has one.
    pub settings_in_menu: bool,
    pub language_at_start: LanguageAtStart,
    pub language_in_title: bool,
    pub startup_logos: StartupLogos,
    /// Path of a font file, empty for the built-in one
    pub font1: String,
    pub font1_size: i32,
    pub font2: String,
    pub font2_size: i32,
    pub log_enabled: bool,
    pub screenshot_scale: i32,
    pub screenshot_timestamp: bool,
    pub automatic_screenshots: bool,
    /// Seconds
    pub automatic_screenshots_interval: i32,
    pub prefer_easyrpg_map_files: bool,
    /// The names of the algorithms for those who fight by themselves, as options give them
    pub auto_battle: String,
    pub enemy_ai: String,
    /// The settings of the engine were shown. From then on the original does not write the
    /// fonts if it cannot use any (`Game_ConfigPlayer::Hide`).
    pub hides_fonts: bool,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self::new(Ui::default())
    }
}

impl PlayerSettings {
    /// `ToggleFullscreen`, which only an app has
    pub fn toggle_fullscreen(&mut self) {
        if self.ui == Ui::Android {
            self.video.fullscreen ^= true;
        }
    }

    /// `IsFullscreen`. Without an app nobody knows, and the original says yes.
    pub fn is_fullscreen(&self) -> bool {
        self.ui != Ui::Android || self.video.fullscreen
    }

    /// The defaults of a platform
    pub fn new(ui: Ui) -> Self {
        let is_app = ui == Ui::Android;
        Self {
            ui,
            has_audio: is_app,
            folder: None,
            video: VideoSettings {
                vsync: true,
                fullscreen: true,
                fps: ShowFps::Off,
                fps_before: ShowFps::Off,
                fps_limit: 60,
                window_zoom: 2,
                scaling: if is_app {
                    Scaling::Bilinear
                } else {
                    Scaling::Nearest
                },
                stretch: false,
                touch_ui: true,
                pause_when_focus_lost: true,
                resolution: Resolution::Original,
                screen_scale: 100,
                window_place: [-1; 4],
            },
            audio: AudioSettings::default(),
            input: InputSettings {
                mapping: Mapping::of(ui),
                speed_a: 3,
                speed_b: 10,
                swap_analog: false,
                swap_dpad_with_buttons: false,
                swap_ab_and_xy: false,
            },
            settings_autosave: false,
            settings_in_title: false,
            settings_in_menu: false,
            language_at_start: LanguageAtStart::FirstStart,
            language_in_title: true,
            startup_logos: StartupLogos::Custom,
            font1: String::new(),
            font1_size: 12,
            font2: String::new(),
            font2_size: 12,
            log_enabled: is_app,
            screenshot_scale: 1,
            screenshot_timestamp: true,
            automatic_screenshots: false,
            automatic_screenshots_interval: 30,
            prefer_easyrpg_map_files: true,
            auto_battle: String::new(),
            enemy_ai: String::new(),
            hides_fonts: false,
        }
    }
}
