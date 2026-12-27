//! The debug menu: `src/scene_debug.cpp`.
//!
//! What it shows is a stack of views ([`Ui`]): the main menu, the ranges of a list, the entries
//! of a range, inputs of numbers and the windows for strings, pictures and events. The window on
//! the left has the menu or the ranges, the one on the right what the cursor on the left stands
//! for. [`views`] opens and leaves the views, [`range`] fills both windows, [`choose`] says what
//! the decision key leads to and [`actions`] does it.

mod actions;
mod choose;
mod range;
pub mod states;
mod views;

use self::states::ParallelStates;
use super::game::Game;
use super::input::Button;
use super::scene::SceneKind;
use super::scene_menu::{MENU_HEIGHT, MENU_WIDTH};
use super::scene_state::Scene;
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::window::{ARROW_FRAMES, Window};
use super::view::window_command::WindowCommand;
use super::view::window_debug_picture::WindowDebugPicture;
use super::view::window_interpreter::WindowInterpreter;
use super::view::window_stringview::WindowStringView;
use super::view::window_varlist::{Mode as ListMode, WindowVarList};
use super::window_number_input::WindowNumberInput;

/// Width of the left window
const RANGE_WIDTH: i32 = 96;
const RANGE_HEIGHT: i32 = 176;

/// `Scene_Debug::Mode`: the entry of the main menu
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Main,
    Save,
    Load,
    Switch,
    Variable,
    Gold,
    Item,
    Battle,
    Map,
    FullHeal,
    Level,
    MoveSpeed,
    CallCommonEvent,
    CallMapEvent,
    CallBattleEvent,
    String,
    PictureTool,
    Interpreter,
    OpenMenu,
}

/// The entries in their order; the first one has the number 1.
const MENU: [Mode; 18] = {
    use Mode::*;
    [
        Save,
        Load,
        Switch,
        Variable,
        Gold,
        Item,
        Battle,
        Map,
        FullHeal,
        Level,
        MoveSpeed,
        CallCommonEvent,
        CallMapEvent,
        CallBattleEvent,
        String,
        PictureTool,
        Interpreter,
        OpenMenu,
    ]
};

/// Where the cursor was in an entry
#[derive(Clone, Copy, Debug, Default)]
pub struct Position {
    range_index: i32,
    range_page: i32,
    /// Entry in the range
    entry: i32,
}

/// One for each mode. They stay after the scene, until a map scene starts
/// (`ResetPrevIndices`).
pub type Positions = [Position; MENU.len() + 1];

/// `UiMode`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Ui {
    #[default]
    Main,
    RangeList,
    VarList,
    NumberInput,
    StringView,
    Interpreter,
    Picture,
}

#[derive(Clone, Copy, Debug, Default)]
struct Level {
    ui: Ui,
    /// What was chosen there, or the number that was typed
    value: i32,
}

pub struct SceneDebug {
    mode: Mode,
    range_page: i32,
    range_index: i32,
    /// Those above `top` keep their values, which the input of a position uses again.
    stack: [Level; 8],
    top: usize,
    arrow_frame: i32,
    /// The parallel events, taken when the list of events is opened for the first time
    states: Option<ParallelStates>,
    range: WindowCommand,
    list: WindowVarList,
    number: WindowNumberInput,
    /// Nothing opens this window. But its cursor moves with the keys, and is heard, until a view
    /// is left for the first time.
    choices: WindowCommand,
    string_view: WindowStringView,
    interpreter: WindowInterpreter,
    picture: WindowDebugPicture,
}

