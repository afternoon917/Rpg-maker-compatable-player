//! Buttons and how long they are pressed: `src/input.cpp`.

use super::game::Game;
use super::input_source::LogSource;
use super::keys::KeySet;

/// `Input::InputButton`. The names in a replay log are [`Button::NAMES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    Decision,
    Cancel,
    Shift,
    N0,
    N1,
    N2,
    N3,
    N4,
    N5,
    N6,
    N7,
    N8,
    N9,
    Plus,
    Minus,
    Multiply,
    Divide,
    Period,
    DebugMenu,
    DebugThrough,
    DebugSave,
    DebugAbortEvent,
    DebugMessageFastForward,
    SettingsMenu,
    ToggleFps,
    TakeScreenshot,
    ShowLog,
    Reset,
    PageUp,
    PageDown,
    MouseLeft,
    MouseRight,
    MouseMiddle,
    ScrollUp,
    ScrollDown,
    FastForwardA,
    FastForwardB,
    ToggleFullscreen,
    ToggleZoom,
}

pub const BUTTON_COUNT: usize = Button::NAMES.len();

impl Button {
    /// In the order of the enum, all of them
    pub const ALL: [Button; BUTTON_COUNT] = {
        use Button::*;
        [
            Up,
            Down,
            Left,
            Right,
            Decision,
            Cancel,
            Shift,
            N0,
            N1,
            N2,
            N3,
            N4,
            N5,
            N6,
            N7,
            N8,
            N9,
            Plus,
            Minus,
            Multiply,
            Divide,
            Period,
            DebugMenu,
            DebugThrough,
            DebugSave,
            DebugAbortEvent,
            DebugMessageFastForward,
            SettingsMenu,
            ToggleFps,
            TakeScreenshot,
            ShowLog,
            Reset,
            PageUp,
            PageDown,
            MouseLeft,
            MouseRight,
            MouseMiddle,
            ScrollUp,
            ScrollDown,
            FastForwardA,
            FastForwardB,
            ToggleFullscreen,
            ToggleZoom,
        ]
    };

    /// The names in replay logs, in the same order
    pub const NAMES: [&'static str; 43] = [
        "UP",
        "DOWN",
        "LEFT",
        "RIGHT",
        "DECISION",
        "CANCEL",
        "SHIFT",
        "N0",
        "N1",
        "N2",
        "N3",
        "N4",
        "N5",
        "N6",
        "N7",
        "N8",
        "N9",
        "PLUS",
        "MINUS",
        "MULTIPLY",
        "DIVIDE",
        "PERIOD",
        "DEBUG_MENU",
        "DEBUG_THROUGH",
        "DEBUG_SAVE",
        "DEBUG_ABORT_EVENT",
        "DEBUG_MESSAGE_FAST_FORWARD",
        "SETTINGS_MENU",
        "TOGGLE_FPS",
        "TAKE_SCREENSHOT",
        "SHOW_LOG",
        "RESET",
        "PAGE_UP",
        "PAGE_DOWN",
        "MOUSE_LEFT",
        "MOUSE_RIGHT",
        "MOUSE_MIDDLE",
        "SCROLL_UP",
        "SCROLL_DOWN",
        "FAST_FORWARD_A",
        "FAST_FORWARD_B",
        "TOGGLE_FULLSCREEN",
        "TOGGLE_ZOOM",
    ];

    /// `IsSystemButton`: buttons of the program. They count in every picture and not only in
    /// every frame of the game, and the game never asks for them.
    pub fn is_system(self) -> bool {
        use Button::*;
        matches!(
            self,
            ToggleFps | TakeScreenshot | ShowLog | ToggleZoom | FastForwardA | FastForwardB
        )
    }
}

