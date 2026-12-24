//! The settings, with several levels of lists: `src/window_settings.cpp`.
//!
//! Which options there are depends on the user interface ([`Ui`]) and on the game. The pages
//! for fonts and soundfonts cannot be reached on either platform and are not there.

use std::time::{SystemTime, UNIX_EPOCH};

use super::window::Window;
use super::window_base::item_color;
use crate::engine::font::{Font, system_color};
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::player_settings::{
    Choice, LanguageAtStart, PlayerSettings, Resolution, Scaling, ShowFps, StartupLogos, Ui,
};
use crate::engine::text_draw::{self, Align};
use crate::engine::window_selectable::Selectable;

/// `Window_Settings::UiMode`: what the scene shows
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The scene ends
    #[default]
    None,
    Main,
    Input,
    ButtonCategory,
    /// The buttons of games, of the program and for testing
    ButtonsGame,
    ButtonsEngine,
    ButtonsDeveloper,
    ButtonOption,
    ButtonAdd,
    ButtonRemove,
    Video,
    Audio,
    AudioMidi,
    License,
    Engine,
    Save,
    End,
    About,
    Language,
}

const MODES: usize = Mode::Language as usize + 1;

/// What an option changes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Fullscreen,
    Fps,
    Vsync,
    FpsLimit,
    Stretch,
    Scaling,
    PauseWhenFocusLost,
    Resolution,
    ScreenScale,
    MusicVolume,
    SoundVolume,
    NativeMidi,
    StartupLogos,
    SettingsAutosave,
    SettingsInTitle,
    SettingsInMenu,
    LanguageAtStart,
    LanguageInTitle,
    Logging,
    ScreenshotScale,
    ScreenshotTimestamp,
    AutomaticScreenshots,
    ScreenshotInterval,
    SwapAbAndXy,
    SwapAnalog,
    SwapDpad,
    SpeedA,
    SpeedB,
}

/// What an option does when it is chosen
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Only the sound
    Nothing,
    /// To another page. The number is the button, -1 for none.
    Push(Mode, i32),
    Change(Setting),
}

/// `OptionMode`: how the value is chosen
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The action does all there is to do
    Plain,
    /// A number that is typed
    Range { min: i32, max: i32 },
    /// One of these: its number, name and help
    Picker(Vec<(i32, &'static str, &'static str)>),
}

#[derive(Clone, Debug)]
pub struct SettingOption {
    text: String,
    value_text: String,
    pub help: String,
    help2: String,
    pub kind: Kind,
    color: i32,
    /// `None` for one that is locked: it is gray.
    pub action: Option<Action>,
    /// The number of a range or picker: now, and when the page was made
    pub current: i32,
    pub original: i32,
}

/// `StackFrame`: a page
#[derive(Debug, Default)]
pub struct Frame {
    pub mode: Mode,
    /// -1 for none
    pub arg: i32,
    /// For the scene while a key is added: it waits for all keys to be up, and then this
    /// long for a new one.
    pub keys_were_up: bool,
    pub waited: i32,
    options: Vec<SettingOption>,
}

pub struct WindowSettings {
    pub window: Window,
    pub list: Selectable,
    stack: Vec<Frame>,
    /// Cursor and first row of each kind of page
    memory: [(i32, i32); MODES],
}

impl WindowSettings {
    /// With the empty page [`Mode::None`]
    pub fn new(game: &Game, x: i32, y: i32, width: i32, height: i32) -> Self {
        let window = Window::new(game, x, y, width, height);
        let list = Selectable::new(0);
        let frame = Frame {
            arg: -1,
            ..Frame::default()
        };
        Self {
            window,
            list,
            stack: vec![frame],
            memory: [(0, 0); MODES],
        }
    }

    pub fn frame(&mut self) -> &mut Frame {
        let top = self.stack.len() - 1;
        &mut self.stack[top]
    }

    pub fn mode(&self) -> Mode {
        self.stack.last().map_or(Mode::None, |frame| frame.mode)
    }

    pub fn push(&mut self, game: &mut Game, mode: Mode, arg: i32) {
        self.save_position();
        self.stack.push(Frame {
            mode,
            arg,
            ..Frame::default()
        });
        self.refresh(game);
        self.restore_position();
    }

