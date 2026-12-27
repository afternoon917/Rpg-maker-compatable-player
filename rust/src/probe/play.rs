//! `headless play`: runs a game without a screen and writes what every frame left behind.
//! The same options and output as `reference/host/play.cpp`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{Failure, Outcome, fnv1a};
use crate::app::clock::Clock;
use crate::app::fps_overlay::FpsOverlay;
use crate::engine::config_file;
use crate::engine::env::FPS;
use crate::engine::game::Game;
use crate::engine::input_source::LogSource;
use crate::engine::keys::{Key, KeySet};
use crate::engine::output::{self, Level};
use crate::engine::player_settings::Ui;
use crate::engine::program::{self, Frame};
use crate::engine::save;
use crate::engine::scene::SceneKind;
use crate::engine::view;
use crate::files::Storages;
use crate::gfx::bitmap::Bitmap;
use crate::setup::{self, Folders, GameSetup, command_line};
use crate::sound::speaker::Speaker;

/// `time()` is always 2020-01-01 in the driver of the original. It is also the seed if none is
/// given.
pub const FIXED_TIME: i32 = 1_577_836_800;

/// The time that passes in each frame there
const FRAME_TIME: Duration = Duration::from_micros(16666);

/// As on Android
const SOUND_RATE: u32 = 44100;

/// Options of the driver itself. All others belong to the player.
#[derive(Debug, PartialEq)]
pub struct Options {
    pub trace: PathBuf,
    pub layers: Layers,
    pub max_frames: i32,
    /// Frames whose state is written as `<trace>.<frame>.xml` and whose picture as
    /// `<trace>.<frame>.ppm`
    pub dump_frames: BTreeSet<i32>,
    /// Frames after which the saved game 1 is written as `<trace>.<frame>.lsd`
    pub save_frames: BTreeSet<i32>,
    pub coverage: Option<PathBuf>,
    /// The time of every frame in microseconds. The original's driver writes the time of the
    /// processor instead, and there it includes the drawing.
    pub timing: Option<PathBuf>,
    pub log: Option<PathBuf>,
    /// Keys and the mouse, which a replay log does not have ([`RawInput`])
    pub keys: Option<PathBuf>,
    /// Everything that is heard: stereo samples of 16 bits
    pub sound_out: Option<PathBuf>,
    /// Frames of the sound in a second
    pub sound_rate: u32,
    pub player_args: Vec<String>,
}

/// The keys and the mouse of each frame. A line of the file is `FRAME X,Y [KEY...]`, with the names
/// of `config.ini`, and holds from this frame on until that of the next line.
#[derive(Debug, Default)]
pub(crate) struct RawInput(BTreeMap<i32, (KeySet, (i32, i32))>);

impl RawInput {
    pub(crate) fn parse(text: &str) -> Self {
        let line = |line: &str| {
            let mut words = line.split_ascii_whitespace();
            let frame = words.next()?.parse().ok()?;
            let (x, y) = words.next()?.split_once(',')?;
            let mouse = (x.parse().ok()?, y.parse().ok()?);
            let mut keys = KeySet::default();
            for key in words.filter_map(Key::by_name) {
                keys.set(key, true);
            }
            Some((frame, (keys, mouse)))
        };
        Self(text.lines().filter_map(line).collect())
    }

    /// Sets what holds in this frame.
    pub(crate) fn apply(&self, game: &mut Game, frame: i32) {
        if let Some((_, (keys, mouse))) = self.0.range(..=frame).next_back() {
            game.input.keys.clone_from(keys);
            game.input.mouse = *mouse;
        }
    }
}

/// What a line of the trace has
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layers {
    pub state: bool,
    /// Size and hash of the picture, at the end of the line
    pub pixels: bool,
    /// The hash of what the loudspeaker gets for this frame. That is silence without `--audio`.
    pub sound: bool,
    /// The hashes of the saved game only in each n-th frame
    pub state_every: i32,
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            state: true,
            pixels: false,
            sound: false,
            state_every: 1,
        }
    }
}

/// A line of the trace, without its end
#[derive(Debug, Default)]
pub struct Line {
    pub text: String,
    /// What is heard in this frame, if the layer is wanted
    pub samples: Vec<i16>,
}

/// How a run ended
#[derive(Debug, PartialEq, Eq)]
pub enum End {
    /// The game was left.
    Left,
    /// `Output::Error`
    Error(String),
    FrameLimit,
}

