//! The random numbers of the C library on Linux, for the seed 1 that a program has at its start.
//! From glibc 2.39 (`stdlib/random_r.c`), Copyright (C) 1995-2024 Free Software Foundation, LGPL
//! 2.1 or later.

const DEGREE: usize = 31;
const DISTANCE: usize = 3;

/// `rand`: each number is the sum of the ones 31 and 3 places before.
pub struct Random {
    state: [u32; DEGREE],
    index: usize,
}

impl Random {
    /// `srandom_r` with seed 1
    pub fn new() -> Self {
        let mut state = [1; DEGREE];
        for i in 1..DEGREE {
            // It is 16807 * last % (2^31 - 1).
            state[i] = (u64::from(state[i - 1]) * 16807 % 0x7FFF_FFFF) as u32;
        }
        let mut random = Self {
            state,
            index: DISTANCE,
        };
        for _ in 0..DEGREE * 10 {
            random.next();
        }
        random
    }

    /// From 0 to 2^31 - 1
    pub fn next(&mut self) -> u32 {
        let other = self.state[(self.index + DEGREE - DISTANCE) % DEGREE];
        let value = &mut self.state[self.index];
        *value = value.wrapping_add(other);
        self.index = (self.index + 1) % DEGREE;
        *value >> 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_the_c_library() {
        let mut random = Random::new();
        assert_eq!(
            [(); 4].map(|()| random.next()),
            [1804289383, 846930886, 1681692777, 1714636915]
        );
    }
}