    pub fn pop(&mut self, game: &mut Game) {
        self.save_position();
        // The empty page at the bottom stays
        if self.stack.len() > 1 {
            self.stack.pop();
        }
        self.refresh(game);
        self.restore_position();
    }

    fn save_position(&mut self) {
        let mode = self.mode();
        if mode != Mode::None {
            self.memory[mode as usize] = (self.list.index, self.list.top_row(&self.window));
        }
    }

    fn restore_position(&mut self) {
        let mode = self.mode();
        if mode != Mode::None {
            let (index, top_row) = self.memory[mode as usize];
            self.list.index = index;
            self.list.set_top_row(&mut self.window, top_row);
        }
    }

    /// The option under the cursor
    pub fn current(&mut self) -> Option<&mut SettingOption> {
        let index = usize::try_from(self.list.index).ok()?;
        self.frame().options.get_mut(index)
    }

    /// `IsCurrentActionEnabled`
    pub fn is_current_enabled(&mut self) -> bool {
        self.current().is_some_and(|option| option.action.is_some())
    }

    /// Runs the action of the option under the cursor.
    pub fn act(&mut self, game: &mut Game) {
        let Some(option) = self.current() else {
            return;
        };
        let (action, value) = (option.action, option.current);
        match action {
            Some(Action::Push(mode, arg)) => self.push(game, mode, arg),
            Some(Action::Change(setting)) => change(&mut game.player_settings, setting, value),
            Some(Action::Nothing) | None => {}
        }
    }

    /// The texts for the two help windows. The second one is hidden without a text.
    pub fn help(&self, index: i32) -> (&str, &str) {
        let options = self.stack.last().map(|frame| &frame.options);
        let index = usize::try_from(index).ok();
        match options.zip(index).and_then(|(options, i)| options.get(i)) {
            Some(option) => (&option.help, &option.help2),
            None => ("", ""),
        }
    }

    /// Makes the options of the page again and draws them.
    pub fn refresh(&mut self, game: &mut Game) {
        let mode = self.frame().mode;
        let mut page = Page(Vec::new());
        match mode {
            Mode::Input => page.input(&game.player_settings),
            Mode::Video => page.video(game),
            Mode::Audio => page.audio(&game.player_settings),
            Mode::AudioMidi => page.audio_midi(&game.player_settings),
            Mode::Engine => page.engine(game),
            Mode::License => page.license(game.player_settings.ui),
            Mode::ButtonCategory => page.button_category(),
            Mode::ButtonsGame | Mode::ButtonsEngine | Mode::ButtonsDeveloper => {
                // The width of the page before, which all pages share
                let (width, _) = self.window.contents_size();
                page.button_list(game, mode, width);
            }
            _ => {}
        }
        self.frame().options = page.0;
        let count = self.frame().options.len() as i32;
        self.list.item_max = count;
        if mode == Mode::None || count == 0 {
            self.list.set_index(&mut self.window, -1);
        }
        self.list.create_contents(&mut self.window);
        for index in 0..count {
            self.draw_option(game, index);
        }
    }

    fn draw_option(&mut self, game: &Game, index: i32) {
        let rect = self.list.item_rect(&self.window, index);
        let option = self.stack.last().and_then(|frame| {
            let index = usize::try_from(index).ok()?;
            frame.options.get(index)
        });
        let Some(option) = option else { return };
        if let Some(contents) = &mut self.window.contents {
            contents.clear_rect(&rect);
        }
        let color = match option.action {
            Some(_) => option.color,
            None => item_color(false),
        };
        let at = (rect.x, rect.y);
        (self.window).draw_text(game, at, color, &option.text, Align::Left);
        let at = (rect.x + rect.width, rect.y);
        (self.window).draw_text(game, at, color, &option.value_text, Align::Right);
    }

    pub fn update(&mut self, game: &mut Game) {
        self.list.update_window(&mut self.window, game);
    }
}

