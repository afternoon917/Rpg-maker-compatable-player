//! Random numbers of the engine: `src/rand.cpp` with the generator `std::mt19937`.

use super::output;

const SIZE: usize = 624;
const SHIFT: usize = 397;

/// The generator with the lock that tests use for fixed results.
#[derive(Clone)]
pub struct Rand {
    state: [u32; SIZE],
    next: usize,
    lock: Option<i32>,
}

impl Default for Rand {
    /// A generator that was not seeded yet is in the state of the default seed of `std::mt19937`.
    fn default() -> Self {
        let mut rand = Rand {
            state: [0; SIZE],
            next: SIZE,
            lock: None,
        };
        rand.start(5489);
        rand
    }
}

impl Rand {
    /// Starts the sequence of `seed`. A lock stays in place.
    pub fn seed(&mut self, seed: i32) {
        self.start(seed as u32);
        output::debug(format_args!("Seeded the RNG with {seed}."));
    }

    fn start(&mut self, seed: u32) {
        self.state[0] = seed;
        for i in 1..SIZE {
            let last = self.state[i - 1];
            self.state[i] = (last ^ (last >> 30))
                .wrapping_mul(1_812_433_253)
                .wrapping_add(i as u32);
        }
        self.next = SIZE;
    }

    /// From now on [`Rand::number`] returns `value`, moved into the wanted range.
    pub fn lock(&mut self, value: i32) {
        self.lock = Some(value);
    }

    /// Back to random numbers. The sequence goes on where the lock started.
    pub fn unlock(&mut self) {
        self.lock = None;
    }

    /// The next number of the generator, over the whole range of `u32`.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        if self.next >= SIZE {
            self.refill();
        }
        let mut y = self.state[self.next];
        self.next += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    #[inline(never)]
    fn refill(&mut self) {
        let mix = |a: u32, b: u32, c: u32| {
            let y = (a & 0x8000_0000) | (b & 0x7fff_ffff);
            c ^ (y >> 1) ^ ((y & 1).wrapping_neg() & 0x9908_b0df)
        };
        let x = &mut self.state;
        for i in 0..SIZE - SHIFT {
            x[i] = mix(x[i], x[i + 1], x[i + SHIFT]);
        }
        for i in SIZE - SHIFT..SIZE - 1 {
            x[i] = mix(x[i], x[i + 1], x[i + SHIFT - SIZE]);
        }
        x[SIZE - 1] = mix(x[SIZE - 1], x[0], x[SHIFT - 1]);
        self.next = 0;
    }

    /// A random number from `from` to `to`, both included.
    ///
    /// The original has its own algorithm here, not `std::uniform_int_distribution`.
    /// With `from > to` the result is any number, as in the original without asserts.
    #[inline]
    pub fn number(&mut self, from: i32, to: i32) -> i32 {
        if let Some(value) = self.lock {
            // Not i32::clamp, which panics when from > to
            return if value < from {
                from
            } else if value > to {
                to
            } else {
                value
            };
        }
        let max = to.wrapping_sub(from) as u32;
        from.wrapping_add(self.up_to(max) as i32)
    }

    /// `Rand::ChanceOf`: true in `n` of `m` cases.
    pub fn chance_of(&mut self, n: i32, m: i32) -> bool {
        self.number(1, m) <= n
    }

    /// `Rand::PercentChance`
    pub fn percent_chance(&mut self, rate: i32) -> bool {
        self.number(0, 99) < rate
    }

    /// `Rand::PercentChance(float)`: `rate` 1.0 is always true.
    pub fn percent_chance_float(&mut self, rate: f32) -> bool {
        const SCALE: i32 = 1 << 24;
        self.number(0, SCALE - 1) < (rate * SCALE as f32) as i32
    }

    /// A random number from 0 to `max` without a preference for small numbers:
    /// the first `2^32 mod (max + 1)` values of the generator are thrown away.
    #[inline]
    fn up_to(&mut self, max: u32) -> u32 {
        let Some(count) = max.checked_add(1) else {
            return self.next_u32();
        };
        let rejected = count.wrapping_neg() % count;
        loop {
            let n = self.next_u32();
            if n >= rejected {
                return n % count;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_matches_the_standard() {
        // C++ [rand.predef]: the 10000th value of a default constructed std::mt19937
        let mut rand = Rand::default();
        for _ in 1..10000 {
            rand.next_u32();
        }
        assert_eq!(rand.next_u32(), 4_123_659_995);
    }

    #[test]
    fn numbers_stay_in_range() {
        let mut rand = Rand::default();
        rand.seed(-1);
        assert!((0..1000).all(|_| (-3..=3).contains(&rand.number(-3, 3))));
        assert_eq!(rand.number(7, 7), 7);
        rand.number(i32::MIN, i32::MAX);
        rand.number(5, 3);
    }

    #[test]
    fn lock_is_moved_into_the_range() {
        let mut rand = Rand::default();
        rand.lock(50);
        assert_eq!(rand.number(0, 10), 10);
        assert_eq!(rand.number(60, 70), 60);
        assert_eq!(rand.number(0, 100), 50);
        rand.unlock();
        assert_eq!(rand.next_u32(), Rand::default().next_u32());
    }
}
