//! The program around the engine: `src/player.cpp` with its main loop in real time.
//!
//! Nothing here knows SDL or Android. The platform fills [`Devices`] with what the player
//! does, calls [`App::next_picture`] with the time again and again, and shows
//! [`App::picture`]. An error of the engine or in the game stays on the screen until a key is
//! pressed.

pub mod clock;
pub mod devices;
pub(crate) mod fps_overlay;
pub mod layout;
pub mod log;
pub mod panic;
#[cfg(test)]
mod tests;

/// The keys that [`Devices`] has
pub use crate::engine::keys;

use std::time::{Duration, SystemTime};

use crate::engine::config_file;
use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::input_source::LogSource;
use crate::engine::keys::KeySet;
use crate::engine::output::{self, Level};
use crate::engine::player_settings::{PlayerSettings, Ui};
use crate::engine::program::{self, Frame};
use crate::engine::{screenshot, text_draw, view};
use crate::files::{Storages, Stream, View};
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::setup::{self, Folders, command_line};
use crate::sound::speaker::Speaker;

use clock::Clock;
use devices::Devices;
use fps_overlay::FpsOverlay;

/// Path of a game that is packed into the app
const ASSET: &str = "apk://";

/// Size of the picture for games that do not set it themselves
const WIDTH: i32 = 320;
const HEIGHT: i32 = 240;

/// Opens a file that is packed into the app, by its path there.
pub type OpenAsset = fn(&str) -> Option<Stream>;

/// What the player wants from the platform and not from a key
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Leaves the game at once.
    End,
    /// Back to the title
    Reset,
    ToggleFps,
    OpenSettings,
}

pub struct App {
    /// Until there is a game, which has them then; see [`App::settings`]
    settings: PlayerSettings,
    /// `--log-file`, see [`App::log_file`]
    log_file: Option<String>,
    pub devices: Devices,
    /// Where the platform has files. It can add places to the disk.
    pub storages: Storages,
    /// For [`Folders::rtp`]
    pub rtp_folder: Option<String>,
    /// Without one the game is silent. The platform plays it in a thread of its own.
    pub speaker: Option<Speaker>,
    args: Vec<String>,
    open_asset: OpenAsset,
    stage: Stage,
    clock: Clock,
    /// The next picture does not make up for the time before it.
    resets_clock: bool,
    /// The game went on since the last picture was drawn. Usually that is drawn at once.
    is_picture_old: bool,
    opens_settings: bool,
    fps_overlay: FpsOverlay,
    /// Of the automatic ones
    last_screenshot: Duration,
    picture: Bitmap,
}

enum Stage {
    /// The game is loaded for the first picture.
    New,
    Playing(Box<Game>),
    /// The text of an error is on the screen.
    Failed,
    Ended,
}

impl App {
    /// `args` are those of the program without its own name.
    pub fn new(args: Vec<String>, open_asset: OpenAsset) -> Self {
        let loaded = config_file::load(Ui::Android, &args, &Storages::default());
        let mut settings = loaded.settings;
        settings.has_audio = !args
            .iter()
            .any(|arg| arg == "--no-audio" || arg == "--disable-audio");
        Self {
            settings,
            log_file: loaded.log_file,
            devices: Devices::default(),
            storages: Storages::default(),
            rtp_folder: None,
            speaker: None,
            args,
            open_asset,
            stage: Stage::New,
            clock: Clock::new(Duration::ZERO),
            resets_clock: true,
            is_picture_old: false,
            opens_settings: false,
            fps_overlay: FpsOverlay::default(),
            last_screenshot: Duration::ZERO,
            picture: new_picture(WIDTH, HEIGHT).expect("it is small"),
        }
    }

    /// The settings of the player as they are now. The platform reads how to show the
    /// picture here.
    pub fn settings(&self) -> &PlayerSettings {
        match &self.stage {
            Stage::Playing(game) => &game.player_settings,
            _ => &self.settings,
        }
    }

    pub fn settings_mut(&mut self) -> &mut PlayerSettings {
        match &mut self.stage {
            Stage::Playing(game) => &mut game.player_settings,
            _ => &mut self.settings,
        }
    }

    /// The file for the messages of the engine, `None` while the settings want no log. That
    /// can change at any time.
    pub fn log_file(&self) -> Option<&str> {
        let file = self.log_file.as_deref();
        file.filter(|_| self.settings().log_enabled)
    }

    /// The last picture. Its size can change, and its alpha channel means nothing.
    pub fn picture(&self) -> &Bitmap {
        &self.picture
    }