/// The action of an option that changes a setting; `value` is the number of a range or picker.
fn change(settings: &mut PlayerSettings, setting: Setting, value: i32) {
    fn flip(value: &mut bool) {
        *value = !*value;
    }
    fn choose<T: Choice>(old: &mut T, value: i32) {
        let new = usize::try_from(value).ok().and_then(|i| T::ALL.get(i));
        if let Some(new) = new {
            *old = *new;
        }
    }
    use Setting as S;
    match setting {
        S::Fullscreen => settings.toggle_fullscreen(),
        S::Fps => {
            let mut fps = settings.video.fps;
            choose(&mut fps, value);
            settings.video.set_fps(fps);
        }
        S::Vsync => flip(&mut settings.video.vsync),
        S::FpsLimit => settings.video.fps_limit = value,
        S::Stretch => flip(&mut settings.video.stretch),
        S::Scaling => choose(&mut settings.video.scaling, value),
        S::PauseWhenFocusLost => flip(&mut settings.video.pause_when_focus_lost),
        S::Resolution => choose(&mut settings.video.resolution, value),
        S::ScreenScale => settings.video.screen_scale = value,
        S::MusicVolume => settings.audio.music_volume = value,
        S::SoundVolume => settings.audio.sound_volume = value,
        S::NativeMidi => flip(&mut settings.audio.native_midi),
        S::StartupLogos => choose(&mut settings.startup_logos, value),
        S::SettingsAutosave => flip(&mut settings.settings_autosave),
        S::SettingsInTitle => flip(&mut settings.settings_in_title),
        S::SettingsInMenu => flip(&mut settings.settings_in_menu),
        S::LanguageAtStart => choose(&mut settings.language_at_start, value),
        S::LanguageInTitle => flip(&mut settings.language_in_title),
        S::Logging => flip(&mut settings.log_enabled),
        S::ScreenshotScale => settings.screenshot_scale = value,
        S::ScreenshotTimestamp => flip(&mut settings.screenshot_timestamp),
        S::AutomaticScreenshots => flip(&mut settings.automatic_screenshots),
        S::ScreenshotInterval => settings.automatic_screenshots_interval = value,
        S::SwapAbAndXy => flip(&mut settings.input.swap_ab_and_xy),
        S::SwapAnalog => flip(&mut settings.input.swap_analog),
        S::SwapDpad => flip(&mut settings.input.swap_dpad_with_buttons),
        S::SpeedA => settings.input.speed_a = value,
        S::SpeedB => settings.input.speed_b = value,
    }
}

/// The options of a page while it is made
struct Page(Vec<SettingOption>);

impl Page {
    /// `MenuItem`: a line with a fixed value
    fn item(&mut self, name: &str, help: &str, value: &str, action: Action) -> &mut SettingOption {
        self.0.push(SettingOption {
            text: name.to_owned(),
            value_text: value.to_owned(),
            help: help.to_owned(),
            help2: String::new(),
            kind: Kind::Plain,
            color: system_color::DEFAULT,
            action: Some(action),
            current: 0,
            original: 0,
        });
        let last = self.0.len() - 1;
        &mut self.0[last]
    }

    fn toggle(&mut self, name: &str, help: &str, setting: Setting, on: bool) -> &mut SettingOption {
        let value = if on { "[ON]" } else { "[OFF]" };
        self.item(name, help, value, Action::Change(setting))
    }

    fn range(
        &mut self,
        (name, help): (&str, &str),
        setting: Setting,
        value: i32,
        (min, max): (i32, i32),
    ) -> &mut SettingOption {
        let option = self.item(name, help, &value.to_string(), Action::Change(setting));
        option.kind = Kind::Range { min, max };
        (option.current, option.original) = (value, value);
        option
    }

    /// `texts` has a name and a help for each value. `is_valid` sorts out what the user
    /// interface cannot do.
    fn choice<T: Choice>(
        &mut self,
        (name, help): (&str, &str),
        setting: Setting,
        value: T,
        texts: &[(&'static str, &'static str)],
        is_valid: impl Fn(T) -> bool,
    ) -> &mut SettingOption {
        let current = T::ALL.iter().position(|one| *one == value).unwrap_or(0);
        let text = texts.get(current).map_or("", |text| text.0);
        let choices = (0..).zip(T::ALL.iter().zip(texts));
        let choices = choices
            .filter(|(_, (one, _))| is_valid(**one))
            .map(|(number, (_, (name, help)))| (number, *name, *help))
            .collect();
        let option = self.item(name, help, text, Action::Change(setting));
        option.kind = Kind::Picker(choices);
        (option.current, option.original) = (current as i32, current as i32);
        option
    }

