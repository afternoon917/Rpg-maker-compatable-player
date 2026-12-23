//! The switches of a game: `src/game_switches.cpp`.

use std::cell::Cell;
use std::fmt;

use super::output;

/// Called after a switch was changed, except by [`Switches::set_data`].
pub type WriteHook = fn(&mut Switches, i32);

/// All switches. Ids start at 1. Switches above the highest used one are off,
/// writing to them makes the storage grow.
#[derive(Clone)]
pub struct Switches {
    values: Vec<bool>,
    lower_limit: usize,
    /// Number of messages about invalid ids that will still be written
    warnings: Cell<i32>,
    hook: Option<WriteHook>,
}

impl Default for Switches {
    fn default() -> Self {
        Self {
            values: Vec::new(),
            lower_limit: 0,
            warnings: Cell::new(Self::MAX_WARNINGS),
            hook: None,
        }
    }
}

impl Switches {
    pub const MAX_WARNINGS: i32 = 10;

    /// Switches above this id cannot be written. The original has no limit and
    /// asks for as much memory as the id says.
    pub const MAX_ID: i32 = 1 << 24;

    pub fn set_data(&mut self, values: Vec<bool>) {
        self.values = values;
    }

    pub fn data(&self) -> &[bool] {
        &self.values
    }

    /// Ids up to `limit` count as valid even when they are not stored yet.
    /// This is the number of switches in the database.
    pub fn set_lower_limit(&mut self, limit: usize) {
        self.lower_limit = limit;
    }

    /// Returns the previous hook.
    pub fn set_write_hook(&mut self, hook: Option<WriteHook>) -> Option<WriteHook> {
        std::mem::replace(&mut self.hook, hook)
    }

    pub fn set_warnings(&mut self, count: i32) {
        self.warnings.set(count);
    }

    pub fn size_with_limit(&self) -> usize {
        self.lower_limit.max(self.values.len())
    }

    pub fn is_valid(&self, id: i32) -> bool {
        id > 0 && id as usize <= self.size_with_limit()
    }

    /// The state of a switch. Off when the id is not stored.
    #[inline]
    pub fn get(&self, id: i32) -> bool {
        // Ids below 1 become larger than every possible size
        match self.values.get((id as u32).wrapping_sub(1) as usize) {
            Some(&value) => value,
            None => {
                self.check(id, id, format_args!("Invalid read sw[{id}]!"));
                false
            }
        }
    }

    /// Changes a switch and returns the new state, `false` for ids below 1.
    #[inline]
    pub fn set(&mut self, id: i32, value: bool) -> bool {
        self.check(id, id, format_args!("Invalid write sw[{id}] = {value}!"));
        self.change(id, |_| value);
        id > 0 && value
    }

    /// Changes all switches from `first` to `last`, both included.
    pub fn set_range(&mut self, first: i32, last: i32, value: bool) {
        self.check(
            first,
            last,
            format_args!("Invalid write sw[{first},{last}] = {value}!"),
        );
        self.change_range(first, last, |_| value);
    }

    /// Inverts a switch and returns the new state, `false` for ids below 1.
    #[inline]
    pub fn flip(&mut self, id: i32) -> bool {
        self.check(id, id, format_args!("Invalid flip sw[{id}]!"));
        self.change(id, |value| !value)
    }

    /// Inverts all switches from `first` to `last`, both included.
    pub fn flip_range(&mut self, first: i32, last: i32) {
        self.check(
            first,
            last,
            format_args!("Invalid flip sw[{first},{last}]!"),
        );
        self.change_range(first, last, |value| !value);
    }

    /// Writes a message when the range is not valid and the limit of messages is not reached.
    #[inline]
    fn check(&self, first: i32, last: i32, message: fmt::Arguments) {
        let valid = first > 0 && last as i64 <= self.size_with_limit() as i64;
        if !valid && self.warnings.get() > 0 {
            output::debug(message);
            self.warnings.set(self.warnings.get() - 1);
        }
    }

    fn grow(&mut self, last: i32) {
        if last <= Self::MAX_ID && last as i64 > self.values.len() as i64 {
            self.values.resize(last as usize, false);
        }
    }

    #[inline]
    fn change(&mut self, id: i32, new: impl Fn(bool) -> bool) -> bool {
        self.grow(id);
        let index = (id as u32).wrapping_sub(1) as usize;
        let Some(value) = self.values.get_mut(index) else {
            return false;
        };
        *value = new(*value);
        let value = *value;
        match self.hook {
            Some(hook) => {
                hook(self, id);
                self.values.get(index).copied().unwrap_or(false)
            }
            None => value,
        }
    }

    fn change_range(&mut self, first: i32, last: i32, new: impl Fn(bool) -> bool) {
        self.grow(last);
        let first = first.max(1) as usize - 1;
        let last = self.values.len().min(last.max(0) as usize);
        if let Some(hook) = self.hook {
            for i in first..last {
                if let Some(value) = self.values.get_mut(i) {
                    *value = new(*value);
                }
                hook(self, i as i32 + 1);
            }
        } else if first < last {
            for value in &mut self.values[first..last] {
                *value = new(*value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_out_of_range_are_safe() {
        let mut switches = Switches::default();
        for id in [i32::MIN, -1, 0, i32::MAX, Switches::MAX_ID + 1] {
            assert!(!switches.get(id));
            switches.set(id, true);
            assert!(!switches.flip(id));
            switches.set_range(id, id, true);
        }
        assert!(switches.data().is_empty());
        switches.set_range(i32::MIN, 3, true);
        switches.flip_range(3, i32::MAX);
        assert_eq!(switches.data(), [true, true, false]);
    }

    #[test]
    fn hook_sees_every_change() {
        let mut switches = Switches::default();
        switches.set_write_hook(Some(|switches, id| {
            let hook = switches.set_write_hook(None);
            switches.flip(id + 10);
            switches.set_write_hook(hook);
        }));
        switches.set_range(1, 2, true);
        switches.set(1, false);
        assert_eq!(switches.data().len(), 12);
        assert!(!switches.get(1) && switches.get(2) && !switches.get(11) && switches.get(12));
    }
}