    /// `Player::MainLoop`: plays the frames of the game that are due and draws once. `now` is
    /// the time since any fixed moment. False if the program ends.
    pub fn next_picture(&mut self, now: Duration) -> bool {
        match self.stage {
            Stage::Ended => return false,
            Stage::Failed => return self.buttons(now).is_empty(),
            Stage::New | Stage::Playing(_) => {}
        }
        match panic::catch(|| self.play(now)) {
            Ok(is_running) => is_running,
            Err(error) => {
                self.fail(&error);
                true
            }
        }
    }

    pub fn request(&mut self, request: Request) {
        match (request, &mut self.stage) {
            (Request::End, Stage::Playing(game)) => game.exit_flag = true,
            (Request::End, _) => self.stage = Stage::Ended,
            (Request::Reset, Stage::Playing(game)) => game.reset_flag = true,
            (Request::Reset, _) => {}
            (Request::ToggleFps, _) => self.settings_mut().video.toggle_fps(),
            (Request::OpenSettings, _) => self.opens_settings = true,
        }
    }

    /// `Player::Pause`: the music waits until [`App::resume`]. The platform stops asking for
    /// pictures itself.
    pub fn pause(&self) {
        if let Stage::Playing(game) = &self.stage {
            game.audio.pause_music(true);
        }
    }

    /// `Player::Resume`, when the program was in the background: the time since then does not
    /// count, and everything is up. The original only forgets the keys: a stick or a finger
    /// that was let go meanwhile counts for ever.
    pub fn resume(&mut self) {
        self.devices.let_go();
        if let Stage::Playing(game) = &mut self.stage {
            game.input.reset();
            game.audio.pause_music(false);
        }
        self.resets_clock = true;
    }

    fn buttons(&self, now: Duration) -> Vec<Button> {
        let input = &self.settings().input;
        input.mapping.buttons(&self.devices.pressed(now, input))
    }

    /// Those that the game sees. A patch can take keys away.
    fn buttons_of(&self, pressed: &KeySet) -> Vec<Button> {
        let masked = match &self.stage {
            Stage::Playing(game) => game.ineluki.without_masked(pressed),
            _ => None,
        };
        let mapping = &self.settings().input.mapping;
        mapping.buttons(masked.as_ref().unwrap_or(pressed))
    }

    fn play(&mut self, now: Duration) -> Result<bool, String> {
        if let Stage::New = self.stage {
            let game = self.load();
            let game = game.inspect_err(|error| {
                output::log(Level::Error, format_args!("{error}"));
            })?;
            self.stage = Stage::Playing(Box::new(game));
            self.last_screenshot = now;
        }
        if std::mem::take(&mut self.resets_clock) {
            self.clock.reset(now);
        }
        self.clock.next_picture(now);
        self.fps_overlay.update(&self.clock);

        let pressed = self.devices.pressed(now, &self.settings().input);
        self.update_speed();
        let mut frames = 0;
        while !self.resets_clock && self.clock.next_step() {
            if frames > 0 {
                self.update_speed();
            }
            frames += 1;
            // A setting that binds keys sees a new mapping at once
            let mut held = self.buttons_of(&pressed);
            if std::mem::take(&mut self.opens_settings) {
                held.push(Button::SettingsMenu);
            }
            if !self.play_frame(held, &pressed)? {
                return Ok(false);
            }
        }
        let held = self.buttons_of(&pressed);
        if frames == 0 {
            self.take_screenshot();
        }
        let Stage::Playing(game) = &mut self.stage else {
            return Ok(false);
        };
        if frames == 0 {
            // The original draws the same picture again
            program::update_input(game);
            game.input.held = held;
            game.input.update_system();
        }
        self.is_picture_old |= frames > 0;
        // Also asked if nothing is new: the original counts every picture of the display
        let is_wanted = game.system.options.draws_picture();
        if !self.is_picture_old || !is_wanted {
            return Ok(true);
        }

        self.is_picture_old = false;
        view::draw(game);
        self.fps_overlay.draw(game, self.clock.speed());
        if let Some(screen) = game.view.screen() {
            self.picture = screen.clone();
        }

        let settings = &game.player_settings;
        let interval = settings.automatic_screenshots_interval.max(1) as u64;
        let is_due = now.saturating_sub(self.last_screenshot) >= Duration::from_secs(interval);
        if settings.automatic_screenshots && is_due {
            self.last_screenshot = now;
            screenshot::take(game, &self.picture, true);
        }
        Ok(true)
    }

    /// For the key, before a frame: the picture before it is still on the screen.
    fn take_screenshot(&self) {
        if let Stage::Playing(game) = &self.stage
            && game.input.is_triggered(Button::TakeScreenshot)
        {
            screenshot::take(game, &self.picture, false);
        }
    }

