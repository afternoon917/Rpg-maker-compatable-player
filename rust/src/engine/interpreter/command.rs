//! One event command as its function sees it.

use std::ops::Range;

use crate::lcf::EventCommand;

/// The original adds missing parameters as zeros to a copy. Here [`Command::param`] answers
/// 0 for them, and [`Command::param_count`] counts them.
#[derive(Clone, Copy, Debug)]
pub struct Command<'a> {
    pub code: i32,
    pub indent: i32,
    pub string: &'a str,
    parameters: &'a [i32],
    min_parameters: usize,
}

impl<'a> Command<'a> {
    pub fn new(command: &'a EventCommand, min_parameters: usize) -> Self {
        Self {
            code: command.code,
            indent: command.indent,
            string: &command.string,
            parameters: &command.parameters,
            min_parameters,
        }
    }

    /// `com.parameters[index]`, 0 where the original would read out of range.
    #[inline]
    pub fn param(&self, index: usize) -> i32 {
        self.parameters.get(index).copied().unwrap_or(0)
    }

    /// `com.parameters.size()`. Use it where the original asks for the size.
    #[inline]
    pub fn param_count(&self) -> usize {
        self.parameters.len().max(self.min_parameters)
    }

    /// The parameters that the file has in this range; it can be shorter.
    pub fn params(&self, range: Range<usize>) -> &'a [i32] {
        let end = range.end.min(self.parameters.len());
        self.parameters.get(range.start..end).unwrap_or_default()
    }
}