impl SceneDebug {
    pub fn start(game: &mut Game) -> Self {
        let (menu_x, menu_y) = game.env.menu_offset;
        let commands = vec![String::new(); 10];
        let mut range = WindowCommand::new(game, commands, Some(RANGE_WIDTH), None);
        range.window.x = menu_x;
        range.window.y = menu_y + (MENU_HEIGHT - RANGE_HEIGHT) / 2;
        let y = range.window.y;

        let mut list = WindowVarList::new(game, menu_x + RANGE_WIDTH, y);
        list.window.visible = false;
        list.list.set_index(&mut list.window, -1);
        list.update_list(game, 1);

        let digits = game.variables.max_digits() as i32 + 1;
        let mut number = WindowNumberInput::new_at(
            game,
            menu_x + 160 - digits * 6 - 8,
            menu_y + 104,
            digits * 12 + 16,
            32,
        );
        number.window.visible = false;
        number.window.opacity = 255;
        number.set_show_operator(true);

        let mut choices = WindowCommand::new(game, vec![String::new(); 2], None, None);
        choices.window.visible = false;

        let mut string_view = WindowStringView::new(game, menu_x + 15, menu_y + 16);
        string_view.window.visible = false;
        let text = &mut string_view;
        text.list.set_index(&mut text.window, -1);

        let mut interpreter = WindowInterpreter::new(game, menu_x + RANGE_WIDTH, y);
        interpreter.window.visible = false;
        (interpreter.list).set_index(&mut interpreter.window, -1);

        let mut picture = WindowDebugPicture::new(
            game,
            menu_x + 20,
            menu_y + 16,
            MENU_WIDTH - 40,
            MENU_HEIGHT - 32,
        );
        picture.window.visible = false;

        let mut this = Self {
            mode: Mode::Main,
            range_page: 0,
            range_index: 0,
            stack: Default::default(),
            top: 0,
            arrow_frame: 0,
            states: None,
            range,
            list,
            number,
            choices,
            string_view,
            interpreter,
            picture,
        };
        this.setup_range_list(game);
        this.range.window.active = true;
        this.list.window.active = false;
        this.string_view.window.active = false;
        this.interpreter.window.active = false;
        this.update_range_window(game);
        this.refresh_detail(game);
        this
    }

    /// `GetStackSize`
    fn depth(&self) -> usize {
        self.top + 1
    }

    /// `GetFrame(n).value`: of the view `n` below the one on top
    fn value_below(&self, n: usize) -> i32 {
        self.stack[self.top.saturating_sub(n)].value
    }

    /// The value of a view above the one on top, which may be opened next
    fn value_above(&mut self, n: usize) -> &mut i32 {
        let at = (self.top + n).min(self.stack.len() - 1);
        &mut self.stack[at].value
    }

    fn list_mode(&self) -> ListMode {
        match self.mode {
            Mode::Switch => ListMode::Switch,
            Mode::Variable => ListMode::Variable,
            Mode::Item => ListMode::Item,
            Mode::Battle => ListMode::Troop,
            Mode::Map => ListMode::Map,
            Mode::FullHeal => ListMode::Heal,
            Mode::Level => ListMode::Level,
            Mode::CallCommonEvent => ListMode::CommonEvent,
            Mode::CallMapEvent => ListMode::MapEvent,
            Mode::String => ListMode::String,
            Mode::PictureTool => ListMode::Picture,
            _ => ListMode::None,
        }
    }

    /// `GetSelectedIndexFromRange`: the ID of the first entry of a range of a list of this kind
    fn first_id(&self, kind: ListMode, page: i32, index: i32) -> i32 {
        if self.mode == Mode::Interpreter {
            return page * 10 + index + 1;
        }
        let count = match kind {
            ListMode::None => 10,
            _ => self.list.item_count(),
        };
        let per_page = count * 10;
        page.wrapping_mul(per_page)
            .wrapping_add(index.wrapping_mul(count))
            .wrapping_add(1)
    }

    fn selected_id(&self) -> i32 {
        self.first_id(self.list_mode(), self.range_page, self.range_index)
    }

    /// `RestoreRangeSelectionFromSelectedValue`. The original means to treat the list of events
    /// differently, but goes on to the general case.
    fn restore_range(&mut self, value: i32) {
        let count = match self.list_mode() {
            ListMode::None => 10,
            _ => self.list.item_count(),
        };
        self.range_index = value % (count * 10) / count;
        self.range_page = value / (count * 10);
    }

    fn set_range_index(&mut self, index: i32) {
        self.range.list.set_index(&mut self.range.window, index);
    }

    /// `SetupUiRangeList`
    fn setup_range_list(&mut self, game: &mut Game) {
        let position = game.debug_positions[self.mode as usize];
        self.range_index = position.range_index;
        self.range_page = position.range_page;
        self.list.set_mode(game, self.list_mode());
        self.update_detail(game);
        self.set_range_index(self.range_index);
    }

    /// `UpdateFrameValueFromUi`, before a key leaves the view or chooses in it
    fn remember(&mut self, game: &mut Game) {
        let selected = self.selected_id();
        let position = &mut game.debug_positions[self.mode as usize];
        let level = &mut self.stack[self.top];
        match level.ui {
            Ui::Main | Ui::RangeList => {
                position.range_index = self.range_index;
                position.range_page = self.range_page;
                if level.ui == Ui::RangeList {
                    level.value = selected.wrapping_sub(1);
                }
            }
            Ui::VarList => {
                position.entry = self.list.item_index();
                level.value = selected.wrapping_add(position.entry);
            }
            Ui::NumberInput => level.value = self.number.number(),
            Ui::StringView => level.value = self.string_view.list.index,
            Ui::Interpreter => {
                position.entry = self.interpreter.list.index;
                level.value = selected.wrapping_add(position.entry);
            }
            Ui::Picture => {}
        }
    }

