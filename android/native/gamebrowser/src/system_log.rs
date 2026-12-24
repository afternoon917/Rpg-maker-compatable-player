//! Warnings and errors go to the log of Android. There is no file for them as in the player.

use easyrpg::engine::output::{self, Level};

/// To be called before anything else, also more than once.
pub fn start() {
    output::set_callback(|level, message| {
        if matches!(level, Level::Error | Level::Warning) {
            write(&format!("{}: {message}", level.name()));
        }
    });
}

#[cfg(target_os = "android")]
fn write(message: &str) {
    use std::ffi::{CString, c_char, c_int};

    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const WARNING: c_int = 5;
    let message = CString::new(message.replace('\0', " ")).unwrap_or_default();
    // SAFETY: both are C strings that outlive the call.
    unsafe { __android_log_write(WARNING, c"EasyRPG Player".as_ptr(), message.as_ptr()) };
}

#[cfg(not(target_os = "android"))]
fn write(message: &str) {
    eprintln!("{message}");
}
