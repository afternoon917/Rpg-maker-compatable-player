//! Messages for the log, see `src/output.cpp`. So far only debug messages.

use std::fmt;
use std::sync::OnceLock;

static CALLBACK: OnceLock<fn(&str)> = OnceLock::new();

/// Sends all messages to `callback` instead of stderr. Only the first call counts.
pub fn set_callback(callback: fn(&str)) {
    let _ = CALLBACK.set(callback);
}

/// Writes a debug message to the log.
pub fn debug(message: fmt::Arguments) {
    match CALLBACK.get() {
        Some(callback) => callback(&message.to_string()),
        None => eprintln!("Debug: {message}"),
    }
}
