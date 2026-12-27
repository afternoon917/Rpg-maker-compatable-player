//! Volume, balance and fades of a sound that is not MIDI: `AudioDecoder` of
//! `src/audio_decoder.cpp`.

/// Percent for each side
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stereo {
    pub left: f32,
    pub right: f32,
}

/// The volume of music and sounds that RPG Maker sets, 0 to 100, on a logarithmic scale
#[derive(Clone, Debug)]
pub struct Volume {
    volume: f32,
    balance: i32,
    /// Microseconds that the fade goes on
    fade_time: i64,
    /// Volume for each of them
    step: f32,
    heard: Stereo,
}

impl Default for Volume {
    fn default() -> Self {
        Self {
            volume: 0.0,
            balance: 50,
            fade_time: 0,
            step: 0.0,
            heard: Stereo {
                left: 0.0,
                right: 0.0,
            },
        }
    }
}

impl Volume {
    /// `GetVolume`: with the balance
    pub fn heard(&self) -> Stereo {
        self.heard
    }

    pub fn balance(&self) -> i32 {
        self.balance
    }

    pub fn set(&mut self, volume: i32) {
        self.volume = (volume as f32).clamp(0.0, 100.0);
        self.apply();
    }

    /// 0 is left and 100 right.
    pub fn set_balance(&mut self, balance: i32) {
        self.balance = balance.clamp(0, 100);
        self.apply();
    }

    /// Goes to the volume `end` in some milliseconds.
    pub fn fade(&mut self, end: i32, milliseconds: i32) {
        self.fade_time = 0;
        if milliseconds <= 0 {
            self.set(end);
            return;
        }
        self.fade_time = i64::from(milliseconds) * 1000;
        self.step = (end as f32 - self.volume) / self.fade_time as f32;
    }

    /// `Update`: some microseconds have passed.
    pub fn update(&mut self, microseconds: i64) {
        if self.fade_time <= 0 {
            return;
        }
        self.fade_time -= microseconds;
        self.volume = (self.volume + microseconds as f32 * self.step).clamp(0.0, 100.0);
        self.apply();
    }

    /// `ApplyLogVolume`
    fn apply(&mut self) {
        self.heard = heard(self.volume, self.balance);
    }
}

/// How loud the sides are for a volume of 0 to 100 and a balance of 0 to 100
pub fn heard(volume: f32, balance: i32) -> Stereo {
    const PAN: f32 = 0.5012;
    let gain = adjusted(volume);
    let pan = |distance: i32| PAN.powf(distance as f32 / 10.0);
    let (left, right) = match balance {
        balance @ ..=50 => (1.0, pan(50 - balance)),
        balance => (pan(balance - 50), 1.0),
    };
    Stereo {
        left: gain * left,
        right: gain * right,
    }
}

/// `AdjustVolume`: the scale of DirectSound, which RPG_RT uses.
pub fn adjusted(volume: f32) -> f32 {
    if volume <= 0.0 {
        return 0.0;
    }
    100.0 * 10.0_f32.powf(-(35.0 / 20.0) * (1.0 - volume / 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_reaches_its_end() {
        let mut volume = Volume::default();
        volume.fade(100, 50);
        assert_eq!(volume.heard().left, 0.0);
        volume.update(25_000);
        let middle = volume.heard().left;
        assert!((adjusted(49.9)..=adjusted(50.1)).contains(&middle));
        volume.update(30_000);
        assert_eq!(volume.heard().left, 100.0);
        // It is over
        volume.set(10);
        volume.update(30_000);
        assert_eq!(volume.heard().left, adjusted(10.0));
    }

    #[test]
    fn the_balance_only_takes_away() {
        let mut volume = Volume::default();
        volume.set(100);
        volume.set_balance(0);
        let Stereo { left, right } = volume.heard();
        assert!(left == 100.0 && (3.1..3.2).contains(&right), "{right}");
        volume.set_balance(1000);
        let Stereo { left, right } = volume.heard();
        assert!(right == 100.0 && (3.1..3.2).contains(&left), "{left}");
    }
}
