//! Lists of event commands that are shared instead of copied.

use std::cell::OnceCell;
use std::ops::Deref;
use std::rc::Rc;

use crate::lcf::EventCommand;

/// The commands of an event page, a common event or a frame of an interpreter.
///
/// The original copies the list for every call. Here a clone costs one counter, so
/// that a command can hold the list while it changes the interpreter.
#[derive(Clone, Default)]
pub struct CommandList(Rc<Inner>);

#[derive(Clone, Default)]
struct Inner {
    commands: Vec<EventCommand>,
    /// First index for every label, sorted by the label. Made by the first jump.
    labels: OnceCell<Vec<(i32, i32)>>,
}

impl CommandList {
    pub fn new(commands: Vec<EventCommand>) -> Self {
        CommandList(Rc::new(Inner {
            commands,
            labels: OnceCell::new(),
        }))
    }

    /// To change commands of this list alone. The first time it is copied.
    pub fn edit(&mut self) -> &mut [EventCommand] {
        let inner = Rc::make_mut(&mut self.0);
        inner.labels.take();
        &mut inner.commands
    }

    /// Index of the first `Label` command with this number.
    pub fn find_label(&self, label: i32) -> Option<i32> {
        let labels = self.0.labels.get_or_init(|| {
            let mut labels: Vec<(i32, i32)> = (0..)
                .zip(&self.0.commands)
                .filter(|(_, command)| command.code == EventCommand::LABEL)
                .filter_map(|(index, command)| Some((*command.parameters.first()?, index)))
                .collect();
            labels.sort_unstable();
            labels.dedup_by_key(|entry| entry.0);
            labels
        });
        let at = labels.binary_search_by_key(&label, |entry| entry.0).ok()?;
        Some(labels[at].1)
    }
}

impl Deref for CommandList {
    type Target = [EventCommand];

    #[inline]
    fn deref(&self) -> &[EventCommand] {
        &self.0.commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_label_with_the_number_counts() {
        let label = |parameters: &[i32]| EventCommand {
            code: EventCommand::LABEL,
            parameters: parameters.to_vec(),
            ..Default::default()
        };
        let list = CommandList::new(vec![
            label(&[]),
            label(&[7]),
            EventCommand::default(),
            label(&[2]),
            label(&[7]),
        ]);
        assert_eq!(list.find_label(7), Some(1));
        assert_eq!(list.find_label(2), Some(3));
        assert_eq!(list.find_label(0), None);

        let mut other = list.clone();
        other.edit()[1].parameters[0] = 2;
        assert_eq!(
            [2, 7].map(|label| other.find_label(label)),
            [Some(1), Some(4)]
        );
        assert_eq!(
            [2, 7].map(|label| list.find_label(label)),
            [Some(3), Some(1)]
        );
    }
}
