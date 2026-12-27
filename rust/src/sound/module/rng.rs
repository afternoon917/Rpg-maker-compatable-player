//! `src/rng.c`: only the random wave of an LFO and the random volume of an instrument use it.

use std::time::{SystemTime, UNIX_EPOCH};

pub struct Rng(pub u32);

impl Rng {
    /// `libxmp_init_random`: from the clock
    pub fn from_clock() -> Self {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        Self::from_seed(seconds as u32)
    }

    pub fn from_seed(seed: u32) -> Self {
        let mut rng = Self(seed);
        for _ in 0..3 {
            rng.random(0);
        }
        rng
    }

    /// `libxmp_get_random`: a number below `range`. The step is not quite xorshift; that is how
    /// the library has it.
    pub fn random(&mut self, range: u32) -> u32 {
        let mut state = self.0.max(1);
        state ^= state << 13;
        state ^= state >> 17;
        self.0 = state << 5;
        ((u64::from(range) * u64::from(self.0)) >> 32) as u32
    }
}