    /// `Player::Init` and the first update of the logo in the original: from the command line
    /// to a game that is ready to play.
    fn load(&self) -> Result<Game, String> {
        let command_line = command_line::parse(&self.args);
        let mut game = None;
        if let Some(path) = &command_line.project_path
            && let Some(name) = path.strip_prefix(ASSET)
        {
            let file = (self.open_asset)(name).ok_or(format!("{path} was not found."))?;
            let zip = View::zip(path, file);
            game = Some(zip.ok_or(format!("{path} is no ZIP archive."))?);
        }
        let mut folders = Folders::open(&command_line, game, &self.storages)?;
        let rtp_folder = self.rtp_folder.as_ref();
        folders.rtp = rtp_folder.and_then(|folder| self.storages.enter(folder));
        let replay = command_line.replay_input.as_deref();
        let replay = replay.map(LogSource::open).transpose()?;

        let setup = setup::load(folders, &command_line)?;
        let seed = command_line.seed.unwrap_or_else(|| {
            let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            time.map_or(1, |time| time.as_secs() as i32)
        });
        let mut game = program::start(setup, command_line.start, seed);
        game.input.source = replay;
        game.player_settings = self.settings.clone();
        game.audio.soundfonts.storages = self.storages.clone();
        if let Some(speaker) = &self.speaker {
            (game.audio).connect(speaker.clone(), &game.player_settings.audio);
        }
        Ok(game)
    }

    /// The fast forward keys of `UpdateInput`
    fn update_speed(&mut self) {
        let Stage::Playing(game) = &self.stage else {
            return;
        };
        let speed = game.player_settings.input.speed(&game.input);
        self.clock.set_speed(speed as u32);
    }

    /// One frame of the game, without drawing it. False if it was the last one.
    fn play_frame(&mut self, held: Vec<Button>, keys: &KeySet) -> Result<bool, String> {
        self.take_screenshot();
        let Stage::Playing(game) = &mut self.stage else {
            return Ok(false);
        };
        game.input.held = held;
        game.input.keys.clone_from(keys);
        game.input.mouse = self.devices.mouse;
        let scene = game.scenes.shown;
        match program::next_frame(game) {
            Frame::Error => return Err(game.report.error.take().unwrap_or_default()),
            Frame::Over => return Ok(false),
            Frame::Done => {}
        }
        let target_fps = game.system.options.target_fps;
        self.clock.set_target_fps(target_fps.unsigned_abs());
        // It has loaded its images. The original only does this for a new map scene or a saved game
        self.resets_clock |= std::mem::take(&mut game.resets_clock) || game.scenes.shown != scene;
        Ok(true)
    }

    /// `Output::ErrorStr`: a text over the last picture
    fn fail(&mut self, error: &str) {
        let font = match &self.stage {
            Stage::Playing(game) => Font::built_in(&game.env, &game.system.data),
            _ => Font::new(None, false),
        };
        self.settings = self.settings().clone();
        self.stage = Stage::Failed;
        if let Some(speaker) = &self.speaker {
            speaker.mixer().clear();
        }
        // Only what is pressed from now on counts
        self.devices.let_go();
        if self.picture.width() < WIDTH || self.picture.height() < HEIGHT {
            self.picture = new_picture(WIDTH, HEIGHT).expect("it is small");
        }
        let picture = &mut self.picture;
        picture.fill_rect(&picture.rect(), Color::new(255, 0, 0, 128));
        let text = format!(
            "Error:\n{error}\n\nThe player will close now.\n\
             Press a key or touch the screen to exit..."
        );
        let text = wrap(&font, &text, picture.width() - 20);
        let black = Color::new(0, 0, 0, 255);
        let white = Color::new(255, 255, 255, 255);
        text_draw::draw_color(picture, 11, 11, &font, black, &text);
        text_draw::draw_color(picture, 10, 10, &font, white, &text);
    }
}

fn new_picture(width: i32, height: i32) -> Option<Bitmap> {
    Bitmap::with_color(width, height, Color::new(0, 0, 0, 255))
}

/// Adds line breaks so that no line is wider than `limit` pixels, at spaces if there are any.
fn wrap(font: &Font, text: &str, limit: i32) -> String {
    let mut result = String::new();
    for line in text.split_inclusive('\n') {
        let mut rest = line;
        while let Some(end) = too_long(font, rest, limit) {
            let space = rest[..end].rfind(' ').filter(|&space| space > 0);
            let (part, after) = rest.split_at(space.unwrap_or(end));
            result += part;
            result.push('\n');
            rest = after.trim_start_matches(' ');
        }
        result += rest;
    }
    result
}

/// Where the first character is that has no place any more
fn too_long(font: &Font, line: &str, limit: i32) -> Option<usize> {
    let mut width = 0;
    let mut characters = line.trim_end().char_indices();
    let end = characters.find(|&(_, character)| {
        let mut bytes = [0; 4];
        width += text_draw::size(font, character.encode_utf8(&mut bytes)).width;
        width > limit
    });
    // At least one character, so that it goes on
    end.map(|(index, character)| index.max(character.len_utf8()))
}
