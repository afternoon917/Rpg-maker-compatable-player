//! What the player does with keyboard, game pad and screen, as keys that are down:
//! `UpdateGamepad` and `UpdateTouch` of `src/input_source.cpp`.

use std::time::Duration;

use crate::engine::keys::{Key, KeySet};
use crate::engine::player_settings::InputSettings;

/// How far a stick or a trigger must be moved to count, of 1
const STICK_SENSIBILITY: f32 = 0.6;
const TRIGGER_SENSIBILITY: f32 = 0.2;
const TRIGGER_FULL: f32 = 0.9;

/// Fingers that are told apart
const FINGERS: usize = 5;

/// Position of a stick, each from -1 to 1, right and down are positive
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stick {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Default)]
pub struct Devices {
    /// The keys and buttons that are down, without what `pressed` adds
    pub keys: KeySet,
    pub left_stick: Stick,
    pub right_stick: Stick,
    /// From 0 to 1
    pub left_trigger: f32,
    pub right_trigger: f32,
    /// `mouse_pos`: where the screen was touched last, in pixels of the game. It is also set
    /// next to the picture, see [`super::layout::position_in_picture`].
    pub mouse: (i32, i32),
    fingers: [Finger; FINGERS],
}

#[derive(Clone, Copy, Debug, Default)]
struct Finger {
    /// While it touches the screen
    id: Option<u64>,
    begin: Duration,
    /// The last time it left the screen
    end: Option<Duration>,
}

impl Devices {
    /// Everything is up. The mouse stays where it is.
    pub fn let_go(&mut self) {
        *self = Self {
            mouse: self.mouse,
            ..Self::default()
        };
    }

    pub fn finger_down(&mut self, id: u64, now: Duration) {
        if let Some(finger) = self.fingers.iter_mut().find(|finger| finger.id.is_none()) {
            finger.id = Some(id);
            finger.begin = now;
        }
    }

    pub fn finger_up(&mut self, id: u64, now: Duration) {
        let mut fingers = self.fingers.iter_mut();
        if let Some(finger) = fingers.find(|finger| finger.id == Some(id)) {
            finger.id = None;
            finger.end = Some(now);
        }
    }

    /// Everything that counts as a key now
    pub fn pressed(&self, now: Duration, config: &InputSettings) -> KeySet {
        let mut keys = self.keys.clone();
        let (mut left, mut right) = (self.left_stick, self.right_stick);
        if config.swap_analog {
            std::mem::swap(&mut left, &mut right);
        }
        if config.swap_dpad_with_buttons {
            keys.swap(Key::JOY_DPAD_UP, Key::JOY_Y);
            keys.swap(Key::JOY_DPAD_DOWN, Key::JOY_A);
            keys.swap(Key::JOY_DPAD_LEFT, Key::JOY_X);
            keys.swap(Key::JOY_DPAD_RIGHT, Key::JOY_B);
        }
        if config.swap_ab_and_xy {
            keys.swap(Key::JOY_A, Key::JOY_B);
            keys.swap(Key::JOY_X, Key::JOY_Y);
        }

        keys.set(Key::JOY_LSTICK_RIGHT, left.x > STICK_SENSIBILITY);
        keys.set(Key::JOY_LSTICK_LEFT, left.x < -STICK_SENSIBILITY);
        keys.set(Key::JOY_LSTICK_DOWN, left.y > STICK_SENSIBILITY);
        keys.set(Key::JOY_LSTICK_UP, left.y < -STICK_SENSIBILITY);
        if let Some(key) = eighth(right) {
            keys.set(key, true);
        }
        let is_full = |trigger| trigger > TRIGGER_FULL;
        let is_soft = |trigger| trigger > TRIGGER_SENSIBILITY && !is_full(trigger);
        keys.set(Key::JOY_LTRIGGER_FULL, is_full(self.left_trigger));
        keys.set(Key::JOY_LTRIGGER_SOFT, is_soft(self.left_trigger));
        keys.set(Key::JOY_RTRIGGER_FULL, is_full(self.right_trigger));
        keys.set(Key::JOY_RTRIGGER_SOFT, is_soft(self.right_trigger));

        if let Some(key) = self.tap(now) {
            keys.set(key, true);
        }
        keys
    }

