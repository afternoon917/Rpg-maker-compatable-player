//! Lists with a cursor: `src/window_selectable.cpp`. The title, the list of languages and
//! choices in messages use it, and the menus with several columns.
//!
//! A list belongs to a [`Window`]: its height says how many rows are visible, and its `oy` is
//! the row at the top. A window with a list has both as fields and calls
//! [`Selectable::update_window`] in each frame.

use super::game::Game;
use super::input::{Button, Input};
use super::system;
use super::view::window::{ARROW_FRAMES, Window};
use crate::gfx::rect::Rect;

/// Frames for scrolling by one row
const SCROLL_FRAMES: i32 = 4;

/// Where the cursor is (`UpdateCursorRect`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// Around an item in its row and column. The rows scroll so that it is visible.
    Item,
    /// The place for item 0. The others are `step` pixels below each other, and nothing scrolls.
    Large { first: Rect, step: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selectable {
    /// -1 without a cursor; the keys do nothing then.
    pub index: i32,
    /// See [`Selectable::take_help`].
    help: Option<i32>,
    pub item_max: i32,
    pub column_max: i32,
    /// `menu_item_height`
    pub row_height: i32,
    /// Holding a key goes on from the last item to the first one.
    pub endless_scrolling: bool,
    /// Columns from which on the keys for left and right move the cursor (`wrap_limit`)
    pub min_columns_for_sides: i32,
    pub cursor: Cursor,
    /// -1 up, 1 down, 0 when it stands still
    scroll_dir: i32,
    scroll_progress: i32,
    arrow_frame: i32,
}

impl Selectable {
    /// One column, without a cursor
    pub fn new(item_max: i32) -> Self {
        Self {
            index: -1,
            help: None,
            item_max,
            column_max: 1,
            row_height: 16,
            endless_scrolling: true,
            min_columns_for_sides: 2,
            cursor: Cursor::Item,
            scroll_dir: 0,
            scroll_progress: 0,
            arrow_frame: 0,
        }
    }

    /// `CreateContents`: large enough for all items
    pub fn create_contents(&self, window: &mut Window) {
        let width = window.width - window.border_x * 2;
        let height = window.height - window.border_y * 2;
        let rows = self.row_max() * self.row_height;
        window.create_contents(width.max(0), height.max(rows).max(0));
    }

    /// `SetHelpWindow` for a window that is active: the text for the item is wanted.
    pub fn request_help(&mut self, window: &Window) {
        if window.active {
            self.help = Some(self.index);
        }
    }

    /// `UpdateHelp`: the item that the help window has to show now, `None` if its text stays.
    /// To be asked after everything that moves the cursor. While the list scrolls and while
    /// the window is not active the text is left alone.
    pub fn take_help(&mut self) -> Option<i32> {
        self.help.take()
    }

    pub fn row_max(&self) -> i32 {
        (self.item_max + self.column_max - 1) / self.column_max
    }

    pub fn top_row(&self, window: &Window) -> i32 {
        window.oy / self.row_height
    }

    /// `SetTopRow`
    pub fn set_top_row(&self, window: &mut Window, row: i32) {
        window.oy = row.max(0).min(self.row_max() - 1) * self.row_height;
    }

    /// Rows that are visible at once
    pub fn page_row_max(&self, window: &Window) -> i32 {
        (window.height - window.border_y * 2) / self.row_height
    }

    /// Items that are visible at once
    pub fn page_item_max(&self, window: &Window) -> i32 {
        self.page_row_max(window) * self.column_max
    }

    /// `GetItemRect`: where an item is drawn in the contents
    pub fn item_rect(&self, window: &Window, index: i32) -> Rect {
        let width = window.width / self.column_max - 16;
        Rect::new(
            index % self.column_max * (width + 16),
            index / self.column_max * self.row_height + self.row_height / 8,
            width,
            self.row_height - 4,
        )
    }

    /// `SetIndex`
    pub fn set_index(&mut self, window: &mut Window, index: i32) {
        self.index = index.min(self.item_max - 1);
        self.request_help(window);
        self.update_cursor(window);
    }

    /// `UpdateCursorRect`
    fn update_cursor(&self, window: &mut Window) {
        if self.index < 0 {
            window.cursor_rect = Rect::default();
            return;
        }
        if let Cursor::Large { first, step } = self.cursor {
            let y = first.y + self.index * step;
            window.cursor_rect = Rect { y, ..first };
            return;
        }
        let row = self.index / self.column_max;
        let last = self.page_row_max(window) - 1;
        if row < self.top_row(window) {
            self.set_top_row(window, row);
        } else if row > self.top_row(window) + last {
            self.set_top_row(window, row - last);
        }
        let width = window.width / self.column_max - 16 + 8;
        window.cursor_rect = Rect::new(
            self.index % self.column_max * (width + 8) - 4,
            row * self.row_height - window.oy,
            width,
            self.row_height,
        );
    }

    /// `UpdateArrows`: they blink when there are more rows above or below.
    fn update_arrows(&mut self, window: &mut Window) {
        let top_row = self.top_row(window);
        let up = top_row > 0;
        let down = top_row < self.row_max() - self.page_row_max(window);
        if up || down {
            self.arrow_frame = (self.arrow_frame + 1) % (ARROW_FRAMES * 2);
        }
        let is_visible = self.arrow_frame < ARROW_FRAMES;
        window.up_arrow = up && is_visible;
        window.down_arrow = down && is_visible;
    }

    /// `Window_Selectable::Update`: also updates the window and plays the sound of the cursor.
    pub fn update_window(&mut self, window: &mut Window, game: &mut Game) {
        window.update(game);
        let moves = self.update(window, &game.input);
        system::play_cursor_moves(game, moves);
    }

    /// The part of it after the update of the window. Returns how often the cursor moved, for
    /// [`system::play_cursor_moves`].
    pub fn update(&mut self, window: &mut Window, input: &Input) -> i32 {
        let mut moves = 0;
        if window.active && self.item_max > 0 && self.index >= 0 {
            if self.scroll_dir != 0 && !self.scroll(window) {
                return 0;
            }
            let old_index = self.index;
            moves = self.move_cursor(window, input);
            // One step scrolls smoothly, a jump does not
            if (self.index - old_index).abs() <= self.column_max {
                let row = self.index / self.column_max;
                let top_row = self.top_row(window);
                if row < top_row && old_index < self.item_max - 1 {
                    self.scroll_dir = -1;
                    return moves;
                }
                if row > top_row + self.page_row_max(window) - 1 && old_index > 0 {
                    self.scroll_dir = 1;
                    return moves;
                }
            }
        }
        self.request_help(window);
        self.update_cursor(window);
        self.update_arrows(window);
        moves
    }

    /// One step of the way to the next row. True at the end.
    fn scroll(&mut self, window: &mut Window) -> bool {
        self.scroll_progress += 1;
        let way = |step| self.row_height * step / SCROLL_FRAMES;
        let step = way(self.scroll_progress) - way(self.scroll_progress - 1);
        window.oy += step * self.scroll_dir;
        self.update_arrows(window);
        if self.scroll_progress < SCROLL_FRAMES {
            return false;
        }
        self.scroll_dir = 0;
        self.scroll_progress = 0;
        self.request_help(window);
        self.update_cursor(window);
        true
    }

    /// What the keys do. All of them count that are pressed at once.
    fn move_cursor(&mut self, window: &Window, input: &Input) -> i32 {
        let (columns, last) = (self.column_max, self.item_max - 1);
        let is_single = columns == 1;
        let page = self.page_row_max(window);
        let mut moves = 0;

        // A key that is held only goes around in an endless list
        let next = (self.index + columns) % self.item_max;
        let is_wanted = input.is_triggered(Button::Down)
            || input.is_triggered(Button::ScrollDown)
            || (input.is_repeated(Button::Down) && (self.endless_scrolling || next > self.index));
        if is_wanted && (self.index < self.item_max - columns || is_single) {
            self.index = next;
            moves += 1;
        }
        let next = (self.index - columns + self.item_max) % self.item_max;
        let is_wanted = input.is_triggered(Button::Up)
            || input.is_triggered(Button::ScrollUp)
            || (input.is_repeated(Button::Up) && (self.endless_scrolling || next < self.index));
        if is_wanted && (self.index >= columns || is_single) {
            self.index = next;
            moves += 1;
        }

        if is_single && input.is_repeated(Button::PageDown) && self.index < last {
            self.index = (self.index + page).min(last);
            moves += 1;
        }
        if is_single && input.is_repeated(Button::PageUp) && self.index > 0 {
            self.index = (self.index - page).max(0);
            moves += 1;
        }
        let has_sides = columns >= self.min_columns_for_sides;
        if has_sides && input.is_repeated(Button::Right) && self.index < last {
            self.index += 1;
            moves += 1;
        }
        if has_sides && input.is_repeated(Button::Left) && self.index > 0 {
            self.index -= 1;
            moves += 1;
        }
        moves
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testing::game;

    /// A window with this many rows
    fn list(item_max: i32, rows: i32) -> (Selectable, Window) {
        let mut window = Window::new(&game(vec![]), 0, 0, 100, rows * 16 + 16);
        let mut list = Selectable::new(item_max);
        list.set_index(&mut window, 0);
        (list, window)
    }

    fn press((list, window): &mut (Selectable, Window), button: Button) -> bool {
        let mut input = Input::default();
        input.update(&[button]);
        list.update(window, &input) > 0
    }

    #[test]
    fn the_cursor_goes_around() {
        let mut list = list(3, 3);
        assert!(press(&mut list, Button::Up));
        assert_eq!(list.0.index, 2);
        assert!(press(&mut list, Button::Down));
        assert_eq!(list.0.index, 0);
        assert!(press(&mut list, Button::PageDown));
        assert_eq!(list.0.index, 2);
        assert!(!press(&mut list, Button::PageDown));
        assert!(!press(&mut list, Button::Decision));
        list.0.index = -1;
        assert!(!press(&mut list, Button::Down));
    }

    #[test]
    fn a_long_list_scrolls_for_some_frames() {
        let mut list = list(9, 2);
        assert!(press(&mut list, Button::Down));
        assert_eq!(list.0.take_help(), Some(1));
        assert!(press(&mut list, Button::Down));
        assert_eq!((list.0.index, list.0.take_help(), list.1.oy), (2, None, 0));
        let moves = [(); 4].map(|()| {
            let moved = press(&mut list, Button::Down);
            (moved, list.1.oy)
        });
        let expected = [(false, 4), (false, 8), (false, 12), (true, 16)];
        assert_eq!(moves, expected);
        assert_eq!((list.0.index, list.0.take_help()), (3, Some(2)));
        assert_eq!(list.1.cursor_rect, Rect::new(-4, 16, 92, 16));
    }

    #[test]
    fn columns() {
        let (mut list, mut window) = list(5, 3);
        list.column_max = 2;
        assert_eq!(list.row_max(), 3);
        assert_eq!(list.item_rect(&window, 3), Rect::new(50, 18, 34, 12));
        list.set_index(&mut window, 1);
        let mut list = (list, window);
        assert!(press(&mut list, Button::Right));
        assert_eq!(list.0.index, 2);
        assert!(press(&mut list, Button::Down));
        assert_eq!(list.0.index, 4);
        // The last row does not go on to the first one
        assert!(!press(&mut list, Button::Down));
        assert!(press(&mut list, Button::Left));
        assert!(press(&mut list, Button::Up));
        assert_eq!(list.0.index, 1);
        assert_eq!(list.1.cursor_rect, Rect::new(46, 0, 42, 16));
        assert!(!press(&mut list, Button::PageDown));
    }
}
