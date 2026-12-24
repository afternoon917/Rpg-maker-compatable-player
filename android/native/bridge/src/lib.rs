//! What both libraries need of Java: calls in both directions, and the folders that Android
//! gives to the app.

mod saf;

use std::io;

use easyrpg::app::panic;
use easyrpg::engine::output;
use jni::errors::{Error, LogErrorAndDefault};
use jni::objects::{JObject, JString};
use jni::{Env, EnvUnowned, JavaVM};

pub use saf::SafStorage;

/// For a method that Java calls. If something goes wrong in `work`, Java gets the default
/// value: an exception or a panic would end the app.
pub fn for_java<'local, T: Default>(
    env: &mut EnvUnowned<'local>,
    work: impl FnOnce(&mut Env<'local>) -> Result<T, Error>,
) -> T {
    let outcome = env.with_env(|env| -> Result<T, Error> {
        // This writes the text of a panic to the log
        let result = panic::catch(|| Ok(attempt(env, work)));
        env.exception_clear();
        Ok(result.ok().flatten().unwrap_or_default())
    });
    outcome.resolve::<LogErrorAndDefault>()
}

/// Something that may fail without harm for what comes next. The reason is in the log.
pub fn attempt<'local, T>(
    env: &mut Env<'local>,
    work: impl FnOnce(&mut Env<'local>) -> Result<T, Error>,
) -> Option<T> {
    let result = work(env);
    // It has the reason, and nothing can be called as long as it is there
    let result = env.exception_catch().and(result);
    result
        .inspect_err(|error| output::warning(format_args!("Java: {}", describe(error))))
        .ok()
}

/// Calls Java, from any thread. An exception there becomes an error here. Everything that
/// `work` gets from Java is given back at the end, also in a thread that never returns to Java.
pub fn with_java<T>(work: impl FnOnce(&mut Env) -> Result<T, Error>) -> io::Result<T> {
    let result = JavaVM::singleton().and_then(|vm| vm.attach_current_thread(work));
    result.map_err(|error| io::Error::other(describe(&error)))
}

fn describe(error: &Error) -> String {
    match error {
        // Its own text has the whole stack
        Error::CaughtJavaException { name, msg, .. } => format!("{name}: {msg}"),
        _ => error.to_string(),
    }
}

/// The text of a string that a call has returned, empty for `null`.
pub fn text(env: &mut Env, string: JObject) -> Result<String, Error> {
    let string = env.cast_local::<JString>(string)?;
    if string.is_null() {
        return Ok(String::new());
    }
    string.try_to_string(env)
}
