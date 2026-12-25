//! Adds the sound of all voices. From FluidSynth 2.6.4
//! (`src/rvoice/fluid_rvoice_mixer.cpp`), Copyright (C) 2003 Peter Hanappe and others, LGPL 2.1
//! or later.

use super::BLOCK;
use super::tone::{Side, Tone, Written};
use super::wave::Waveforms;

/// Most blocks that are made at once (`FLUID_MIXER_MAX_BUFFERS_DEFAULT`)
pub const MAX_BLOCKS: usize = 8192 / BLOCK;

type Block = [f64; BLOCK];

/// The sums for both sides. Each voice makes its blocks for one side after the other, which is
/// how FluidSynth does it and what the memory likes best.
pub struct Mixer {
    left: Vec<Block>,
    right: Vec<Block>,
    voice: Vec<Block>,
}

impl Mixer {
    pub fn new() -> Self {
        let blocks = || vec![[0.0; BLOCK]; MAX_BLOCKS];
        Self {
            left: blocks(),
            right: blocks(),
            voice: blocks(),
        }
    }

    /// Left and right
    pub fn sums(&self) -> [&[f64]; 2] {
        [self.left.as_flattened(), self.right.as_flattened()]
    }

    /// Before the voices are added
    pub fn clear(&mut self, blocks: usize) {
        self.left[..blocks].fill([0.0; BLOCK]);
        self.right[..blocks].fill([0.0; BLOCK]);
    }

    /// `fluid_mixer_buffers_render_one`: returns `false` if the voice has finished.
    pub fn add(&mut self, tone: &mut Tone, waveforms: &Waveforms, blocks: usize) -> bool {
        let mut first = 0;
        for index in 0..blocks {
            match tone.write(waveforms, &mut self.voice[index]) {
                Written::Sound(BLOCK) => {}
                Written::Silence => {
                    self.mix(tone, first, index, 0);
                    first = index + 1;
                }
                Written::Sound(rest) => {
                    self.mix(tone, first, index, rest);
                    return false;
                }
            }
        }
        self.mix(tone, first, blocks, 0);
        true
    }

    /// `fluid_rvoice_buffers_mix`: the blocks from `first` to `end`, and `rest` values more
    fn mix(&mut self, tone: &mut Tone, first: usize, end: usize, rest: usize) {
        let last = end + usize::from(rest > 0);
        let count = (end - first) * BLOCK + rest;
        if count == 0 {
            return;
        }
        let voice = &self.voice[first..last];
        for (side, sum) in tone.sides.iter_mut().zip([&mut self.left, &mut self.right]) {
            if side.now != 0.0 || side.goal != 0.0 {
                mix_side(side, voice, &mut sum[first..last], count);
                side.now = side.goal;
            }
        }
    }
}

/// The amplitude changes in the first block, so that nothing clicks.
fn mix_side(side: &Side, voice: &[Block], sum: &mut [Block], count: usize) {
    let (mut now, goal) = (side.now, side.goal);
    let step = (goal - now) / BLOCK as f64;
    if count < BLOCK {
        let sum = sum.as_flattened_mut()[..count].iter_mut();
        for (sum, value) in sum.zip(voice.as_flattened()) {
            *sum += now * value;
            now += step;
        }
        return;
    }
    let (Some((voice, voices)), Some((sum, sums))) = (voice.split_first(), sum.split_first_mut())
    else {
        return;
    };
    for (index, (sum, value)) in sum.iter_mut().zip(voice).enumerate() {
        *sum += (now + step * index as f64) * value;
    }
    if goal > 0.0 {
        let sums = sums.as_flattened_mut()[..count - BLOCK].iter_mut();
        for (sum, value) in sums.zip(voices.as_flattened()) {
            *sum += goal * value;
        }
    }
}