    fn video(&mut self, game: &Game) {
        let is_app = game.player_settings.ui == Ui::Android;
        let video = &game.player_settings.video;
        let renderer = match is_app {
            true => "SDL3 (Software)",
            false => "Libretro (Software)",
        };
        let help = "The rendering engine";
        self.item("Renderer", help, renderer, Action::Nothing)
            .action = None;
        if is_app {
            let help = "Toggle between fullscreen and window mode";
            self.toggle("Fullscreen", help, Setting::Fullscreen, video.fullscreen);
        }
        // In a window the counter can be in the title bar; without windows it cannot.
        let fps = match video.fps {
            ShowFps::Overlay if !is_app => ShowFps::Off,
            fps => fps,
        };
        let texts = [
            ("[OFF]", "Do not show the FPS counter"),
            ("[ON]", "Show the FPS counter"),
            ("Overlay", "Always show the FPS counter inside the window"),
        ];
        let about = ("FPS counter", "How to display the FPS counter");
        self.choice(about, Setting::Fps, fps, &texts, |fps| {
            is_app || fps != ShowFps::Overlay
        });
        if is_app {
            let help = "Toggle V-Sync mode (Recommended: ON)";
            self.toggle("V-Sync", help, Setting::Vsync, video.vsync);
            let about = (
                "Frame Limiter",
                "Toggle the frames per second limit (Recommended: 60)",
            );
            let option = self.range(about, Setting::FpsLimit, video.fps_limit, (0, 99999));
            if video.vsync {
                "This option requires V-Sync to be disabled".clone_into(&mut option.help);
                option.action = None;
            }
            let help = "Stretch to the width of the window/screen";
            self.toggle("Stretch", help, Setting::Stretch, video.stretch);
            let texts = [
                ("Nearest", "Scale to screen size (Causes scaling artifacts)"),
                ("Integer", "Scale to multiple of the game resolution"),
                (
                    "Bilinear",
                    "Like Nearest, but output is blurred to avoid artifacts",
                ),
            ];
            let about = ("Scaling method", "How the output is scaled");
            let scaling: Scaling = video.scaling;
            self.choice(about, Setting::Scaling, scaling, &texts, |_| true);
            let help = "Pause the program when it is in the background";
            let on = video.pause_when_focus_lost;
            self.toggle(
                "Pause when focus lost",
                help,
                Setting::PauseWhenFocusLost,
                on,
            );
        }
        let texts = [
            (
                "Original (Recommended)",
                "The default resolution (320x240, 4:3)",
            ),
            (
                "Widescreen (Experimental)",
                "Can cause glitches (416x240, 16:9)",
            ),
            (
                "Ultrawide (Experimental)",
                "Can cause glitches (560x240, 21:9)",
            ),
        ];
        let about = ("Resolution", "Game resolution. Changes require a restart.");
        let resolution: Resolution = video.resolution;
        let option = self.choice(about, Setting::Resolution, resolution, &texts, |_| true);
        if game.env.has_custom_resolution {
            "This game uses a custom resolution".clone_into(&mut option.help);
            option.action = None;
        }
        if is_app {
            let about = ("Scaling", "Adjust screen scaling (Overscan/Underscan)");
            self.range(about, Setting::ScreenScale, video.screen_scale, (50, 150));
        }
    }

    fn audio(&mut self, settings: &PlayerSettings) {
        let audio = &settings.audio;
        let about = ("BGM Volume", "Volume of the background music");
        self.range(about, Setting::MusicVolume, audio.music_volume, (0, 100));
        let about = ("SFX Volume", "Volume of the sound effects");
        self.range(about, Setting::SoundVolume, audio.sound_volume, (0, 100));
        let action = Action::Push(Mode::AudioMidi, -1);
        self.item("MIDI drivers", "Configure MIDI playback", "", action);
    }

    /// The players for MIDI files: the first one that works is used.
    fn audio_midi(&mut self, settings: &PlayerSettings) {
        // Only the headless original knows the MIDI of the system, which does not work there.
        // The others need libraries or files that neither platform has.
        if settings.ui == Ui::Libretro {
            let on = settings.audio.native_midi;
            let help = "Play MIDI through the operating system ";
            let option = self.toggle("Native MIDI", help, Setting::NativeMidi, on);
            option.text.push_str(" [Not working]");
            option.color = system_color::KNOCKOUT;
        }
        let help = "Play MIDI using the built-in MIDI synthesizer";
        let option = self.item("FmMidi [In use]", help, "[Always ON]", Action::Nothing);
        option.action = None;
        let help = "The first active and working option is used for MIDI";
        let option = self.item("> Information <", help, "", Action::Nothing);
        "Changes take effect when a new MIDI file is played".clone_into(&mut option.help2);
    }

