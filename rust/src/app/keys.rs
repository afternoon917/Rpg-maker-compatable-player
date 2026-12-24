//! Keys of keyboards, game pads and touches, and the buttons they stand for:
//! `src/keys.h` and `src/input_buttons_desktop.cpp`.

use crate::engine::input::Button;

macro_rules! keys {
    ($($name:ident)*) => {
        /// `Input::Keys::InputKey`, with the names that `config.ini` has
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Key { $($name),* }

        impl Key {
            const ALL: &[Key] = &[$(Key::$name),*];
            const NAMES: &[&str] = &[$(stringify!($name)),*];
        }
    };
}

keys! {
    BACKSPACE TAB CLEAR RETURN PAUSE ESCAPE SPACE PGUP PGDN ENDS HOME LEFT UP RIGHT DOWN
    SNAPSHOT INSERT DEL SHIFT LSHIFT RSHIFT CTRL LCTRL RCTRL ALT LALT RALT
    N0 N1 N2 N3 N4 N5 N6 N7 N8 N9 A B C D E F G H I J K L M N O P Q R S T U V W X Y Z
    LOS ROS MENU KP0 KP1 KP2 KP3 KP4 KP5 KP6 KP7 KP8 KP9
    KP_MULTIPLY KP_ADD KP_SUBTRACT KP_PERIOD KP_DIVIDE COMMA PERIOD SLASH
    F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 CAPS_LOCK NUM_LOCK SCROLL_LOCK AC_BACK SELECT
    LEFT_BRACKET RIGHT_BRACKET BACKSLASH SEMICOLON APOSTROPH
    JOY_DPAD_UP JOY_DPAD_DOWN JOY_DPAD_LEFT JOY_DPAD_RIGHT
    JOY_A JOY_B JOY_C JOY_X JOY_Y JOY_Z JOY_BACK JOY_GUIDE JOY_START JOY_TOUCH
    JOY_LSTICK JOY_RSTICK JOY_SHOULDER_LEFT JOY_SHOULDER_RIGHT
    JOY_REAR_LEFT_1 JOY_REAR_LEFT_2 JOY_REAR_RIGHT_1 JOY_REAR_RIGHT_2 JOY_OTHER_1
    JOY_LSTICK_LEFT JOY_LSTICK_RIGHT JOY_LSTICK_DOWN JOY_LSTICK_UP
    JOY_RSTICK_LEFT JOY_RSTICK_RIGHT JOY_RSTICK_DOWN JOY_RSTICK_UP
    JOY_RSTICK_UP_RIGHT JOY_RSTICK_UP_LEFT JOY_RSTICK_DOWN_LEFT JOY_RSTICK_DOWN_RIGHT
    JOY_LTRIGGER_SOFT JOY_LTRIGGER_FULL JOY_RTRIGGER_SOFT JOY_RTRIGGER_FULL
    ONE_FINGER TWO_FINGERS THREE_FINGERS FOUR_FINGERS FIVE_FINGERS
}

impl Key {
    pub const COUNT: usize = Self::NAMES.len();

    fn by_name(name: &str) -> Option<Self> {
        let index = Self::NAMES.iter().position(|known| *known == name)?;
        Some(Self::ALL[index])
    }
}

/// The keys of every button (`GetDefaultButtonMappings`).
#[rustfmt::skip]
const DEFAULT: &[(Button, &[Key])] = {
    use Button as B;
    use Key::*;
    &[
        (B::Up, &[UP, K, KP8, W, JOY_DPAD_UP, JOY_LSTICK_UP]),
        (B::Down, &[DOWN, J, KP2, S, JOY_DPAD_DOWN, JOY_LSTICK_DOWN]),
        (B::Left, &[LEFT, H, KP4, A, JOY_DPAD_LEFT, JOY_LSTICK_LEFT]),
        (B::Right, &[RIGHT, L, KP6, D, JOY_DPAD_RIGHT, JOY_LSTICK_RIGHT]),
        (B::Decision, &[Z, SPACE, RETURN, SELECT, JOY_A]),
        (B::Cancel, &[AC_BACK, X, C, V, B, N, ESCAPE, KP0, JOY_B, JOY_X]),
        (B::Shift, &[LSHIFT, RSHIFT, JOY_Y]),
        (B::N0, &[N0, KP0, JOY_LSTICK]),
        (B::N1, &[N1, KP1, JOY_RSTICK_DOWN_LEFT]),
        (B::N2, &[N2, KP2, JOY_RSTICK_DOWN]),
        (B::N3, &[N3, KP3, JOY_RSTICK_DOWN_RIGHT]),
        (B::N4, &[N4, KP4, JOY_RSTICK_LEFT]),
        (B::N5, &[N5, KP5, JOY_RSTICK]),
        (B::N6, &[N6, KP6, JOY_RSTICK_RIGHT]),
        (B::N7, &[N7, KP7, JOY_RSTICK_UP_LEFT]),
        (B::N8, &[N8, KP8, JOY_RSTICK_UP]),
        (B::N9, &[N9, KP9, JOY_RSTICK_UP_RIGHT]),
        (B::Plus, &[KP_ADD, RIGHT_BRACKET, JOY_REAR_RIGHT_1]),
        (B::Minus, &[KP_SUBTRACT, APOSTROPH, JOY_REAR_RIGHT_2]),
        (B::Multiply, &[KP_MULTIPLY, LEFT_BRACKET, JOY_REAR_LEFT_1]),
        (B::Divide, &[KP_DIVIDE, SEMICOLON, JOY_REAR_LEFT_2]),
        (B::Period, &[KP_PERIOD, PERIOD]),
        (B::SettingsMenu, &[F1, JOY_START]),
        (B::DebugMenu, &[F9]),
        (B::DebugThrough, &[LCTRL, RCTRL]),
        (B::DebugSave, &[F11]),
        (B::DebugAbortEvent, &[F10, JOY_SHOULDER_LEFT]),
        (B::DebugMessageFastForward, &[RSHIFT]),
        (B::TakeScreenshot, &[F7]),
        (B::ToggleFps, &[F2, JOY_SHOULDER_RIGHT]),
        (B::ShowLog, &[F3]),
        (B::ToggleFullscreen, &[F4]),
        (B::ToggleZoom, &[F5]),
        (B::PageUp, &[PGUP]),
        (B::PageDown, &[PGDN]),
        (B::Reset, &[F12, JOY_BACK]),
        (B::FastForwardA, &[F, JOY_RTRIGGER_SOFT]),
        (B::FastForwardB, &[G, JOY_RTRIGGER_FULL]),
        (B::MouseLeft, &[ONE_FINGER]),
        (B::MouseRight, &[TWO_FINGERS]),
        (B::MouseMiddle, &[THREE_FINGERS]),
    ]
};

