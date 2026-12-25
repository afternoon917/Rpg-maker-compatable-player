//! The low-pass filter of a voice, which also applies its volume. From FluidSynth 2.6.4
//! (`src/rvoice/fluid_iir_filter.c`, `fluid_iir_filter_impl.cpp`), Copyright (C) 2003 Peter
//! Hanappe and others, LGPL 2.1 or later.
//!
//! The library compiles this part with `-ffast-math`: the compiler may reorder the formulas,
//! so the last bits of the results depend on it. The order here is the one of GCC 13 for x86-64,
//! with which the port is compared.

use std::f64::consts::PI;
use std::hint::black_box;
use std::sync::LazyLock;

use super::conversions::{self, audible_frequency, clip};
use super::{BLOCK, RATE};

const MIN_CENTS: i32 = 1500;
const MAX_CENTS: i32 = 13500;

/// Sine and cosine of the cutoff frequencies, one for each cent
static ANGLES: LazyLock<Vec<[f32; 2]>> = LazyLock::new(|| {
    let period = (2.0 * PI / RATE) as f32;
    let angle = |cents| {
        let (sin, cos) = (period * audible_frequency(f64::from(cents)) as f32).sin_cos();
        [sin, cos]
    };
    (MIN_CENTS..=MAX_CENTS).map(angle).collect()
});

/// Limits of the cutoff in cents: 5 Hz, and what can be heard at this rate
static LIMITS: LazyLock<[f64; 2]> = LazyLock::new(|| {
    [
        conversions::cents(5.0),
        conversions::cents(f64::from(0.45_f32) * RATE),
    ]
});

/// Computes the tables if nothing has needed them yet.
pub fn prepare_tables() {
    LazyLock::force(&ANGLES);
    LazyLock::force(&LIMITS);
}

/// They are single numbers in FluidSynth, but they are multiplied with double ones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Coefficients {
    a1: f64,
    a2: f64,
    b02: f64,
    b1: f64,
}

/// `fluid_iir_filter_sincos_index`: the entry of the table for a cutoff
fn index(cutoff: f32) -> usize {
    (cutoff as i32)
        .clamp(MIN_CENTS, MAX_CENTS)
        .abs_diff(MIN_CENTS) as usize
}

/// What the coefficients need of the resonance
#[derive(Clone, Copy, Debug, Default)]
struct Resonance {
    q: f32,
    half_inverse: f32,
    /// Half of the resonance in decibels is taken off the volume.
    gain: f32,
}

impl Resonance {
    fn set_q(&mut self, q: f32) {
        if self.q != q {
            *self = Self {
                q,
                half_inverse: 0.5 / q,
                gain: inverse_root(q),
            };
        }
    }
}

/// The square root of 1 / `value`, as the compiler of the library computes it: the instruction
/// `rsqrtss` of an Intel processor gives 12 bits, and one step of Newton's method the others.
/// The instruction takes the middle of all numbers with the same 10 upper bits.
fn inverse_root(value: f32) -> f32 {
    let middle = f32::from_bits(value.to_bits() & !0x1FFF | 0x1000);
    let root = (1.0 / f64::from(middle).sqrt()) as f32;
    let root = f32::from_bits((root.to_bits() + 0x400) & !0x7FF);
    (value * root * root - 3.0) * (root * -0.5)
}

/// What changes while the coefficients are used. The formulas are the same, but not their
/// order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    None,
    /// The cutoff, by less than an entry of the table for each value
    SlowCutoff,
    Any,
}

impl Coefficients {
    /// `fluid_iir_filter_calculate_coefficients`
    fn new([sin, cos]: [f32; 2], resonance: &Resonance, change: Change) -> Self {
        let alpha = match change {
            Change::SlowCutoff => sin * resonance.half_inverse,
            Change::None | Change::Any => sin * 0.5 / resonance.q,
        };
        let scale = 1.0 / (1.0 + alpha);
        let b1 = match change {
            Change::None | Change::SlowCutoff => (1.0 - cos) * scale * resonance.gain,
            Change::Any => (1.0 - cos) * resonance.gain * scale,
        };
        Self {
            a1: f64::from(-2.0 * cos * scale),
            a2: f64::from((1.0 - alpha) * scale),
            b02: f64::from(b1 * 0.5),
            b1: f64::from(b1),
        }
    }
}

/// The last two values inside the filter, and the volume that comes after it
#[derive(Clone, Copy, Debug, Default)]
struct State {
    history: [f64; 2],
    amplitude: f64,
    amplitude_step: f64,
}

impl State {
    /// The next value, if the coefficients can change after it
    fn first(&mut self, sample: f64, by: &Coefficients) -> f64 {
        let [first, second] = self.history;
        self.finish(sample - (by.a1 * first + by.a2 * second), by)
    }

    #[inline(always)]
    fn next(&mut self, sample: f64, by: &Coefficients) -> f64 {
        let [first, second] = self.history;
        self.finish(sample - by.a1 * first - by.a2 * second, by)
    }

