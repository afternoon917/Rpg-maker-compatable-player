//! One sounding note: four operators and three low frequency oscillators.
//!
//! From the FM MIDI synthesizer by yuno (`midisynth.cpp`, 2003-2006, BSD 3-clause, the license is
//! in [`super`]) as it is part of EasyRPG Player.

use super::operator::{Operator, Oscillator};
use super::tables::{TABLES, Tables, VIBRATO_SIZE, power};
use super::tone::Tone;

/// `fm_sound_generator` with the velocity of `fm_note`
pub(super) struct Voice {
    operators: [Operator; 4],
    ams_lfo: Oscillator,
    vibrato_lfo: Oscillator,
    tremolo_lfo: Oscillator,
    algorithm: u8,
    /// How far the last output of the first operator is shifted down to modulate it again
    feedback_shift: u32,
    feedback: i32,
    /// Of the key, in Hertz
    frequency: f32,
    frequency_multiplier: f32,
    ams_frequency: f32,
    has_ams: bool,
    tremolo_depth: i32,
    tremolo_frequency: f32,
    vibrato_depth: i32,
    vibrato_frequency: f32,
    /// Samples in a second, 0 before the first sample
    rate: f32,
    damper: i32,
    sostenuto: i32,
    /// 2 to 128
    velocity: i32,
}

impl Voice {
    /// `velocity` is 1 to 127.
    pub fn new(tone: &Tone, key: u8, velocity: u8, frequency_multiplier: f32) -> Self {
        const FEEDBACK_SHIFTS: [u32; 8] = [31, 6, 5, 4, 3, 2, 1, 0];
        const AMS_FREQUENCIES: [f32; 8] = [3.98, 5.56, 6.02, 6.37, 6.88, 9.63, 48.1, 72.2];
        let operators = tone.operators.each_ref();
        Self {
            operators: operators.map(|operator| Operator::new(operator, key)),
            ams_lfo: Oscillator::default(),
            vibrato_lfo: Oscillator::default(),
            tremolo_lfo: Oscillator::default(),
            algorithm: tone.algorithm & 7,
            feedback_shift: FEEDBACK_SHIFTS[usize::from(tone.feedback & 7)],
            feedback: 0,
            frequency: (440.0 * power(2.0, (f64::from(key) - 69.0) / 12.0)) as f32,
            frequency_multiplier,
            ams_frequency: AMS_FREQUENCIES[usize::from(tone.lfo & 7)],
            has_ams: tone.operators.iter().any(|operator| operator.ams != 0),
            tremolo_depth: 0,
            tremolo_frequency: 1.0,
            vibrato_depth: 0,
            vibrato_frequency: 1.0,
            rate: 0.0,
            damper: 0,
            sostenuto: 0,
            velocity: i32::from(velocity) + 1,
        }
    }

    fn set_rate(&mut self, rate: f32) {
        if self.rate != rate {
            self.rate = rate;
            self.ams_lfo.set_cycle(rate / self.ams_frequency);
            self.vibrato_lfo.set_cycle(rate / self.vibrato_frequency);
            self.tremolo_lfo.set_cycle(rate / self.tremolo_frequency);
            self.update_frequency();
        }
    }

    fn update_frequency(&mut self) {
        let frequency = self.frequency * self.frequency_multiplier;
        for operator in &mut self.operators {
            operator.set_frequency(frequency, self.rate);
        }
    }

    pub fn set_frequency_multiplier(&mut self, multiplier: f32) {
        self.frequency_multiplier = multiplier;
        self.update_frequency();
    }

    pub fn set_damper(&mut self, damper: i32) {
        self.damper = damper;
        self.update_hold();
    }

    pub fn set_sostenuto(&mut self, sostenuto: i32) {
        self.sostenuto = sostenuto;
        self.update_hold();
    }

    fn update_hold(&mut self) {
        let damper = 1.0 - f64::from(self.damper) / 127.0;
        let sostenuto = 1.0 - f64::from(self.sostenuto) / 127.0;
        let hold = (1.0 - damper * sostenuto) as f32;
        for operator in &mut self.operators {
            operator.set_hold(hold);
        }
    }

    pub fn set_freeze(&mut self, freeze: i32) {
        let freeze = (f64::from(freeze) / 127.0) as f32;
        for operator in &mut self.operators {
            operator.set_freeze(freeze);
        }
    }