    fn engine(&mut self, game: &mut Game) {
        let (width, height) = (game.env.screen_width, game.env.screen_height);
        let settings = &mut game.player_settings;
        // Neither platform can choose fonts, and from now on the file has none
        settings.hides_fonts = true;

        let texts = [
            ("None", "Do not show any additional logos"),
            ("Custom", "Show custom logos bundled with the game"),
            (
                "All",
                "Show all logos, including the original from RPG Maker",
            ),
        ];
        let about = ("Startup Logos", "Logos that are displayed on startup");
        let logos: StartupLogos = settings.startup_logos;
        self.choice(about, Setting::StartupLogos, logos, &texts, |_| true);
        self.toggle(
            "Save settings on exit",
            "Automatically save the settings on exit",
            Setting::SettingsAutosave,
            settings.settings_autosave,
        );
        self.toggle(
            "Show settings on title screen",
            "Display settings menu item on the title screen",
            Setting::SettingsInTitle,
            settings.settings_in_title,
        );
        self.toggle(
            "Show settings in menu",
            "Display settings menu item on the menu screen",
            Setting::SettingsInMenu,
            settings.settings_in_menu,
        );
        let texts = [
            ("Never", "Never show language menu on start"),
            (
                "First Start",
                "Show on first start (when no save files are found)",
            ),
            (
                "Always",
                "Always show language menu prior to the title screen",
            ),
        ];
        let about = (
            "Startup Language Menu",
            "Show language menu before booting up a game",
        );
        let when: LanguageAtStart = settings.language_at_start;
        self.choice(about, Setting::LanguageAtStart, when, &texts, |_| true);
        self.toggle(
            "Show language menu on title screen",
            "Display language menu item on the title screen",
            Setting::LanguageInTitle,
            settings.language_in_title,
        );
        self.toggle(
            "Logging",
            "Write diagnostic messages into a logfile",
            Setting::Logging,
            settings.log_enabled,
        );
        let about = (
            "Screenshot scaling factor",
            "Scale screenshots by the given factor",
        );
        let scale = settings.screenshot_scale;
        let option = self.range(about, Setting::ScreenshotScale, scale, (1, 24));
        option.help2 = format!("Screenshot size: {}x{}", width * scale, height * scale);

        let has_time = settings.screenshot_timestamp;
        let option = self.toggle(
            "Screenshot timestamp",
            "Add the current date and time to the file name",
            Setting::ScreenshotTimestamp,
            has_time,
        );
        option.help2 = sample_name("screenshot", has_time);
        let automatic = settings.automatic_screenshots;
        let option = self.toggle(
            "Automatic screenshots",
            "Periodically take screenshots",
            Setting::AutomaticScreenshots,
            automatic,
        );
        if automatic {
            option.help2 = sample_name("auto", has_time);
        }
        let about = (
            "Screenshot interval",
            "The interval between automatic screenshots (seconds)",
        );
        let seconds = settings.automatic_screenshots_interval;
        let option = self.range(about, Setting::ScreenshotInterval, seconds, (1, 999_999));
        if !automatic {
            option.action = None;
        }
    }

