//! Lists with a cursor: the rules of `src/window_selectable.cpp` for the keys. The title, the
//! language list and choices in messages use it; menus do in M4, with several columns.

use super::input::{Button, Input};

/// Frames for scrolling by one row
const SCROLL_FRAMES: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selectable {
    /// -1 without a cursor; the keys do nothing then.
    pub index: i32,
    pub item_max: i32,
    /// Rows that are visible at once
    page_row_max: i32,
    top_row: i32,
    /// -1 up, 1 down, 0 when it stands still
    scroll_dir: i32,
    scroll_progress: i32,
}

impl Selectable {
    /// The cursor is on the first item.
    pub fn new(item_max: i32, page_row_max: i32) -> Self {
        Self {
            index: 0.min(item_max - 1),
            item_max,
            page_row_max,
            top_row: 0,
            scroll_dir: 0,
            scroll_progress: 0,
        }
    }

    /// `SetIndex`
    pub fn set_index(&mut self, index: i32) {
        self.index = index.min(self.item_max - 1);
        self.show_cursor();
    }

    /// `UpdateCursorRect`: moves the rows so that the cursor is visible.
    fn show_cursor(&mut self) {
        if self.index >= 0 {
            let first = self.index - (self.page_row_max - 1);
            self.top_row = self.top_row.clamp(first.min(self.index), self.index);
        }
    }

    /// One frame of an active list with one column. True if the cursor moved, then the
    /// caller plays the sound.
    pub fn update(&mut self, input: &Input) -> bool {
        if self.item_max <= 0 || self.index < 0 {
            return false;
        }
        if self.scroll_dir != 0 {
            self.scroll_progress += 1;
            if self.scroll_progress < SCROLL_FRAMES {
                return false;
            }
            self.top_row += self.scroll_dir;
            self.scroll_dir = 0;
            self.scroll_progress = 0;
            self.show_cursor();
        }

        let (old_index, last) = (self.index, self.item_max - 1);
        let mut moved = false;
        if input.is_repeated(Button::Down) || input.is_triggered(Button::ScrollDown) {
            self.index = (self.index + 1) % self.item_max;
            moved = true;
        }
        if input.is_repeated(Button::Up) || input.is_triggered(Button::ScrollUp) {
            self.index = (self.index + last) % self.item_max;
            moved = true;
        }
        if input.is_repeated(Button::PageDown) && self.index < last {
            self.index = (self.index + self.page_row_max).min(last);
            moved = true;
        }
        if input.is_repeated(Button::PageUp) && self.index > 0 {
            self.index = (self.index - self.page_row_max).max(0);
            moved = true;
        }

        // One step scrolls smoothly, a jump does not
        if (self.index - old_index).abs() <= 1 {
            if self.index < self.top_row && old_index < last {
                self.scroll_dir = -1;
                return moved;
            }
            if self.index >= self.top_row + self.page_row_max && old_index > 0 {
                self.scroll_dir = 1;
                return moved;
            }
        }
        self.show_cursor();
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(list: &mut Selectable, button: Button) -> bool {
        let mut input = Input::default();
        input.update(&[button]);
        list.update(&input)
    }

    #[test]
    fn the_cursor_goes_around() {
        let mut list = Selectable::new(3, 3);
        assert!(press(&mut list, Button::Up));
        assert_eq!(list.index, 2);
        assert!(press(&mut list, Button::Down));
        assert_eq!(list.index, 0);
        assert!(press(&mut list, Button::PageDown));
        assert_eq!(list.index, 2);
        assert!(!press(&mut list, Button::PageDown));
        assert!(!press(&mut list, Button::Decision));
        list.index = -1;
        assert!(!press(&mut list, Button::Down));
    }

    #[test]
    fn a_long_list_scrolls_for_some_frames() {
        let mut list = Selectable::new(9, 2);
        assert!(press(&mut list, Button::Down));
        assert!(press(&mut list, Button::Down));
        assert_eq!((list.index, list.top_row), (2, 0));
        let moves = [(); 4].map(|()| press(&mut list, Button::Down));
        assert_eq!(moves, [false, false, false, true]);
        assert_eq!((list.index, list.top_row), (3, 1));
    }
}
