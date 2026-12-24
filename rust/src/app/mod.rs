//! The program around the engine: `src/player.cpp` with its main loop in real time.
//!
//! Nothing here knows SDL or Android. The platform fills [`Devices`] with what the player
//! does, calls [`App::next_picture`] with the time again and again, and shows
//! [`App::picture`]. An error of the engine or in the game stays on the screen until a key is
//! pressed.

pub mod clock;
pub mod config;
pub mod devices;
mod fps_overlay;
pub mod keys;
pub mod layout;
pub mod log;
pub mod panic;
#[cfg(test)]
mod tests;

use std::time::{Duration, SystemTime};

use crate::engine::font::Font;
use crate::engine::game::Game;
use crate::engine::input::Button;
use crate::engine::input_source::LogSource;
use crate::engine::output::{self, Level};
use crate::engine::program::{self, Frame, StartOptions};
use crate::engine::{text_draw, view};
use crate::files::View;
use crate::gfx::bitmap::Bitmap;
use crate::gfx::color::Color;
use crate::setup::{self, Folders, command_line};
use crate::text::Encoding;

use clock::Clock;
use config::{Config, Resolution};
use devices::Devices;
use fps_overlay::FpsOverlay;

/// Path of a game that is packed into the app
const ASSET: &str = "apk://";

/// Size of the picture for games that do not set it themselves
const WIDTH: i32 = 320;
const HEIGHT: i32 = 240;

/// Reads a file that is packed into the app, by its path there.
pub type ReadAsset = fn(&str) -> Option<Vec<u8>>;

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
    /// The platform reads the settings of the picture here; they can change.
    pub config: Config,
    pub devices: Devices,
    args: Vec<String>,
    read_asset: ReadAsset,
    stage: Stage,
    clock: Clock,
    /// The next picture does not make up for the time before it.
    resets_clock: bool,
    opens_settings: bool,
    fps_overlay: FpsOverlay,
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
    pub fn new(args: Vec<String>, read_asset: ReadAsset) -> Self {
        Self {
            config: Config::load(&args),
            devices: Devices::default(),
            args,
            read_asset,
            stage: Stage::New,
            clock: Clock::new(Duration::ZERO),
            resets_clock: true,
            opens_settings: false,
            fps_overlay: FpsOverlay::default(),
            picture: new_picture(WIDTH, HEIGHT).expect("it is small"),
        }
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
            (Request::ToggleFps, _) => self.toggle_fps(),
            (Request::OpenSettings, _) => self.opens_settings = true,
        }
    }

    /// `Player::Resume`, when the program was in the background: the time since then does not
    /// count, and all keys are up.
    pub fn resume(&mut self) {
        self.devices.keys = Default::default();
        if let Stage::Playing(game) = &mut self.stage {
            game.input.reset();
        }
        self.resets_clock = true;
    }

    fn buttons(&self, now: Duration) -> Vec<Button> {
        let config = &self.config.input;
        config.mapping.buttons(&self.devices.pressed(now, config))
    }

    fn toggle_fps(&mut self) {
        self.config.video.show_fps ^= true;
    }

    fn play(&mut self, now: Duration) -> Result<bool, String> {
        if let Stage::New = self.stage {
            let game = load(&self.args, &self.config, self.read_asset);
            let game = game.inspect_err(|error| {
                output::log(Level::Error, format_args!("{error}"));
            })?;
            self.stage = Stage::Playing(Box::new(game));
        }
        if std::mem::take(&mut self.resets_clock) {
            self.clock.reset(now);
        }
        self.clock.next_picture(now);
        self.fps_overlay.update(&self.clock);

        let held = self.buttons(now);
        self.update_input();
        let mut frames = 0;
        while !self.resets_clock && self.clock.next_step() {
            if frames > 0 {
                self.update_input();
            }
            frames += 1;
            let mut held = held.clone();
            if std::mem::take(&mut self.opens_settings) {
                held.push(Button::SettingsMenu);
            }
            if !self.play_frame(held)? {
                return Ok(false);
            }
        }
        let Stage::Playing(game) = &mut self.stage else {
            return Ok(false);
        };
        if frames == 0 {
            // The original draws the same picture again
            game.input.held = held;
            game.input.update_system();
            return Ok(true);
        }

        view::draw(game);
        if let Some(screen) = game.view.screen() {
            self.picture = screen.clone();
        }
        let font = Font::new(game.env.encoding, false);
        let (shows_fps, speed) = (self.config.video.show_fps, self.clock.speed());
        self.fps_overlay
            .draw(&mut self.picture, &font, shows_fps, speed);
        Ok(true)
    }

    /// `UpdateInput`: the buttons that are for the program and not for the game
    fn update_input(&mut self) {
        let Stage::Playing(game) = &self.stage else {
            return;
        };
        let input = &game.input;
        let speed = match input {
            _ if input.is_pressed(Button::FastForwardB) => self.config.input.speed_b,
            _ if input.is_pressed(Button::FastForwardA) => self.config.input.speed_a,
            _ => 1,
        };
        self.clock.set_speed(speed);
        if input.is_triggered(Button::ToggleFps) {
            self.toggle_fps();
        }
    }

    /// One frame of the game, without drawing it. False if it was the last one.
    fn play_frame(&mut self, held: Vec<Button>) -> Result<bool, String> {
        let Stage::Playing(game) = &mut self.stage else {
            return Ok(false);
        };
        game.input.held = held;
        let scene = game.scenes.shown;
        match program::next_frame(game) {
            Frame::Error => return Err(game.report.error.take().unwrap_or_default()),
            Frame::Over => return Ok(false),
            Frame::Done | Frame::MissingScene => {}
        }
        if game.input.is_triggered(Button::ToggleFullscreen) {
            self.config.video.fullscreen ^= true;
        }
        // It has loaded its images. The original only does this for a new map scene
        self.resets_clock |= game.scenes.shown != scene;
        Ok(true)
    }

    /// `Output::ErrorStr`: a text over the last picture
    fn fail(&mut self, error: &str) {
        let encoding = match &self.stage {
            Stage::Playing(game) => game.env.encoding,
            _ => Encoding::BYTES,
        };
        self.stage = Stage::Failed;
        // Only what is pressed from now on counts
        self.devices = Devices::default();
        if self.picture.width() < WIDTH || self.picture.height() < HEIGHT {
            self.picture = new_picture(WIDTH, HEIGHT).expect("it is small");
        }
        let picture = &mut self.picture;
        picture.fill_rect(&picture.rect(), Color::new(255, 0, 0, 128));
        let font = Font::new(encoding, false);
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
        width += font.width(character.into());
        width > limit
    });
    // At least one character, so that it goes on
    end.map(|(index, character)| index.max(character.len_utf8()))
}

