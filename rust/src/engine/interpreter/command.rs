//! One event command as its function sees it.

use std::ops::Range;

use crate::engine::game::{Game, InterpreterId};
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
    /// It is `resolved_command` of the interpreter, see [`Command::reread`].
    is_resolved: bool,
}

impl<'a> Command<'a> {
    pub fn new(command: &'a EventCommand, min_parameters: usize) -> Self {
        Self {
            code: command.code,
            indent: command.indent,
            string: &command.string,
            parameters: &command.parameters,
            min_parameters,
            is_resolved: false,
        }
    }

    /// A command that comes from a `Call command` of the Maniac patch, which is a clone of
    /// `resolved_command` here
    pub fn resolved(command: &'a EventCommand, min_parameters: usize) -> Self {
        Self {
            // The original makes a copy to add parameters
            is_resolved: command.parameters.len() >= min_parameters,
            ..Self::new(command, min_parameters)
        }
    }

    /// What this command is after it has looked at the commands behind it. The original has only
    /// one place for all that `Call command` stands for. A command from there becomes the last
    /// one that was found on the way.
    pub fn reread<'b>(&'b self, game: &'b Game, id: InterpreterId) -> Command<'b> {
        match self.is_resolved {
            true => Command::resolved(&game.interpreter(id).resolved_command, 0),
            false => *self,
        }
    }

    /// The command with all of its parameters
    pub fn to_event_command(self) -> EventCommand {
        let mut parameters = self.parameters.to_vec();
        parameters.resize(self.param_count(), 0);
        EventCommand {
            code: self.code,
            indent: self.indent,
            string: self.string.to_owned(),
            parameters,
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

    /// `subspan(index + 1, parameters[index])`: as many parameters as the one at the index says,
    /// after it. The original ends without a message where the command has less.
    pub fn sized_params(&self, index: usize) -> &'a [i32] {
        let count = usize::try_from(self.param(index)).unwrap_or(0);
        let start = index.saturating_add(1);
        self.params(start..start.saturating_add(count))
    }

    /// The parameters that the file has in this range; it can be shorter.
    pub fn params(&self, range: Range<usize>) -> &'a [i32] {
        let end = range.end.min(self.parameters.len());
        self.parameters.get(range.start..end).unwrap_or_default()
    }
}