/// `Player::MainLoop`: the frames of the game that are due, then the picture. That is one and one,
/// unless a command of the Maniac patch has changed it. Also returns whether there is a new picture.
fn main_loop(game: &mut Game, due: &mut Duration) -> (Frame, bool) {
    *due += FRAME_TIME;
    let mut frames = 0;
    let mut kind = Frame::Done;
    // The end counts only after all of them
    while matches!(kind, Frame::Done | Frame::Over) {
        let fps = game.system.options.target_fps.max(1);
        let step = Duration::from_micros(1_000_000 / fps as u64);
        let Some(rest) = due.checked_sub(step) else {
            break;
        };
        *due = rest;
        frames += 1;
        kind = program::next_frame(game);
        if std::mem::take(&mut game.resets_clock) {
            *due = Duration::ZERO;
        }
    }
    if frames == 0 {
        program::update_input(game);
        game.input.update_system();
    }
    let is_drawn = kind != Frame::Error && game.system.options.draws_picture();
    if is_drawn {
        view::draw(game);
    }
    (kind, is_drawn)
}

/// Plays until the end or for `max_frames`. `write` gets each line of the trace, the game as it
/// is after that frame, and the time that the engine needed for the frame, without the sound and
/// the state for the trace.
///
/// The frame with an error has the line `ERROR <text>` instead of its own, and nothing comes
/// after it. The original ends its process there, so `END` is missing too.
pub fn play(
    game: &mut Game,
    max_frames: i32,
    layers: Layers,
    mut write: impl FnMut(&mut Game, i32, &Line, Duration),
) -> End {
    let mut clock = Clock::new(Duration::ZERO);
    let mut counter = FpsOverlay::since_zero();
    let mut due = Duration::ZERO;
    let mut frame = 0;
    let mut used = Duration::ZERO;
    let without_sound = |text: String| Line {
        text,
        samples: Vec::new(),
    };
    loop {
        if frame >= max_frames {
            write(game, frame, &without_sound("FRAME LIMIT".into()), used);
            write(game, frame, &without_sound(format!("END {frame}")), used);
            return End::FrameLimit;
        }
        let begin = Instant::now();
        let (kind, is_drawn) = main_loop(game, &mut due);
        used = begin.elapsed();
        match kind {
            Frame::Error => {
                let error = game.report.error.clone().unwrap_or_default();
                write(game, frame, &without_sound(format!("ERROR {error}")), used);
                return End::Error(error);
            }
            Frame::Over => {
                write(game, frame, &without_sound(format!("END {frame}")), used);
                return End::Left;
            }
            Frame::Done => {}
        }
        frame += 1;
        // The window of the headless original is always the whole screen
        clock.next_picture(FRAME_TIME * frame as u32);
        counter.update(&clock);
        if is_drawn {
            counter.draw(game, 1);
        }
        let line = line(game, frame, layers);
        write(game, frame, &line, used);
    }
}

/// The line of a frame
fn line(game: &Game, frame: i32, layers: Layers) -> Line {
    let mut line = format!("F {frame}");
    let mut samples = Vec::new();
    if layers.state {
        line += &save::trace_state(game, frame % layers.state_every == 0);
    }
    if layers.pixels
        && let Some(screen) = game.view.screen()
    {
        let (width, height) = (screen.width(), screen.height());
        let hash = hash_of_pixels(screen);
        line += &format!(" px={width}x{height}:{hash:x}");
    }
    if layers.sound {
        let speaker = game.audio.speaker();
        let rate = speaker.map_or(SOUND_RATE, Speaker::rate);
        samples = vec![0; (rate / FPS as u32) as usize * 2];
        if let Some(speaker) = speaker {
            speaker.play(&mut samples);
        }
        let bytes: Vec<_> = samples.iter().flat_map(|one| one.to_le_bytes()).collect();
        line += &format!(" snd={:x}", fnv1a(&bytes));
    }
    Line {
        text: line,
        samples,
    }
}

/// FNV-1a over whole pixels without their alpha
fn hash_of_pixels(screen: &Bitmap) -> u64 {
    let pixels = screen.pixels().iter();
    pixels.fold(0xCBF2_9CE4_8422_2325, |hash, pixel| {
        (hash ^ u64::from(pixel & 0xFF_FFFF)).wrapping_mul(0x100_0000_01B3)
    })
}