/// `Player::Init` and the first update of the logo in the original: from the command line to
/// a game that is ready to play.
fn load(args: &[String], config: &Config, read_asset: ReadAsset) -> Result<Game, String> {
    let mut command_line = command_line::parse(args);
    let folders = match &command_line.project_path {
        Some(path) if path.starts_with(ASSET) => {
            let asset = path[ASSET.len()..].to_owned();
            let bytes = read_asset(&asset).ok_or(format!("{path} was not found."))?;
            let game = View::zip(path, bytes);
            let game = game.ok_or(format!("{path} is no ZIP archive."))?;
            command_line.project_path = None;
            Folders {
                game,
                ..Folders::open(&command_line)?
            }
        }
        _ => Folders::open(&command_line)?,
    };
    let replay = match &command_line.replay_input {
        None => None,
        Some(path) => {
            let log = std::fs::read(path);
            let log = log.map_err(|_| format!("Error reading input logfile {path}"))?;
            Some(LogSource::new(log)?)
        }
    };

    let mut setup = setup::load(folders, &command_line)?;
    let env = &mut setup.env;
    let resolution = config.video.resolution;
    if resolution != Resolution::Original
        && (env.screen_width, env.screen_height) == (WIDTH, HEIGHT)
    {
        env.screen_width = resolution.width();
        env.config.fake_resolution = true;
    }
    let seed = command_line.seed.unwrap_or_else(|| {
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        time.map_or(1, |time| time.as_secs() as i32)
    });
    let options = StartOptions {
        skip_missing_scenes: true,
        ..command_line.start
    };
    let mut game = program::start(setup, options, seed);
    game.input.source = replay;
    Ok(game)
}
