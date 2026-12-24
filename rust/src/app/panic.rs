//! Errors of the engine must not end the program without a word.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Once;

use crate::engine::output::{self, Level};

thread_local! {
    /// Where the last panic of this thread was
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Runs `run` and turns a panic into the text of an error, which is also in the log.
pub fn catch<T>(run: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let default = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let place = info.location().map(ToString::to_string).unwrap_or_default();
            // Without the folder on the computer that built this
            let place = place.rsplit("src/").next().unwrap_or_default();
            PLACE.set(place.to_owned());
            default(info);
        }));
    });
    panic::catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|payload| {
        let text = match payload.downcast_ref::<&str>() {
            Some(text) => text,
            None => payload
                .downcast_ref::<String>()
                .map_or("unknown", String::as_str),
        };
        let error = format!("The engine has made a mistake: {text} ({})", PLACE.take());
        output::log(Level::Error, format_args!("{error}"));
        Err(error)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_becomes_a_text_with_its_place() {
        let number = 7;
        let error = catch::<()>(|| panic!("number {number}")).unwrap_err();
        assert!(error.contains("number 7 (app/panic.rs:"), "{error}");
        let list: Vec<i32> = Vec::new();
        let error = catch(|| Ok(list[number])).unwrap_err();
        assert!(error.contains("out of bounds"), "{error}");
        assert_eq!(catch::<()>(|| Err("own".into())), Err("own".into()));
        assert_eq!(catch(|| Ok(1)), Ok(1));
    }
}
