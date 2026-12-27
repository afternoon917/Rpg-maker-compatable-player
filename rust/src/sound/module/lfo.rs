//! `src/lfo.c`: the waves of vibrato, tremolo and panbrello.

use super::format::ReadEvent;
use super::rng::Rng;

const SIZE: i32 = 64;

#[rustfmt::skip]
const SINE: [i32; 64] = [
     0,  24,  49,  74,  97, 120, 141, 161, 180, 197, 212, 224, 235, 244, 250, 253,
   255, 253, 250, 244, 235, 224, 212, 197, 180, 161, 141, 120,  97,  74,  49,  24,
     0, -24, -49, -74, -97,-120,-141,-161,-180,-197,-212,-224,-235,-244,-250,-253,
  -255,-253,-250,-244,-235,-224,-212,-197,-180,-161,-141,-120, -97, -74, -49, -24,
];

#[derive(Clone, Copy, Default)]
pub struct Lfo {
    pub kind: i32,
    pub rate: i32,
    pub depth: i32,
    pub phase: i32,
}

impl Lfo {
    /// `libxmp_lfo_get`
    pub fn get(&self, read_event: ReadEvent, is_vibrato: bool, rng: &mut Rng) -> i32 {
        if self.rate == 0 {
            return 0;
        }
        match read_event {
            // The square wave of Scream Tracker and Impulse Tracker is not negative
            ReadEvent::St3 | ReadEvent::It if self.kind == 2 => {
                let value = if self.phase < SIZE / 2 { 255 } else { 0 };
                value * self.depth
            }
            // The ramp of Fast Tracker 2 is the other way round in vibrato
            ReadEvent::Ft2 if is_vibrato && self.kind == 1 => {
                let phase = self.phase.wrapping_add(SIZE / 2) % SIZE;
                ((phase << 3) - 255).wrapping_mul(self.depth)
            }
            _ => self.get_mod(rng),
        }
    }

    fn get_mod(&self, rng: &mut Rng) -> i32 {
        let value = match self.kind {
            0 => SINE[(self.phase & (SIZE - 1)) as usize],
            1 => 255 - (self.phase << 3),
            2 if self.phase < SIZE / 2 => 255,
            2 => -255,
            3 => rng.random(512) as i32 - 256,
            _ => return 0,
        };
        value.wrapping_mul(self.depth)
    }

    /// `SET_LFO_NOTZERO`
    pub fn set_nonzero(&mut self, depth: i32, rate: i32) {
        if depth != 0 {
            self.depth = depth;
        }
        if rate != 0 {
            self.rate = rate;
        }
    }

    /// `libxmp_lfo_update`
    pub fn update(&mut self) {
        self.phase = self.phase.wrapping_add(self.rate) & (SIZE - 1);
    }
}
