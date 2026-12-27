//! Keys of keyboards, game pads and touches, and the buttons they stand for: `src/keys.h`,
//! `src/input_buttons_desktop.cpp` and `src/platform/libretro/input_buttons.cpp`.

use super::input::Button;
use super::player_settings::Ui;

macro_rules! keys {
    ($($name:ident)*) => {
        /// `Input::Keys::InputKey`, with the names that `config.ini` has
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Key { $($name),* }

        impl Key {
            pub(super) const ALL: &[Key] = &[$(Key::$name),*];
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
    JOY_REAR_LEFT_1 JOY_REAR_LEFT_2 JOY_REAR_RIGHT_1 JOY_REAR_RIGHT_2
    JOY_OTHER_0 JOY_OTHER_1 JOY_OTHER_2 JOY_OTHER_3 JOY_OTHER_4 JOY_OTHER_5 JOY_OTHER_6
    JOY_OTHER_7 JOY_OTHER_8 JOY_OTHER_9 JOY_OTHER_10 JOY_OTHER_11 JOY_OTHER_12 JOY_OTHER_13
    JOY_OTHER_14 JOY_OTHER_15 JOY_OTHER_16 JOY_OTHER_17 JOY_OTHER_18 JOY_OTHER_19
    JOY_OTHER_20 JOY_OTHER_21 JOY_OTHER_22 JOY_OTHER_23
    JOY_LSTICK_LEFT JOY_LSTICK_RIGHT JOY_LSTICK_DOWN JOY_LSTICK_UP
    JOY_RSTICK_LEFT JOY_RSTICK_RIGHT JOY_RSTICK_DOWN JOY_RSTICK_UP
    JOY_RSTICK_UP_RIGHT JOY_RSTICK_UP_LEFT JOY_RSTICK_DOWN_LEFT JOY_RSTICK_DOWN_RIGHT
    JOY_LTRIGGER_SOFT JOY_LTRIGGER_FULL JOY_RTRIGGER_SOFT JOY_RTRIGGER_FULL
    ONE_FINGER TWO_FINGERS THREE_FINGERS FOUR_FINGERS FIVE_FINGERS
}

impl Key {
    pub const COUNT: usize = Self::NAMES.len();

    /// The name in `config.ini`
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// The name that the settings show (`GetInputKeyNames`)
    pub fn label(self, ui: Ui) -> &'static str {
        use Key::*;
        if ui == Ui::Android {
            return self.name();
        }
        match self {
            JOY_DPAD_UP => "D-Pad Up",
            JOY_DPAD_DOWN => "D-Pad Down",
            JOY_DPAD_LEFT => "D-Pad Left",
            JOY_DPAD_RIGHT => "D-Pad Right",
            JOY_A => "A",
            JOY_B => "B",
            JOY_X => "X",
            JOY_Y => "Y",
            JOY_SHOULDER_LEFT => "L",
            JOY_SHOULDER_RIGHT => "R",
            JOY_LTRIGGER_FULL => "L2",
            JOY_RTRIGGER_FULL => "R2",
            JOY_LSTICK => "L3",
            JOY_RSTICK => "R3",
            JOY_BACK => "Select",
            JOY_START => "Start",
            _ => self.name(),
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        let index = Self::NAMES.iter().position(|known| *known == name)?;
        Some(Self::ALL[index])
    }
}

/// The keys of every button (`GetDefaultButtonMappings`) in an app.
#[rustfmt::skip]
const ANDROID: &[(Button, &[Key])] = {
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

/// The same for libretro, which the headless original is built with: only a game pad.
#[rustfmt::skip]
const LIBRETRO: &[(Button, &[Key])] = {
    use Button as B;
    use Key::*;
    &[
        (B::Up, &[JOY_DPAD_UP, JOY_LSTICK_UP]),
        (B::Down, &[JOY_DPAD_DOWN, JOY_LSTICK_DOWN]),
        (B::Left, &[JOY_DPAD_LEFT, JOY_LSTICK_LEFT]),
        (B::Right, &[JOY_DPAD_RIGHT, JOY_LSTICK_RIGHT]),
        (B::Decision, &[JOY_A]),
        (B::Cancel, &[JOY_B, JOY_X]),
        (B::Shift, &[JOY_Y]),
        (B::N0, &[JOY_LSTICK]),
        (B::N1, &[JOY_RSTICK_DOWN_LEFT]),
        (B::N2, &[JOY_RSTICK_DOWN]),
        (B::N3, &[JOY_RSTICK_DOWN_RIGHT]),
        (B::N4, &[JOY_RSTICK_LEFT]),
        (B::N5, &[JOY_RSTICK]),
        (B::N6, &[JOY_RSTICK_RIGHT]),
        (B::N7, &[JOY_RSTICK_UP_LEFT]),
        (B::N8, &[JOY_RSTICK_UP]),
        (B::N9, &[JOY_RSTICK_UP_RIGHT]),
        (B::DebugMenu, &[JOY_LTRIGGER_FULL]),
        (B::DebugThrough, &[JOY_LTRIGGER_SOFT]),
        (B::DebugSave, &[JOY_SHOULDER_RIGHT]),
        (B::DebugAbortEvent, &[JOY_SHOULDER_LEFT]),
        (B::SettingsMenu, &[JOY_START]),
        (B::Reset, &[JOY_BACK]),
        (B::FastForwardA, &[JOY_RTRIGGER_SOFT]),
        (B::FastForwardB, &[JOY_RTRIGGER_FULL]),
    ]
};

/// Which button each key is. A key can be more than one, and a button can have several keys.
/// The pairs are in the order of the buttons and then of the keys, as `config.ini` has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping(Vec<(Button, Key)>);

impl Default for Mapping {
    fn default() -> Self {
        Self::of(Ui::default())
    }
}

impl Mapping {
    /// `GetDefaultButtonMappings`
    pub fn of(ui: Ui) -> Self {
        let mut mapping = Self(Vec::new());
        for (button, keys) in defaults(ui) {
            keys.iter().for_each(|key| {
                mapping.add(*button, *key);
            });
        }
        mapping
    }

    /// The keys of a button
    pub fn keys(&self, button: Button) -> impl Iterator<Item = Key> + '_ {
        let pairs = self.0.iter().filter(move |(other, _)| *other == button);
        pairs.map(|(_, key)| *key)
    }

    /// False if it was there already
    pub fn add(&mut self, button: Button, key: Key) -> bool {
        let place = |pair: &(Button, Key)| (pair.0 as usize, pair.1 as usize);
        match self.0.binary_search_by_key(&place(&(button, key)), place) {
            Ok(_) => false,
            Err(at) => {
                self.0.insert(at, (button, key));
                true
            }
        }
    }

    pub fn remove(&mut self, button: Button, key: Key) {
        self.0.retain(|pair| *pair != (button, key));
    }

    fn remove_all(&mut self, button: Button) {
        self.0.retain(|(other, _)| *other != button);
    }

    /// `ResetDefaultMapping`
    pub fn reset(&mut self, button: Button, ui: Ui) {
        self.remove_all(button);
        for key in Self::of(ui).keys(button) {
            self.add(button, key);
        }
    }

    /// Gives `button` other keys: their names with commas between them, as in `config.ini`.
    /// Without any name of a key it has none, also one that the player needs.
    pub fn set(&mut self, button: Button, names: &str) {
        self.remove_all(button);
        for key in names.split(',').filter_map(Key::by_name) {
            self.add(button, key);
        }
    }

    /// The buttons of the keys that are down
    pub fn buttons(&self, keys: &KeySet) -> Vec<Button> {
        let pressed = self.0.iter().filter(|(_, key)| keys.contains(*key));
        pressed.map(|(button, _)| *button).collect()
    }
}

fn defaults(ui: Ui) -> &'static [(Button, &'static [Key])] {
    match ui {
        Ui::Libretro => LIBRETRO,
        Ui::Android => ANDROID,
    }
}