/// Which button each key is. A key can be more than one, and a button can have several keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping(Vec<(Button, Key)>);

impl Default for Mapping {
    fn default() -> Self {
        let mut pairs = Vec::new();
        for (button, keys) in DEFAULT {
            pairs.extend(keys.iter().map(|key| (*button, *key)));
        }
        Self(pairs)
    }
}

impl Mapping {
    /// Gives `button` other keys: their names with commas between them, as in `config.ini`.
    /// Without any the button is gone, but not one that the player needs.
    pub fn set(&mut self, button: Button, names: &str) {
        let keys = names.split(',').filter_map(Key::by_name);
        let keys: Vec<_> = keys.map(|key| (button, key)).collect();
        if keys.is_empty() && is_protected(button) {
            return;
        }
        self.0.retain(|(other, _)| *other != button);
        self.0.extend(keys);
    }

    /// The buttons of the keys that are down
    pub fn buttons(&self, keys: &KeySet) -> Vec<Button> {
        let pressed = self.0.iter().filter(|(_, key)| keys.contains(*key));
        pressed.map(|(button, _)| *button).collect()
    }
}

/// `IsProtectedButton`: without a key for it the program cannot be used.
fn is_protected(button: Button) -> bool {
    use Button::*;
    matches!(
        button,
        Up | Down | Left | Right | Decision | Cancel | SettingsMenu
    )
}

/// The keys that are down
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeySet([bool; Key::COUNT]);

impl Default for KeySet {
    fn default() -> Self {
        Self([false; Key::COUNT])
    }
}

impl KeySet {
    pub fn contains(&self, key: Key) -> bool {
        self.0[key as usize]
    }

    pub fn set(&mut self, key: Key, is_down: bool) {
        self.0[key as usize] = is_down;
    }

    pub fn swap(&mut self, one: Key, other: Key) {
        self.0.swap(one as usize, other as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_belong_to_their_keys() {
        for (key, name) in Key::ALL.iter().zip(Key::NAMES) {
            assert_eq!(format!("{key:?}"), *name);
            assert_eq!(Key::by_name(name), Some(*key));
        }
        assert_eq!(Key::ALL.len(), Key::COUNT);
    }

    #[test]
    fn several_keys_are_one_button() {
        let mapping = Mapping::default();
        let buttons = |keys: &[Key]| {
            let mut set = KeySet::default();
            keys.iter().for_each(|key| set.set(*key, true));
            mapping.buttons(&set)
        };
        assert_eq!(buttons(&[Key::SPACE]), [Button::Decision]);
        assert_eq!(buttons(&[Key::B]), [Button::Cancel]);
        assert_eq!(buttons(&[Key::KP8]), [Button::Up, Button::N8]);
        assert_eq!(buttons(&[]), []);
        assert_eq!(
            buttons(&[Key::F, Key::G]),
            [Button::FastForwardA, Button::FastForwardB]
        );
    }

    #[test]
    fn keys_of_the_player() {
        let mut mapping = Mapping::default();
        mapping.set(Button::Decision, "Q,NOTHING,JOY_Z");
        mapping.set(Button::Cancel, "NOTHING");
        mapping.set(Button::Shift, "");
        let mut set = KeySet::default();
        for key in [Key::Q, Key::SPACE, Key::ESCAPE, Key::LSHIFT] {
            set.set(key, true);
        }
        let buttons = mapping.buttons(&set);
        assert_eq!(buttons, [Button::Cancel, Button::Decision]);
    }
}