    /// A short touch counts after all fingers have left the screen, for a moment.
    fn tap(&self, now: Duration) -> Option<Key> {
        if self.fingers.iter().any(|finger| finger.id.is_some()) {
            return None;
        }
        let is_tap = |finger: &&Finger| {
            finger.end.is_some_and(|end| {
                now.saturating_sub(end) <= Duration::from_millis(200)
                    && end.saturating_sub(finger.begin) <= Duration::from_millis(500)
            })
        };
        match self.fingers.iter().filter(is_tap).count() {
            0 => None,
            1 => Some(Key::ONE_FINGER),
            2 => Some(Key::TWO_FINGERS),
            3 => Some(Key::THREE_FINGERS),
            4 => Some(Key::FOUR_FINGERS),
            _ => Some(Key::FIVE_FINGERS),
        }
    }
}

/// The right stick knows the diagonals.
fn eighth(stick: Stick) -> Option<Key> {
    if stick.x.abs() <= STICK_SENSIBILITY && stick.y.abs() <= STICK_SENSIBILITY {
        return None;
    }
    // Whole degrees, the fraction is cut off
    let angle = stick.y.atan2(stick.x).to_degrees() as i32;
    Some(match angle {
        -22..=22 => Key::JOY_RSTICK_RIGHT,
        23..=67 => Key::JOY_RSTICK_DOWN_RIGHT,
        68..=112 => Key::JOY_RSTICK_DOWN,
        113..=157 => Key::JOY_RSTICK_DOWN_LEFT,
        -67..=-23 => Key::JOY_RSTICK_UP_RIGHT,
        -112..=-68 => Key::JOY_RSTICK_UP,
        -157..=-113 => Key::JOY_RSTICK_UP_LEFT,
        _ => Key::JOY_RSTICK_LEFT,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::player_settings::PlayerSettings;

    fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    #[test]
    fn taps_count_when_all_fingers_are_up() {
        let mut devices = Devices::default();
        let tap = |devices: &Devices, now| devices.tap(ms(now));
        assert_eq!(tap(&devices, 0), None);
        devices.finger_down(7, ms(1000));
        devices.finger_down(8, ms(1010));
        devices.finger_up(8, ms(1100));
        assert_eq!(tap(&devices, 1100), None);
        devices.finger_up(7, ms(1120));
        assert_eq!(tap(&devices, 1120), Some(Key::TWO_FINGERS));
        assert_eq!(tap(&devices, 1400), None);

        // A long touch is none
        devices.finger_down(1, ms(2000));
        devices.finger_up(1, ms(2501));
        assert_eq!(tap(&devices, 2501), None);
        // More fingers than are told apart, and one that was never there
        (0..9).for_each(|id| devices.finger_down(id, ms(3000)));
        (0..99).for_each(|id| devices.finger_up(id, ms(3001)));
        assert_eq!(tap(&devices, 3001), Some(Key::FIVE_FINGERS));
    }

    #[test]
    fn only_the_mouse_stays() {
        let mut devices = Devices {
            mouse: (3, 4),
            ..Devices::default()
        };
        devices.keys.set(Key::A, true);
        devices.finger_down(1, ms(0));
        devices.let_go();
        assert_eq!((devices.mouse, devices.keys.count()), ((3, 4), 0));
        assert!(devices.fingers.iter().all(|finger| finger.id.is_none()));
    }

    #[test]
    fn sticks_and_triggers() {
        let config = PlayerSettings::default().input;
        let mut devices = Devices {
            left_stick: Stick { x: -1.0, y: 0.7 },
            right_stick: Stick { x: -1.0, y: 0.01 },
            right_trigger: 0.5,
            ..Devices::default()
        };
        let keys = devices.pressed(ms(0), &config);
        assert!(keys.contains(Key::JOY_LSTICK_LEFT) && keys.contains(Key::JOY_LSTICK_DOWN));
        assert!(keys.contains(Key::JOY_RSTICK_LEFT));
        assert!(keys.contains(Key::JOY_RTRIGGER_SOFT) && !keys.contains(Key::JOY_RTRIGGER_FULL));
        devices.right_trigger = 1.0;
        let keys = devices.pressed(ms(0), &config);
        assert!(!keys.contains(Key::JOY_RTRIGGER_SOFT) && keys.contains(Key::JOY_RTRIGGER_FULL));
        assert_eq!(
            eighth(Stick { x: 0.7, y: -0.7 }),
            Some(Key::JOY_RSTICK_UP_RIGHT)
        );
        assert_eq!(eighth(Stick { x: 0.6, y: -0.6 }), None);
    }

    #[test]
    fn swapped_buttons() {
        let mut config = PlayerSettings::default().input;
        config.swap_ab_and_xy = true;
        let mut devices = Devices::default();
        devices.keys.set(Key::JOY_A, true);
        let keys = devices.pressed(ms(0), &config);
        assert!(keys.contains(Key::JOY_B) && !keys.contains(Key::JOY_A));
        assert!(devices.keys.contains(Key::JOY_A), "the state itself stays");
    }
}