/// `IsProtectedButton`: without a key for it the program cannot be used.
pub fn is_protected(button: Button) -> bool {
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

    /// How many keys are down
    pub fn count(&self) -> usize {
        self.0.iter().filter(|is_down| **is_down).count()
    }

    /// The keys that are down, in the order of `InputKey`
    pub fn iter(&self) -> impl Iterator<Item = Key> + '_ {
        Key::ALL.iter().copied().filter(|key| self.contains(*key))
    }

    /// The keys that are only down here and not in `others`
    pub fn without(&self, others: &KeySet) -> KeySet {
        KeySet(std::array::from_fn(|at| self.0[at] && !others.0[at]))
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
        let mapping = Mapping::of(Ui::Android);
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
        let mut mapping = Mapping::of(Ui::Android);
        mapping.set(Button::Decision, "Q,NOTHING,JOY_Z");
        mapping.set(Button::Cancel, "NOTHING");
        mapping.set(Button::Shift, "");
        let mut set = KeySet::default();
        for key in [Key::Q, Key::SPACE, Key::ESCAPE, Key::LSHIFT] {
            set.set(key, true);
        }
        let buttons = mapping.buttons(&set);
        assert_eq!(buttons, [Button::Decision]);

        mapping.reset(Button::Decision, Ui::Libretro);
        assert_eq!(
            mapping.keys(Button::Decision).collect::<Vec<_>>(),
            [Key::JOY_A]
        );
        assert!(!mapping.add(Button::Decision, Key::JOY_A));
        mapping.remove(Button::Decision, Key::JOY_A);
        assert_eq!(mapping.keys(Button::Decision).count(), 0);
    }
}