/// A picture as a file that other programs can show
pub fn ppm(screen: &Bitmap) -> Vec<u8> {
    let (width, height) = (screen.width(), screen.height());
    let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
    let colors = screen.pixels().iter();
    bytes.extend(colors.flat_map(|pixel| [(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8]));
    bytes
}

pub fn run(args: &[String]) -> Outcome {
    let options = parse(args)?;
    static LOG: Mutex<Option<BufWriter<File>>> = Mutex::new(None);
    if let Some(path) = &options.log {
        *LOG.lock().unwrap() = Some(create(path)?);
    }
    output::set_callback(|level, message| {
        if let Some(log) = LOG.lock().unwrap().as_mut() {
            let _ = writeln!(log, "{} {message}", level as i32);
        } else if level == Level::Error {
            eprintln!("{message}");
        }
    });
    let mut trace = create(&options.trace)?;
    let result = run_game(&options, &mut trace);
    trace.flush()?;
    if let Some(log) = LOG.lock().unwrap().as_mut() {
        log.flush()?;
    }
    match result? {
        End::Left => Ok(()),
        End::FrameLimit => Err(Failure::FrameLimit),
        End::Error(error) => Err(Failure::Refused(error)),
    }
}

fn create(path: &Path) -> std::io::Result<BufWriter<File>> {
    File::create(path).map(BufWriter::new)
}

fn run_game(options: &Options, trace: &mut impl Write) -> Result<End, Failure> {
    let mut game = match load_at_rate(&options.player_args, options.sound_rate) {
        Ok(game) => game,
        Err((first_frame, error)) => {
            if let Some(game) = first_frame {
                writeln!(trace, "{}", line(&game, 1, options.layers).text)?;
            }
            output::log(Level::Error, format_args!("{error}"));
            writeln!(trace, "ERROR {error}")?;
            return Ok(End::Error(error));
        }
    };
    if options.coverage.is_some() {
        game.report.coverage = Some(BTreeMap::new());
    }
    let mut timing = options.timing.as_deref().map(create).transpose()?;
    let mut sound_out = options.sound_out.as_deref().map(create).transpose()?;
    let raw_input = options.keys.as_deref().map(std::fs::read_to_string);
    let raw_input = RawInput::parse(&raw_input.transpose()?.unwrap_or_default());
    raw_input.apply(&mut game, 1);
    let mut written = Ok(());
    let end = play(
        &mut game,
        options.max_frames,
        options.layers,
        |game, frame, line, used| {
            let mut write = || {
                writeln!(trace, "{}", line.text)?;
                if !line.text.starts_with("F ") {
                    return Ok(());
                }
                if let Some(file) = &mut sound_out {
                    for sample in &line.samples {
                        file.write_all(&sample.to_le_bytes())?;
                    }
                }
                if let Some(timing) = &mut timing {
                    let used = used.as_secs_f64() * 1e6;
                    writeln!(timing, "{frame} {} {used:.2}", game.scenes.current().name())?;
                }
                let path = |extension: &str| {
                    let mut path = options.trace.clone().into_os_string();
                    path.push(format!(".{frame}.{extension}"));
                    path
                };
                if options.save_frames.contains(&frame)
                    && game.scenes.contains(SceneKind::Map)
                    && let Ok(bytes) = save::make_file(game, 1)
                {
                    std::fs::write(path("lsd"), bytes)?;
                }
                if options.dump_frames.contains(&frame) {
                    let xml = save::fill_save(game).to_xml(game.env.lcf_engine());
                    std::fs::write(path("xml"), xml)?;
                    if let Some(screen) = game.view.screen() {
                        std::fs::write(path("ppm"), ppm(screen))?;
                    }
                }
                Ok(())
            };
            if written.is_ok() {
                written = write();
            }
            raw_input.apply(game, frame + 1);
        },
    );
    written.map_err(|error: std::io::Error| Failure::from(error))?;
    if let (Some(path), Some(coverage)) = (&options.coverage, &game.report.coverage) {
        let mut file = create(path)?;
        for (code, count) in coverage {
            writeln!(file, "{code} {count}")?;
        }
        file.flush()?;
    }
    for file in [&mut timing, &mut sound_out].into_iter().flatten() {
        file.flush()?;
    }
    Ok(end)
}

/// `Player::Init` and `Run`. `Err` has the text of the error of the original, and what it was
/// after the frame before: the original shows its logo before it reads the game.
pub fn load(args: &[String]) -> Result<Game, (Option<Box<Game>>, String)> {
    load_at_rate(args, SOUND_RATE)
}

fn load_at_rate(args: &[String], sound_rate: u32) -> Result<Game, (Option<Box<Game>>, String)> {
    let mut command_line = command_line::parse(args);
    // The front end of the original driver switches it off
    command_line.test_play = false;
    command_line.start.fixed_time = Some(FIXED_TIME.into());
    let without_frame = |error| (None, error);
    let folders =
        Folders::open(&command_line, None, &Storages::default()).map_err(without_frame)?;
    let replay = command_line.replay_input.as_deref();
    let source = replay.map(LogSource::open).transpose();
    let source = source.map_err(without_frame)?;
    let seed = command_line.seed.unwrap_or(FIXED_TIME);
    let setup = setup::load(folders, &command_line).map_err(|error| {
        let mut game = program::start(GameSetup::empty(), command_line.start.clone(), seed);
        program::main_loop(&mut game);
        (Some(Box::new(game)), error)
    })?;
    let mut game = program::start(setup, command_line.start, seed);
    game.input.source = source;
    game.player_settings = config_file::load(Ui::Libretro, args, &Storages::default()).settings;
    // The driver of the original adds `--no-audio` without this
    game.player_settings.has_audio = args.iter().any(|arg| arg == "--audio");
    if game.player_settings.has_audio {
        let speaker = Speaker::new(sound_rate);
        game.audio.connect(speaker, &game.player_settings.audio);
        game.audio.seed = Some(FIXED_TIME as u32);
    }
    Ok(game)
}

fn parse(args: &[String]) -> Result<Options, Failure> {
    let mut trace = None;
    let mut options = Options {
        trace: PathBuf::new(),
        layers: Layers::default(),
        max_frames: 20000,
        dump_frames: BTreeSet::new(),
        save_frames: BTreeSet::new(),
        coverage: None,
        timing: None,
        log: None,
        keys: None,
        sound_out: None,
        sound_rate: SOUND_RATE,
        player_args: Vec::new(),
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let known = [
            "--trace",
            "--layers",
            "--keys",
            "--state-every",
            "--max-frames",
            "--dump-frame",
            "--save-frame",
            "--coverage",
            "--timing",
            "--log",
            "--sound-out",
            "--sound-rate",
        ];
        if !known.contains(&arg.as_str()) {
            options.player_args.push(arg.clone());
            continue;
        }
        let value = args
            .next()
            .ok_or_else(|| Failure::Usage(format!("{arg} needs a value")))?;
        let number = || {
            let number = value.parse::<i32>();
            number.map_err(|_| Failure::Usage(format!("{arg} needs a number, not {value}")))
        };
        let path = || Some(PathBuf::from(value));
        match arg.as_str() {
            "--trace" => trace = path(),
            "--coverage" => options.coverage = path(),
            "--timing" => options.timing = path(),
            "--keys" => options.keys = path(),
            "--log" => options.log = path(),
            "--sound-out" => options.sound_out = path(),
            "--sound-rate" => options.sound_rate = number()?.max(0) as u32,
            "--state-every" => options.layers.state_every = number()?.max(1),
            "--max-frames" => options.max_frames = number()?,
            "--dump-frame" => {
                options.dump_frames.insert(number()?);
            }
            "--save-frame" => {
                options.save_frames.insert(number()?);
            }
            _ => {
                options.layers.state = value.contains("state");
                options.layers.pixels = value.contains("pixels");
                options.layers.sound = value.contains("sound");
            }
        }
    }
    options.trace = trace.ok_or_else(|| Failure::Usage("--trace is required".into()))?;
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_of_the_driver_are_taken_out() {
        let args = [
            "--trace",
            "t",
            "--new-game",
            "--max-frames",
            "9",
            "--seed",
            "3",
            "--layers",
            "state,pixels",
        ];
        let args = args.map(str::to_owned);
        let Ok(options) = parse(&args) else {
            panic!("refused");
        };
        assert_eq!(options.trace, PathBuf::from("t"));
        assert_eq!(options.max_frames, 9);
        assert!(options.layers.state && options.layers.pixels);
        assert_eq!(options.player_args, ["--new-game", "--seed", "3"]);
        assert!(parse(&args[..1]).is_err());
        assert!(parse(&args[2..]).is_err(), "no trace");
    }
}
