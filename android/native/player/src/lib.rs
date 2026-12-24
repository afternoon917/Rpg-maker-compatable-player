//! `libeasyrpg_android.so`: everything the Java side of EasyRPG Player calls.
//!
//! `SDLActivity` loads this library and calls [`SDL_main`] on its own thread. The
//! drawer menu calls the `Java_...` functions on the Android UI thread, so those
//! only set flags that the main loop picks up.
//!
//! The game itself is in `easyrpg::app`. No panic may cross into Java or SDL.

mod keys;
mod sdl;

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use easyrpg::app::{App, Request, log, panic};
use easyrpg::engine::output::{self, Level};
use sdl::{Event, Screen};

/// What was chosen in the drawer menu since the last picture. Android keeps the process and
/// its statics alive when an activity ends, so every start has to reset them.
static REQUESTS: [(Request, AtomicBool); 4] = [
    (Request::End, AtomicBool::new(false)),
    (Request::Reset, AtomicBool::new(false)),
    (Request::ToggleFps, AtomicBool::new(false)),
    (Request::OpenSettings, AtomicBool::new(false)),
];

fn take_requests() -> impl Iterator<Item = Request> {
    let is_chosen = |flag: &AtomicBool| flag.swap(false, Ordering::Relaxed);
    let chosen = REQUESTS.iter().filter(move |(_, flag)| is_chosen(flag));
    chosen.map(|(request, _)| *request)
}

fn choose(request: Request) {
    for (_, flag) in REQUESTS.iter().filter(|(other, _)| *other == request) {
        flag.store(true, Ordering::Relaxed);
    }
}

/// Plays a game until its end. `args` are those that the Java side has made.
fn run(args: Vec<String>) -> Result<(), String> {
    let mut app = App::new(args, sdl::read_file);
    if let Err(error) = log::open(app.config.log_file.as_deref()) {
        output::warning(format_args!("The log file cannot be written: {error}"));
    }
    let mut screen = Screen::new("EasyRPG Player", &app.config.video)?;
    let start = Instant::now();
    loop {
        let now = start.elapsed();
        if !handle_events(&mut app, &mut screen, now) {
            return Ok(());
        }
        take_requests().for_each(|request| app.request(request));
        if !app.next_picture(start.elapsed()) {
            return Ok(());
        }
        screen.show(app.picture(), &app.config.video)?;
        let limit = app.config.video.fps_limit;
        if !screen.is_synchronized && limit > 0 {
            let next = now + Duration::from_secs(1) / limit;
            thread::sleep(next.saturating_sub(start.elapsed()));
        }
    }
}

/// False if the program has to end.
fn handle_events(app: &mut App, screen: &mut Screen, now: Duration) -> bool {
    while let Some(event) = screen.poll(&mut app.devices, now) {
        match event {
            Event::Quit => return false,
            Event::ToggleFullscreen => app.config.video.fullscreen ^= true,
            Event::EnterForeground => app.resume(),
            Event::FocusLost if app.config.video.pause_when_focus_lost => {
                loop {
                    match screen.wait() {
                        Event::Quit => return false,
                        Event::FocusGained => break,
                        _ => {}
                    }
                }
                app.resume();
            }
            Event::FocusLost | Event::FocusGained | Event::Other => {}
        }
    }
    true
}

/// To the log file and, if it is important, to that of the system
fn on_message(level: Level, message: &str) {
    log::write(level, message);
    if matches!(level, Level::Error | Level::Warning) {
        sdl::log(&format!("{}: {message}", level.name()));
    }
}

/// Entry point that `SDLActivity` looks up by name.
///
/// # Safety
/// `argv` must point to `argc` C strings that stay valid during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn SDL_main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    // The first one is the name of the program
    let args = (1..usize::try_from(argc).unwrap_or(0)).map(|index| {
        // SAFETY: `index < argc`, so the pointer is one of the caller's C strings.
        let arg = unsafe { CStr::from_ptr(*argv.add(index)) };
        arg.to_string_lossy().into_owned()
    });
    let args = args.collect();
    output::set_callback(on_message);
    take_requests().for_each(drop);

    // `catch` writes a panic to the log itself
    let result = panic::catch(|| run(args).inspect_err(|error| on_message(Level::Error, error)));
    let _ = log::open(None);
    c_int::from(result.is_err())
}

type JniEnv = *mut c_void;
type JClass = *mut c_void;

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_endGame(
    _env: JniEnv,
    _class: JClass,
) {
    choose(Request::End);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_resetGame(
    _env: JniEnv,
    _class: JClass,
) {
    choose(Request::Reset);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_toggleFps(
    _env: JniEnv,
    _class: JClass,
) {
    choose(Request::ToggleFps);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_openSettings(
    _env: JniEnv,
    _class: JClass,
) {
    choose(Request::OpenSettings);
}