    fn license(&mut self, ui: Ui) {
        let help = "The engine you are using :)";
        let about = Action::Push(Mode::About, -1);
        self.item("EasyRPG Player", help, "GPLv3+", about);
        let is_app = ui == Ui::Android;
        let mut list: Vec<(&str, &str, &str)> = vec![(
            "liblcf",
            "Handles RPG Maker 2000/2003 and EasyRPG projects",
            "MIT",
        )];
        if is_app {
            // What this program is made of
            list.extend([
                (
                    "SDL3",
                    "Abstraction layer for graphic, audio, input and more",
                    "zlib",
                ),
                (
                    "delharc",
                    "For parsing LHA (.lzh) archives",
                    "MIT/Apache-2.0",
                ),
                ("encoding_rs", "Text in legacy encodings", "Apache-2.0/MIT"),
                (
                    "flate2",
                    "Implements deflate used in ZIP archives and PNG images",
                    "MIT/Apache-2.0",
                ),
                (
                    "unicode-normalization",
                    "Composes Unicode characters",
                    "MIT/Apache-2.0",
                ),
            ]);
        } else {
            list.extend([
                ("libpng", "For reading and writing PNG image files", "zlib"),
                (
                    "zlib",
                    "Implements deflate used in ZIP archives and PNG images",
                    "zlib",
                ),
                ("Pixman", "Pixel-manipulation library", "MIT"),
                ("fmtlib", "Text formatting library", "MIT"),
                ("expat", "XML parser", "MIT"),
                ("ICU", "Unicode library", "ICU"),
                (
                    "FmMidi",
                    "MIDI file parser and Yamaha YM2608 FM synthesizer",
                    "BSD",
                ),
                ("dr_wav", "Decodes sampled audio data (WAV)", "MIT-0"),
                ("lhasa", "For parsing LHA (.lzh) archives", "ISC"),
                ("nlohmann_json", "Processing of JSON files", "MIT"),
            ]);
        }
        list.extend([
            ("Baekmuk", "Korean font family", "Baekmuk"),
            ("Shinonome", "Japanese font family", "Public Domain"),
            ("ttyp0", "ttyp0 font family", "ttyp0"),
            ("WenQuanYi", "WenQuanYi font family (CJK)", "GPLv2+ with FE"),
        ]);
        for (name, help, license) in list {
            self.item(name, help, license, Action::Nothing);
        }
    }

    fn input(&mut self, settings: &PlayerSettings) {
        let input = &settings.input;
        let action = Action::Push(Mode::ButtonCategory, -1);
        let help = "Change the keybindings";
        self.item("Key/Button mapping", help, "", action);
        self.toggle(
            "Gamepad: Swap AB and XY",
            "Swap A and B with X and Y",
            Setting::SwapAbAndXy,
            input.swap_ab_and_xy,
        );
        self.toggle(
            "Gamepad: Swap Analog Sticks",
            "Swap left and right stick",
            Setting::SwapAnalog,
            input.swap_analog,
        );
        self.toggle(
            "Gamepad: Swap D-Pad with buttons",
            "Swap D-Pad with ABXY-Buttons",
            Setting::SwapDpad,
            input.swap_dpad_with_buttons,
        );
        let about = ("Fast Forward A: Speed", "Set fast forward A speed");
        self.range(about, Setting::SpeedA, input.speed_a, (2, 100));
        let about = ("Fast Forward B: Speed", "Set fast forward B speed");
        self.range(about, Setting::SpeedB, input.speed_b, (2, 100));
    }

    fn button_category(&mut self) {
        let groups = [
            (Mode::ButtonsGame, "Game", "Buttons used by games"),
            (
                Mode::ButtonsEngine,
                "Engine",
                "Buttons to access engine features",
            ),
            (
                Mode::ButtonsDeveloper,
                "Developer",
                "Buttons useful for developers",
            ),
        ];
        for (mode, name, help) in groups {
            self.item(name, help, "", Action::Push(mode, -1));
        }
    }

    /// The buttons of a group with as many of their keys as fit.
    fn button_list(&mut self, game: &Game, group: Mode, width: i32) {
        use Button as B;
        let buttons: &[Button] = match group {
            Mode::ButtonsGame => &[
                B::Up,
                B::Down,
                B::Left,
                B::Right,
                B::Decision,
                B::Cancel,
                B::Shift,
                B::N0,
                B::N1,
                B::N2,
                B::N3,
                B::N4,
                B::N5,
                B::N6,
                B::N7,
                B::N8,
                B::N9,
                B::Plus,
                B::Minus,
                B::Multiply,
                B::Divide,
                B::Period,
                B::MouseLeft,
                B::MouseMiddle,
                B::MouseRight,
                B::ScrollUp,
                B::ScrollDown,
            ],
            Mode::ButtonsEngine => &[
                B::SettingsMenu,
                B::ToggleFps,
                B::ToggleFullscreen,
                B::ToggleZoom,
                B::TakeScreenshot,
                B::Reset,
                B::FastForwardA,
                B::FastForwardB,
                B::PageUp,
                B::PageDown,
            ],
            _ => &[
                B::DebugMenu,
                B::DebugThrough,
                B::DebugSave,
                B::DebugAbortEvent,
                B::DebugMessageFastForward,
                B::ShowLog,
            ],
        };
        let settings = &game.player_settings;
        let font = Font::current(&game.env, &game.system.data);
        let text_width = |text: &str| text_draw::size(&font, text).width;
        for &button in buttons {
            let name = button_title(button);
            let name_width = text_width(&name);
            let mut value = String::new();
            let mut value_width = 0;
            for key in settings.input.mapping.keys(button) {
                let key = key.label(settings.ui);
                let key_width = text_width(&format!("{key},"));
                if value.is_empty() {
                    value = key.to_owned();
                } else if name_width + value_width + key_width + 24 > width {
                    value.push_str(",\u{2026}");
                    break;
                } else {
                    value = format!("{value},{key}");
                }
                value_width += key_width;
            }
            let speed = |speed| format!("Run the game at x{speed} speed");
            let help = match button {
                B::FastForwardA => speed(settings.input.speed_a),
                B::FastForwardB => speed(settings.input.speed_b),
                _ => BUTTON_HELP[button as usize].to_owned(),
            };
            let action = Action::Push(Mode::ButtonOption, button as i32);
            self.item(&name, &help, &value, action);
        }
    }
}

