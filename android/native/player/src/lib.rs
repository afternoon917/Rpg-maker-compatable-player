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
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use bridge::SafStorage;
use easyrpg::app::{App, Request, log, panic};
use easyrpg::engine::output::{self, Level};
use easyrpg::files::Storages;
use jni::{JavaVM, jni_sig, jni_str};
use sdl::{Event, Loudspeaker, Screen};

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
    let mut app = App::new(args, sdl::open_file);
    match SafStorage::new() {
        Ok(storage) => app.storages.add(SafStorage::START, Rc::new(storage)),
        Err(error) => output::warning(format_args!("No folders of Android: {error}")),
    }
    app.rtp_folder = rtp_folder();
    let mut has_log = open_log(&app);
    let mut screen = Screen::new("EasyRPG Player", &app.settings().video)?;
    // Dropped before the screen, which shuts down all of SDL
    let _loudspeaker = open_loudspeaker(&mut app);
    let start = Instant::now();
    loop {
        let now = start.elapsed();
        handle_events(&mut app, &mut screen, now);
        take_requests().for_each(|request| app.request(request));
        if !app.next_picture(start.elapsed()) {
            return Ok(());
        }
        if has_log != app.log_file().is_some() {
            has_log = open_log(&app);
        }
        screen.show(app.picture(), &app.settings().video)?;
        let limit = app.settings().video.fps_limit.unsigned_abs();
        if !screen.is_synchronized && limit > 0 {
            let next = now + Duration::from_secs(1) / limit;
            thread::sleep(next.saturating_sub(start.elapsed()));
        }
    }
}

/// Without one the game goes on in silence.
fn open_loudspeaker(app: &mut App) -> Option<Loudspeaker> {
    if !app.settings().has_audio {
        return None;
    }
    let opened = Loudspeaker::new().inspect_err(|error| output::warning(format_args!("{error}")));
    let (loudspeaker, speaker) = opened.ok()?;
    app.speaker = Some(speaker);
    Some(loudspeaker)
}

/// Opens or closes the log as the settings say. False if they want none
fn open_log(app: &App) -> bool {
    if let Err(error) = log::open(&app.storages, app.log_file()) {
        output::warning(format_args!("The log file cannot be written: {error}"));
    }
    app.log_file().is_some()
}

/// The folder with the RTP that is chosen in the settings
fn rtp_folder() -> Option<String> {
    let folder = bridge::with_java(|env| {
        let class = jni_str!("org/libsdl/app/SDL");
        let sig = jni_sig!("()Landroid/app/Activity;");
        let activity = env.call_static_method(class, jni_str!("getContext"), sig, &[])?;
        let sig = jni_sig!("()Ljava/lang/String;");
        let folder = env.call_method(activity.l()?, jni_str!("getRtpPath"), sig, &[])?;
        bridge::text(env, folder.l()?)
    });
    let folder = folder.inspect_err(|error| {
        output::warning(format_args!("The folder of the RTP is not known: {error}"));
    });
    folder.ok().filter(|folder| !folder.is_empty())
}

/// When the system ends the program the game does it: it saves the settings and the global save.
fn handle_events(app: &mut App, screen: &mut Screen, now: Duration) {
    while let Some(event) = screen.poll(&mut app.devices, now) {
        match event {
            Event::Quit => app.request(Request::End),
            Event::ToggleFullscreen => app.settings_mut().toggle_fullscreen(),
            Event::EnterForeground => app.resume(),
            Event::FocusLost if app.settings().video.pause_when_focus_lost => {
                app.pause();
                loop {
                    match screen.wait() {
                        Event::Quit => {
                            app.request(Request::End);
                            break;
                        }
                        Event::FocusGained => break,
                        _ => {}
                    }
                }
                app.resume();
            }
            Event::FocusLost | Event::FocusGained | Event::Other => {}
        }
    }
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
    let _ = log::open(&Storages::default(), None);
    c_int::from(result.is_err())
}

/// Java calls this when it loads the library. [`bridge`] needs the virtual machine, because
/// [`SDL_main`] does not get it.
///
/// # Safety
/// `vm` must be the virtual machine.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn JNI_OnLoad(vm: *mut jni::sys::JavaVM, _: *mut c_void) -> c_int {
    // SAFETY: the pointer is right and stays so, because there is only this one until the end.
    unsafe { JavaVM::from_raw(vm) };
    jni::sys::JNI_VERSION_1_6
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
