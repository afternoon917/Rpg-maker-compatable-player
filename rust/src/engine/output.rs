//! Messages for the log, see `src/output.cpp`.
//!
//! `Output::Error` ends the original program. Here that is [`Game::error`], which
//! keeps the text until the end of the frame.
//!
//! [`Game::error`]: super::game::Game::error

use std::cell::RefCell;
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

thread_local! {
    /// Warnings and infos for `view::message_overlay`. The game runs in one thread.
    static FOR_SCREEN: RefCell<Vec<(Level, String)>> = const { RefCell::new(Vec::new()) };
}

/// Only the last few fit on the screen. Without a game nobody takes them.
const MAX_FOR_SCREEN: usize = 1000;

/// Warnings and infos since the last call, which the player sees on the screen.
pub fn take_messages() -> Vec<(Level, String)> {
    FOR_SCREEN.take()
}

/// Writes a message to the log.
pub fn log(level: Level, message: fmt::Arguments) {
    if matches!(level, Level::Warning | Level::Info) {
        let mut messages = FOR_SCREEN.take();
        if messages.len() < MAX_FOR_SCREEN {
            messages.push((level, message.to_string()));
        }
        FOR_SCREEN.set(messages);
    }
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