    fn cancel(&mut self, game: &mut Game) {
        self.remember(game);
        system::se_play_system(game, Sfx::Cancel);
        self.pop(game);
    }

    fn decide(&mut self, game: &mut Game) {
        self.remember(game);
        if self.mode == Mode::Main {
            let index = self.range.list.index;
            let number = index.wrapping_add(self.range_page * 10);
            let next = usize::try_from(number).ok().and_then(|n| MENU.get(n));
            if let Some(&next) = next {
                if self.is_range_enabled(index) {
                    system::se_play_system(game, Sfx::Decision);
                    self.mode = next;
                } else {
                    system::se_play_system(game, Sfx::Buzzer);
                }
            }
        }

        let depth = self.depth();
        let Level { ui, value } = self.stack[self.top];
        if ui == Ui::RangeList && !self.is_range_enabled(self.range.list.index) {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        }
        self.choose(game, depth, value);
        game.map.set_need_refresh(true);
    }

    fn is_range_enabled(&self, index: i32) -> bool {
        usize::try_from(index).is_ok_and(|index| self.range.is_enabled(index))
    }

    /// Left and right go through the pages.
    fn turn_page(&mut self, game: &mut Game, forward: bool) {
        let previous = self.range_page;
        let last = self.last_page(game);
        self.range_page = match forward {
            true if self.range_page < last => self.range_page + 1,
            true => 0,
            false if self.range_page > 0 => self.range_page - 1,
            false => last,
        };
        if self.range_page != previous {
            self.redraw(game);
            system::se_play_system(game, Sfx::Cursor);
        }
    }

    fn redraw(&mut self, game: &mut Game) {
        self.update_detail(game);
        self.refresh_detail(game);
        self.update_range_window(game);
    }

    fn update_arrows(&mut self, game: &Game) {
        let is_left = self.range_page > 0;
        let is_right = self.range_page < self.last_page(game);
        if is_left || is_right {
            self.arrow_frame = (self.arrow_frame + 1) % (ARROW_FRAMES * 2);
        }
        let is_visible = self.arrow_frame < ARROW_FRAMES;
        self.range.window.left_arrow = is_left && is_visible;
        self.range.window.right_arrow = is_right && is_visible;
    }
}

impl Scene for SceneDebug {
    fn update(&mut self, game: &mut Game) {
        self.range.update(game);
        if self.range_index != self.range.list.index {
            self.range_index = self.range.list.index;
            self.update_detail(game);
            self.refresh_detail(game);
        }
        self.list.update(game);
        if self.string_view.window.active {
            self.string_view.update(game);
        }
        if self.number.window.active {
            let changes = self.number.update(game);
            system::play_cursor_moves(game, changes);
        }
        if self.choices.window.active {
            self.choices.update(game);
        }
        if self.interpreter.window.active {
            self.interpreter.update(game);
        }

        let is_listing = self.range.window.active;
        if game.input.is_triggered(Button::Cancel) {
            self.cancel(game);
        } else if game.input.is_triggered(Button::Decision) {
            // Both ways of the original end with the arrows
            self.decide(game);
        } else if is_listing && game.input.is_repeated(Button::Right) {
            self.turn_page(game, true);
        } else if is_listing && game.input.is_repeated(Button::Left) {
            self.turn_page(game, false);
        } else if is_listing && game.input.is_triggered(Button::Shift) && self.mode == Mode::String
        {
            self.list.show_detail = !self.list.show_detail;
            self.redraw(game);
            system::se_play_system(game, Sfx::Cursor);
        }
        self.update_arrows(game);
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [
            &self.range.window,
            &self.list.window,
            &self.number.window,
            &self.string_view.window,
            &self.interpreter.window,
            &self.interpreter.flags_window,
            &self.picture.window,
        ];
        windows.get(index).copied()
    }

    fn transition_in(&mut self, game: &mut Game, _previous: SceneKind) {
        transition::init_show(game, Type::CutIn, None);
    }

    fn transition_out(&mut self, game: &mut Game, _next: SceneKind) {
        transition::init_erase(game, Type::CutOut, None);
    }
}
