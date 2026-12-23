//! `libeasyrpg_android.so`: everything the Java side of EasyRPG Player calls.
//!
//! `SDLActivity` loads this library and calls [`SDL_main`] on its own thread. The
//! drawer menu calls the `Java_...` functions on the Android UI thread, so those
//! only set flags that the main loop picks up.
//!
//! No panic may cross into Java or SDL. [`guard`] stops them here.

mod probe;
mod sdl;

use std::ffi::{CStr, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Requests from the drawer menu.
pub(crate) struct Requests {
    pub end_game: AtomicBool,
    pub reset_game: AtomicBool,
    pub toggle_fps: AtomicBool,
    pub open_settings: AtomicBool,
}

pub(crate) static REQUESTS: Requests = Requests {
    end_game: AtomicBool::new(false),
    reset_game: AtomicBool::new(false),
    toggle_fps: AtomicBool::new(false),
    open_settings: AtomicBool::new(false),
};

/// How often the game was started in this process. Android keeps the process and
/// its statics alive when an activity ends, so every start has to reset them.
static LAUNCHES: AtomicU32 = AtomicU32::new(0);

impl Requests {
    fn clear(&self) {
        for flag in [
            &self.end_game,
            &self.reset_game,
            &self.toggle_fps,
            &self.open_settings,
        ] {
            flag.store(false, Ordering::Relaxed);
        }
    }
}

/// Runs `f` and turns a panic into its message.
pub(crate) fn guard<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|payload| {
        if let Some(text) = payload.downcast_ref::<&str>() {
            (*text).to_owned()
        } else if let Some(text) = payload.downcast_ref::<String>() {
            text.clone()
        } else {
            "unknown panic".to_owned()
        }
    })
}

/// Entry point that `SDLActivity` looks up by name.
///
/// # Safety
/// `argv` must point to `argc` C strings that stay valid during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn SDL_main(argc: c_int, argv: *mut *mut c_char) -> c_int {
    REQUESTS.clear();
    let launch = LAUNCHES.fetch_add(1, Ordering::Relaxed) + 1;
    let args: Vec<String> = (0..usize::try_from(argc).unwrap_or(0))
        .map(|i| {
            // SAFETY: `i < argc`, so the pointer is one of the caller's C strings.
            let arg = unsafe { CStr::from_ptr(*argv.add(i)) };
            arg.to_string_lossy().into_owned()
        })
        .collect();

    match guard(|| probe::run(&args, launch)) {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => {
            sdl::log(&format!("stopped: {error}"));
            1
        }
        Err(panic) => {
            sdl::log(&format!("panic: {panic}"));
            1
        }
    }
}

type JniEnv = *mut c_void;
type JClass = *mut c_void;

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_endGame(
    _env: JniEnv,
    _class: JClass,
) {
    REQUESTS.end_game.store(true, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_resetGame(
    _env: JniEnv,
    _class: JClass,
) {
    REQUESTS.reset_game.store(true, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_toggleFps(
    _env: JniEnv,
    _class: JClass,
) {
    REQUESTS.toggle_fps.store(true, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_easyrpg_player_player_EasyRpgPlayerActivity_openSettings(
    _env: JniEnv,
    _class: JClass,
) {
    REQUESTS.open_settings.store(true, Ordering::Relaxed);
}