    pub fn set_tremolo(&mut self, depth: i32, frequency: f32) {
        self.tremolo_depth = depth;
        self.tremolo_frequency = frequency;
        self.tremolo_lfo.set_cycle(self.rate / frequency);
    }

    /// The depth is in semitones.
    pub fn set_vibrato(&mut self, depth: f32, frequency: f32) {
        self.vibrato_depth = (f64::from(depth) * (VIBRATO_SIZE as f64 / 256.0)) as i32;
        self.vibrato_frequency = frequency;
        self.vibrato_lfo.set_cycle(self.rate / frequency);
    }

    pub fn key_off(&mut self) {
        self.operators.iter_mut().for_each(Operator::key_off);
    }

    pub fn sound_off(&mut self) {
        self.operators.iter_mut().for_each(Operator::sound_off);
    }

    /// Whether all operators that are heard have ended
    fn is_finished(&self) -> bool {
        let [first, second, third, fourth] = self.operators.each_ref().map(Operator::is_finished);
        match self.algorithm {
            0..=3 => fourth,
            4 => second && fourth,
            5 | 6 => second && third && fourth,
            _ => first && second && third && fourth,
        }
    }

    /// Adds the next stereo frames to `mix`, with `left` and `right` as the levels of the two
    /// sides. Returns false when the note has ended: `fm_note::synthesize`.
    pub fn add_to(&mut self, mix: &mut [i32], rate: f32, left: i32, right: i32) -> bool {
        let gains = [
            left.wrapping_mul(self.velocity) >> 7,
            right.wrapping_mul(self.velocity) >> 7,
        ];
        self.set_rate(rate);
        // A loop of its own for each algorithm, so that no sample asks which one it is
        macro_rules! render {
            ($($algorithm:literal)*) => {
                match (self.algorithm, self.has_ams) {
                    $(
                        ($algorithm, false) => self.render::<$algorithm, false>(mix, gains),
                        ($algorithm, true) => self.render::<$algorithm, true>(mix, gains),
                    )*
                    _ => unreachable!("the algorithm has three bits"),
                }
            };
        }
        render!(0 1 2 3 4 5 6 7);
        !self.is_finished()
    }

    fn render<const ALGORITHM: u8, const AMS: bool>(&mut self, mix: &mut [i32], gains: [i32; 2]) {
        let tables: &Tables = &TABLES;
        for frame in mix.chunks_exact_mut(2) {
            let sample = self.next::<ALGORITHM, AMS>(tables);
            for (side, gain) in frame.iter_mut().zip(gains) {
                *side = side.wrapping_add(sample.wrapping_mul(gain) >> 14);
            }
        }
    }

    /// `get_next`
    #[inline]
    fn next<const ALGORITHM: u8, const AMS: bool>(&mut self, tables: &Tables) -> i32 {
        if self.vibrato_depth != 0 {
            let x = self
                .vibrato_lfo
                .next(tables)
                .wrapping_mul(self.vibrato_depth)
                >> 15;
            let index = (x + VIBRATO_SIZE as i32 / 2) as usize % VIBRATO_SIZE;
            let modulation = tables.vibrato[index];
            for operator in &mut self.operators {
                operator.add_modulation(modulation);
            }
        }
        let feedback = self.feedback.wrapping_shl(1) >> self.feedback_shift;
        let ams = if AMS {
            self.ams_lfo.next(tables) >> 7
        } else {
            0
        };
        let [first, second, third, fourth] = &mut self.operators;
        let first = first.next::<AMS>(tables, ams, feedback);
        self.feedback = first;
        let mut second = |modulation| second.next::<AMS>(tables, ams, modulation);
        let mut third = |modulation| third.next::<AMS>(tables, ams, modulation);
        let mut fourth = |modulation| fourth.next::<AMS>(tables, ams, modulation);
        let sample = match ALGORITHM {
            0 => fourth(third(second(first))),
            1 => fourth(third(second(0) + first)),
            2 => fourth(third(second(0)) + first),
            3 => fourth(third(0) + second(first)),
            4 => fourth(third(0)) + second(first),
            5 => fourth(first) + third(first) + second(first),
            6 => fourth(0) + third(0) + second(first),
            _ => fourth(0) + third(0) + second(0) + first,
        };
        if self.tremolo_depth == 0 {
            return sample;
        }
        let wave = self.tremolo_lfo.next(tables) + 32768;
        let level = 4096 - (wave.wrapping_mul(self.tremolo_depth) >> 11);
        sample.wrapping_mul(level) >> 12
    }
}
