//! Messages for the log, see `src/output.cpp`.
//!
//! `Output::Error` ends the original program. Here that is [`Game::error`], which
//! keeps the text until the end of the frame.
//!
//! [`Game::error`]: super::game::Game::error

use std::cell::{Cell, RefCell};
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

/// A warning or info for the screen
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub level: Level,
    pub text: String,
    /// How often it came in a row. A loop can write the same one thousands of times in a frame.
    pub count: i32,
}

thread_local! {
    /// For `view::message_overlay`. The game runs in one thread.
    static FOR_SCREEN: RefCell<Vec<Message>> = const { RefCell::new(Vec::new()) };
    static IS_SILENT: Cell<bool> = const { Cell::new(false) };
}

/// Only the last few fit on the screen. Without a game nobody takes them.
const MAX_FOR_SCREEN: usize = 1000;

/// Warnings and infos since the last call, which the player sees on the screen.
pub fn take_messages() -> Vec<Message> {
    FOR_SCREEN.take()
}

/// Nobody sees what `action` writes, except errors.
pub fn silently(action: impl FnOnce()) {
    IS_SILENT.set(true);
    action();
    IS_SILENT.set(false);
}

/// Writes a message to the log.
pub fn log(level: Level, message: fmt::Arguments) {
    if IS_SILENT.get() && level != Level::Error {
        return;
    }
    if matches!(level, Level::Warning | Level::Info) {
        let text = message.to_string();
        let mut messages = FOR_SCREEN.take();
        match messages.last_mut() {
            Some(last) if last.text == text => last.count = last.count.saturating_add(1),
            _ => {
                if messages.len() == MAX_FOR_SCREEN {
                    messages.drain(..MAX_FOR_SCREEN / 2);
                }
                messages.push(Message {
                    level,
                    text,
                    count: 1,
                });
            }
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