/// The name of a button for the list: only the first letter of each word is a capital.
fn button_title(button: Button) -> String {
    let mut is_first = true;
    let letter = |letter: char| {
        if letter == '_' {
            is_first = true;
            return ' ';
        }
        if !letter.is_ascii_uppercase() {
            return letter;
        }
        match std::mem::replace(&mut is_first, false) {
            true => letter,
            false => letter.to_ascii_lowercase(),
        }
    };
    Button::NAMES[button as usize].chars().map(letter).collect()
}

/// `kInputButtonHelp`, in the order of the buttons
const BUTTON_HELP: [&str; crate::engine::input::BUTTON_COUNT] = [
    "Up Direction",
    "Down Direction",
    "Left Direction",
    "Right Direction",
    "Decision (Enter) Key",
    "Cancel (ESC) Key",
    "Shift Key",
    "Number 0",
    "Number 1",
    "Number 2",
    "Number 3",
    "Number 4",
    "Number 5",
    "Number 6",
    "Number 7",
    "Number 8",
    "Number 9",
    "Plus Key",
    "Minus Key",
    "Multiply Key",
    "Divide Key",
    "Period Key",
    "(Test Play) Open the debug menu",
    "(Test Play) Walk through walls",
    "(Test Play) Open the save menu",
    "(Test Play) Aborts current active event",
    "(Test Play) Fast forward through messages",
    "Open this settings menu",
    "Toggle the FPS display",
    "Take a screenshot",
    "Show the console log on the screen",
    "Reset to the title screen",
    "Move up one page in menus",
    "Move down one page in menus",
    "Left mouse key",
    "Right mouse key",
    "Middle mouse key",
    "Scroll up key",
    "Scroll down key",
    "Run the game at x{} speed",
    "Run the game at x{} speed",
    "Toggle Fullscreen mode",
    "Toggle Window Zoom level",
];

/// The name that a screenshot of now would have (`GetScreenshotName`), with the time in UTC.
fn sample_name(prefix: &str, has_time: bool) -> String {
    if !has_time {
        return format!("Sample name: {prefix}_0.png");
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let seconds = now.map_or(0, |time| time.as_secs());
    format!("Sample name: {prefix}_{}.png", date_and_time(seconds))
}

/// `%Y%m%d_%H%M%S`
fn date_and_time(seconds: u64) -> String {
    let (days, second) = (seconds / 86400, seconds % 86400);
    // From days since 1970 to the calendar, in eras of 400 years that begin in March
    let days = days + 719_468;
    let (era, day_of_era) = (days / 146_097, days % 146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = match month_from_march {
        0..=9 => month_from_march + 3,
        _ => month_from_march - 9,
    };
    let year = era * 400 + year_of_era + u64::from(month <= 2);
    let (hour, minute, second) = (second / 3600, second / 60 % 60, second % 60);
    format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_buttons() {
        assert_eq!(button_title(Button::N0), "N0");
        let button = Button::DebugMessageFastForward;
        assert_eq!(button_title(button), "Debug Message Fast Forward");
    }

    #[test]
    fn times_in_names() {
        assert_eq!(date_and_time(0), "19700101_000000");
        assert_eq!(date_and_time(951_827_696), "20000229_123456");
    }
}
