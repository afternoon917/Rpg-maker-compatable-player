//! Messages for the log, see `src/output.cpp`.
//!
//! `Output::Error` ends the original program. Here that is [`Game::error`], which
//! keeps the text until the end of the frame.
//!
//! [`Game::error`]: super::game::Game::error

use std::fmt;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Info,
    Debug,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Error => "Error",
            Level::Warning => "Warning",
            Level::Info => "Info",
            Level::Debug => "Debug",
        }
    }
}

static CALLBACK: OnceLock<fn(Level, &str)> = OnceLock::new();

/// Sends all messages to `callback` instead of stderr. Only the first call counts.
pub fn set_callback(callback: fn(Level, &str)) {
    let _ = CALLBACK.set(callback);
}

/// Writes a message to the log.
pub fn log(level: Level, message: fmt::Arguments) {
    match CALLBACK.get() {
        Some(callback) => callback(level, &message.to_string()),
        None => eprintln!("{}: {message}", level.name()),
    }
}

pub fn warning(message: fmt::Arguments) {
    log(Level::Warning, message);
}

pub fn info(message: fmt::Arguments) {
    log(Level::Info, message);
}

pub fn debug(message: fmt::Arguments) {
    log(Level::Debug, message);
}