pub struct Input {
    /// Frames since each button was pressed, 0 if it is not
    press_time: [i32; BUTTON_COUNT],
    /// Until the next frame nothing counts as triggered.
    triggers_reset: bool,
    /// Direction as on a number block, 0 without one
    pub dir4: i32,
    pub dir8: i32,
    /// The buttons that the player holds down. The app sets them before each frame.
    pub held: Vec<Button>,
    /// The keys behind them. A replay log has none.
    pub keys: KeySet,
    /// Where the screen was touched last, in pixels of the game
    pub mouse: (i32, i32),
    /// `GetMousePosition`: the same as of the last `Update`. The first frame of a scene has none.
    pub mouse_position: (i32, i32),
    /// The keys of this frame (`GetAllRawPressed`), for the settings that bind keys and for
    /// patches
    pub raw_pressed: KeySet,
    /// Those that were not down in the frame before (`GetAllRawTriggered`)
    pub raw_triggered: KeySet,
    /// Those that were let go since then (`GetAllRawReleased`)
    pub raw_released: KeySet,
    /// The replay log, in the place of `held`
    pub source: Option<LogSource>,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            press_time: [0; BUTTON_COUNT],
            triggers_reset: false,
            dir4: 0,
            dir8: 0,
            held: Vec::new(),
            keys: KeySet::default(),
            mouse: (0, 0),
            mouse_position: (0, 0),
            raw_pressed: KeySet::default(),
            raw_triggered: KeySet::default(),
            raw_released: KeySet::default(),
            source: None,
        }
    }
}

/// `Input::Update`: the buttons of the replay log or those that are held.
pub fn update(game: &mut Game) {
    let Some(source) = &mut game.input.source else {
        let held = std::mem::take(&mut game.input.held);
        game.input.update(&held);
        game.input.held = held;
        return;
    };
    let counter = (game.objects_ready).then_some(game.system.data.frame_count);
    let pressed = source.update(counter).to_vec();
    game.exit_flag |= source.is_over();
    game.input.update(&pressed);
}

impl Input {
    /// One frame with these buttons down (`Input::Update` after the source).
    pub fn update(&mut self, pressed: &[Button]) {
        self.update_raw_keys();
        self.triggers_reset = false;
        for button in Button::ALL {
            self.update_button(button, pressed.contains(&button));
        }

        let time = |button: Button| self.press_time[button as usize];
        let (up, down) = (time(Button::Up), time(Button::Down));
        let (left, right) = (time(Button::Left), time(Button::Right));
        self.dir4 = 0;
        self.dir8 = 0;
        if (down > 0 && up > 0) || (left > 0 && right > 0) {
            return;
        }
        // The one that was pressed last
        self.dir4 = [(2, down), (4, left), (6, right), (8, up)]
            .into_iter()
            .filter(|(_, time)| *time > 0)
            .min_by_key(|(_, time)| *time)
            .map_or(0, |(direction, _)| direction);
        self.dir8 = match (up > 0, down > 0, left > 0, right > 0) {
            (true, _, _, true) => 9,
            (true, _, true, _) => 7,
            (_, true, _, true) => 3,
            (_, true, true, _) => 1,
            _ => self.dir4,
        };
    }

    fn update_raw_keys(&mut self) {
        self.raw_triggered = self.keys.without(&self.raw_pressed);
        self.raw_released = self.raw_pressed.without(&self.keys);
        self.raw_pressed.clone_from(&self.keys);
        self.mouse_position = self.mouse;
    }

    fn update_button(&mut self, button: Button, is_pressed: bool) {
        let time = &mut self.press_time[button as usize];
        *time = if is_pressed { *time + 1 } else { 0 };
    }

    /// `UpdateSystem`: for a picture without a frame of the game. A replay log does not have
    /// these buttons.
    pub fn update_system(&mut self) {
        if self.source.is_some() {
            return;
        }
        for button in Button::ALL.into_iter().filter(|button| button.is_system()) {
            self.update_button(button, self.held.contains(&button));
        }
    }

    /// `ResetKeys`: a button that is still down counts as pressed again.
    pub fn reset(&mut self) {
        self.press_time = [0; BUTTON_COUNT];
        self.dir4 = 0;
        self.dir8 = 0;
        self.held.clear();
    }

    pub fn is_pressed(&self, button: Button) -> bool {
        self.press_time[button as usize] > 0
    }

    /// Pressed since this frame
    pub fn is_triggered(&self, button: Button) -> bool {
        self.press_time[button as usize] == 1 && !self.triggers_reset
    }

    /// `ResetTriggerKeys`: for the rest of the frame no button is triggered. They are still
    /// pressed and repeated.
    pub fn reset_trigger_keys(&mut self) {
        self.triggers_reset = true;
    }

    /// Triggered, and again every 4 frames when held for longer
    pub fn is_repeated(&self, button: Button) -> bool {
        let time = self.press_time[button as usize];
        time == 1 || (time >= 23 && time % 4 == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_buttons_are_in_order() {
        assert!(
            (0..)
                .zip(Button::ALL)
                .all(|(at, button)| button as i32 == at)
        );
    }
}