    #[inline(always)]
    fn finish(&mut self, center: f64, by: &Coefficients) -> f64 {
        let [first, second] = self.history;
        let sample = by.b02 * (center + second) + by.b1 * first;
        self.history = [center, first];
        let sample = self.amplitude * sample;
        self.amplitude += self.amplitude_step;
        sample
    }
}

/// `fluid_iir_filter_t`
#[derive(Clone, Debug)]
pub struct LowPass {
    /// The cutoff that is wanted, in cents
    pub cutoff: f64,
    coefficients: Coefficients,
    resonance: Resonance,
    state: State,
    /// The cutoff that is heard, and how it gets to the one that is wanted
    now: f64,
    step: f64,
    steps_left: u32,
    q: f64,
    q_step: f64,
    q_steps_left: u32,
    is_new: bool,
}

impl Default for LowPass {
    fn default() -> Self {
        Self {
            cutoff: 0.0,
            coefficients: Coefficients::default(),
            resonance: Resonance::default(),
            state: State::default(),
            now: -1.0,
            step: 0.0,
            steps_left: 0,
            q: 0.0,
            q_step: 0.0,
            q_steps_left: 0,
            is_new: true,
        }
    }
}

impl LowPass {
    /// `fluid_iir_filter_reset`
    pub fn reset(&mut self) {
        self.state = State::default();
        self.now = -1.0;
        self.q = 0.0;
        self.is_new = true;
    }

    /// The volume goes to `amplitude` in one block. Returns `false` if it is 0 and stays so.
    pub fn go_to_amplitude(&mut self, amplitude: f64) -> bool {
        let state = &mut self.state;
        state.amplitude_step = (amplitude - state.amplitude) / BLOCK as f64;
        state.amplitude != 0.0 || state.amplitude_step != 0.0
    }

    /// `fluid_iir_filter_set_q`: the height of the resonance in centibels
    pub fn set_q(&mut self, centibels: f64) {
        let decibels = clip(centibels / 10.0, 0.0, 96.0) - f64::from(3.01_f32);
        // As in `conversions`, so that it is `pow` of the C library
        let q = black_box(10.0_f64).powf(decibels / 20.0);
        if self.is_new {
            self.q = q;
            self.q_steps_left = 0;
        } else {
            self.q_step = (q - self.q) / BLOCK as f64;
            self.q_steps_left = BLOCK as u32;
        }
    }

    /// `fluid_iir_filter_calc`: before each block. The `modulation` is added to the cutoff.
    pub fn prepare(&mut self, modulation: f64) {
        let [min, max] = *LIMITS;
        let mut cutoff = self.cutoff + modulation;
        if cutoff > max {
            cutoff = max;
        } else if cutoff < min {
            cutoff = min;
        }
        let difference = cutoff - self.now;
        if !self.is_new && difference.abs() > 1.0 {
            // A big change needs a block, or up to five if the resonance is high.
            let steps = BLOCK as f64 * clip(self.q, 1.0, 5.0);
            self.step = difference / steps;
            self.steps_left = (steps + 0.5) as u32;
        } else {
            let has_changed = self.is_new || self.now != cutoff;
            self.now = cutoff;
            self.steps_left = 0;
            self.is_new = false;
            if !has_changed {
                return;
            }
        }
        let angle = ANGLES[index(self.now as f32)];
        self.resonance.set_q(self.q as f32);
        self.coefficients = Coefficients::new(angle, &self.resonance, Change::None);
    }

    /// `fluid_iir_filter_apply`
    pub fn apply(&mut self, samples: &mut [f64]) {
        let mut state = self.state;
        let mut coefficients = self.coefficients;
        let angles: &[_] = &ANGLES;
        // Both are single numbers here, also if they do not change.
        let (mut now, mut q) = (self.now as f32, self.q as f32);
        let (step, q_step) = (self.step as f32, self.q_step as f32);
        let change = if self.q_steps_left == 0 && self.steps_left > 1 && step.abs() < 1.0 {
            Change::SlowCutoff
        } else {
            Change::Any
        };
        let mut last = None;
        let mut samples = samples.iter_mut();
        for sample in samples.by_ref() {
            *sample = state.first(*sample, &coefficients);
            if self.steps_left == 0 && self.q_steps_left == 0 {
                break;
            }
            if self.steps_left > 0 {
                self.steps_left -= 1;
                now += step;
            }
            if self.q_steps_left > 0 {
                self.q_steps_left -= 1;
                q += q_step;
                self.resonance.set_q(q);
            }
            // Most steps of the cutoff are less than an entry of the table.
            let these = (index(now), q);
            if last != Some(these) {
                coefficients = Coefficients::new(angles[these.0], &self.resonance, change);
                last = Some(these);
            }
        }
        self.coefficients = coefficients;
        (self.now, self.q) = (f64::from(now), f64::from(q));
        for sample in samples {
            *sample = state.next(*sample, &coefficients);
        }
        // Very small numbers would make it slow.
        for value in &mut state.history {
            if value.abs() < f64::from(1e-20_f32) {
                *value = 0.0;
            }
        }
        self.state = state;
    }
}
