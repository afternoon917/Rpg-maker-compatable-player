//! The parts of a voice: a sine wave generator, an envelope generator and the two together.
//!
//! From the FM MIDI synthesizer by yuno (`midisynth.cpp`, 2003-2006, BSD 3-clause, the license is
//! in [`super`]) as it is part of EasyRPG Player.

use super::tables::{DETUNE, KEY_SCALE, LOG_SIZE, SINE_SIZE, TABLES, Tables, log_level};
use super::tone::OperatorTone;

/// `sine_wave_generator`
#[derive(Default)]
pub(super) struct Oscillator {
    /// The bits from 15 on are the place in the sine table.
    position: u32,
    step: u32,
}

impl Oscillator {
    /// `set_cycle`: how many samples one wave lasts
    pub fn set_cycle(&mut self, cycle: f32) {
        self.step = if cycle == 0.0 {
            0
        } else {
            truncate_as_x86(SINE_SIZE as f64 * 32768.0 / f64::from(cycle))
        };
    }

    /// `add_modulation`: moves ahead by some more 1/65536 of a step.
    pub fn add_modulation(&mut self, amount: i32) {
        let more = (i64::from(self.step) * i64::from(amount)) >> 16;
        self.position = self.position.wrapping_add(more as u32);
    }

    #[inline]
    fn advance(&mut self) -> u32 {
        self.position = self.position.wrapping_add(self.step);
        self.position / 32768
    }

    #[inline]
    pub fn next(&mut self, tables: &Tables) -> i32 {
        let place = self.advance() as usize % SINE_SIZE;
        i32::from(tables.sine[place])
    }

    /// The next value with the phase moved, 65536 for a whole wave
    #[inline]
    fn next_modulated(&mut self, tables: &Tables, modulation: i32) -> i32 {
        let shift = modulation.wrapping_mul(SINE_SIZE as i32) / 65536;
        let place = self.advance().wrapping_add(shift as u32) as usize % SINE_SIZE;
        i32::from(tables.sine[place])
    }
}

/// C++ does not say what a negative or a too large number becomes. This is what the x86 build of
/// the original makes of it, which only extreme pitch bends reach.
fn truncate_as_x86(x: f64) -> u32 {
    if x < i64::MAX as f64 {
        (x as i64) as u32
    } else {
        0
    }
}

/// In the order in which they are passed
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Attack,
    /// The key was released during the attack.
    AttackRelease,
    Decay,
    DecayRelease,
    Sustain,
    Release,
    SoundOff,
    Finished,
}

/// Below this level a released note is silenced quickly, to save work.
const SOUND_OFF_LEVEL: i32 = 1024;

/// `envelope_generator`: the level of an operator over time, 0 to about 32767
///
/// In the attack `current` is the level itself and rises in a line. After it `current` is the
/// logarithm of the level (see [`Tables::log`], times 65536) and falls in a line.
struct Envelope {
    stage: Stage,
    attack_rate: usize,
    decay_rate: usize,
    sustain_rate: usize,
    release_rate: usize,
    total_level: usize,
    current: u32,
    /// Samples in a second
    rate: f32,
    /// How much of damper and sostenuto holds a released note, 0 to 1
    hold: f32,
    /// How much the freeze controller stops the falling, 0 to 1
    freeze: f32,
    /// Where the attack ends
    peak: u32,
    sustain_level: u32,
    /// What one sample changes, in each stage
    attack_step: u32,
    decay_step: u32,
    sustain_step: u32,
    release_step: u32,
    sound_off_step: u32,
    /// The decay goes down to this.
    decay_end: u32,
    /// The step and the end of the decay after the key is released
    released_decay_step: u32,
    released_decay_end: u32,
}

impl Envelope {
    /// The rates above 63 are 63.
    fn new(
        attack: usize,
        decay: usize,
        sustain: usize,
        release: usize,
        sustain_level: u8,
        total_level: u8,
    ) -> Self {
        let total_level = usize::from(total_level & 127);
        let sustain_level = TABLES.sustain_level[usize::from(sustain_level & 15)][total_level];
        Self {
            stage: Stage::Attack,
            attack_rate: attack.min(63),
            decay_rate: decay.min(63),
            sustain_rate: sustain.min(63),
            release_rate: release.min(63),
            total_level,
            current: 0,
            rate: 1.0,
            hold: 0.0,
            freeze: 0.0,
            peak: TABLES.total_level[total_level],
            sustain_level,
            attack_step: 0,
            decay_step: 0,
            sustain_step: 0,
            release_step: 0,
            sound_off_step: 0,
            decay_end: sustain_level,
            released_decay_step: 0,
            released_decay_end: 0,
        }
    }

    fn set_rate(&mut self, rate: f32) {
        self.rate = if rate == 0.0 { 1.0 } else { rate };
        self.update_steps();
    }

    /// Whether a change of hold or freeze is taken: not late in the life of a note, so that it
    /// does not come back.
    fn takes_change(&self, old: f32, new: f32) -> bool {
        old > new || self.stage <= Stage::Sustain || self.current >= self.sustain_level
    }

    fn set_hold(&mut self, hold: f32) {
        if self.takes_change(self.hold, hold) {
            self.hold = hold;
            self.update_steps();
        }
    }

    fn set_freeze(&mut self, freeze: f32) {
        if self.takes_change(self.freeze, freeze) {
            self.freeze = freeze;
            self.update_steps();
        }
    }

    /// `update_parameters`
    fn update_steps(&mut self) {
        let rate = f64::from(self.rate);
        let level = self.total_level;
        let release = |index: usize| TABLES.release[index][level] / rate;
        let mut attack = TABLES.attack[self.attack_rate][level] / rate;
        let mut decay = release(self.decay_rate);
        let mut sustain = release(self.sustain_rate);
        let mut released = release(self.release_rate).max(1.0);
        if self.hold > 0.0 {
            released = sustain * f64::from(self.hold) + released * f64::from(1.0f32 - self.hold);
        }
        if self.freeze > 0.0 {
            let rest = f64::from(1.0f32 - self.freeze);
            decay *= rest;
            sustain *= rest;
            released *= rest;
        }
        attack = attack.max(1.0);
        // Before the sample rate is known the numbers can be too large. No sample is made then.
        self.attack_step = attack as u32;
        self.decay_step = decay as u32;
        self.sustain_step = sustain as u32;
        self.release_step = released as u32;
        self.sound_off_step = (TABLES.release[63][0] / rate) as u32;
        self.decay_end = self.decay_step.max(self.sustain_level);
        self.released_decay_step = self.decay_step.max(self.release_step);
        self.released_decay_end = self.released_decay_step.max(self.decay_end);
    }

    fn key_off(&mut self) {
        self.stage = match self.stage {
            Stage::Attack => Stage::AttackRelease,
            Stage::Decay => Stage::DecayRelease,
            Stage::Sustain => Stage::Release,
            stage => stage,
        };
    }

    fn sound_off(&mut self) {
        if matches!(self.stage, Stage::Attack | Stage::AttackRelease) && self.current != 0 {
            self.current = log_level(f64::from(self.current));
        }
        self.stage = Stage::SoundOff;
    }

    fn is_finished(&self) -> bool {
        self.stage == Stage::Finished
    }

    #[inline]
    fn level_of(tables: &Tables, current: u32) -> i32 {
        i32::from(tables.log[(current as usize / 65536).min(LOG_SIZE - 1)])
    }

    /// One step down, if there is room for it
    #[inline]
    fn fall(&mut self, tables: &Tables, step: u32) -> Option<i32> {
        (self.current > step).then(|| {
            self.current -= step;
            Self::level_of(tables, self.current)
        })
    }

    #[inline]
    fn finish(&mut self) -> i32 {
        self.stage = Stage::Finished;
        0
    }

    /// `get_next`
    #[inline(always)]
    fn next(&mut self, tables: &Tables) -> i32 {
        match self.stage {
            Stage::Attack | Stage::AttackRelease => {
                if self.current < self.peak {
                    self.current = self.current.wrapping_add(self.attack_step);
                    return self.current as i32;
                }
                self.current = log_level(f64::from(self.peak));
                self.stage = if self.stage == Stage::Attack {
                    Stage::Decay
                } else {
                    Stage::DecayRelease
                };
                self.peak as i32
            }
            Stage::Decay => {
                if self.current > self.decay_end {
                    self.current = self.current.wrapping_sub(self.decay_step);
                } else {
                    self.current = self.sustain_level;
                    self.stage = Stage::Sustain;
                }
                Self::level_of(tables, self.current)
            }
            Stage::DecayRelease => {
                if self.current > self.released_decay_end {
                    self.current = self.current.wrapping_sub(self.released_decay_step);
                } else {
                    self.current = self.sustain_level;
                    self.stage = Stage::Release;
                }
                Self::level_of(tables, self.current)
            }
            Stage::Sustain => match self.fall(tables, self.sustain_step) {
                Some(level) if level > 1 => level,
                _ => self.finish(),
            },
            Stage::Release => match self.fall(tables, self.release_step) {
                Some(level) => {
                    if level <= SOUND_OFF_LEVEL {
                        self.stage = Stage::SoundOff;
                    }
                    level
                }
                None => self.finish(),
            },
            Stage::SoundOff => match self.fall(tables, self.sound_off_step) {
                Some(level) if level > 1 => level,
                _ => self.finish(),
            },
            Stage::Finished => 0,
        }
    }
}

/// `fm_operator`: a sine wave with an envelope, which works as carrier or as modulator
pub(super) struct Operator {
    wave: Oscillator,
    envelope: Envelope,
    /// Multiple of the frequency of the note
    multiple: f32,
    /// Hertz added to it
    detune: f32,
    /// The level is `ams * ams_factor + ams_bias` of 32768.
    ams_factor: i32,
    ams_bias: i32,
}

impl Operator {
    pub fn new(tone: &OperatorTone, key: u8) -> Self {
        let key = usize::from(key & 127);
        let scale = usize::from(KEY_SCALE[usize::from(tone.ks & 3)][key]);
        let rate = |rate: u8, times: usize| usize::from(rate) * times + scale;
        let envelope = Envelope::new(
            rate(tone.ar, 2),
            rate(tone.dr, 2),
            rate(tone.sr, 2),
            rate(tone.rr, 4) + 2,
            tone.sl,
            tone.tl,
        );
        let detune = DETUNE[usize::from(tone.dt & 3)][key];
        let ams_factor = TABLES.ams[usize::from(tone.ams & 3)] / 2;
        Self {
            wave: Oscillator::default(),
            envelope,
            multiple: match tone.ml {
                0 => 0.5,
                multiple => f32::from(multiple),
            },
            detune: if tone.dt >= 4 { -detune } else { detune },
            ams_factor,
            ams_bias: 32768 - ams_factor * 256,
        }
    }

    /// `set_freq_rate`: the frequency of the note and the samples in a second
    pub fn set_frequency(&mut self, frequency: f32, rate: f32) {
        let frequency = (frequency + self.detune) * self.multiple;
        self.wave.set_cycle(rate / frequency);
        self.envelope.set_rate(rate);
    }

    pub fn add_modulation(&mut self, amount: i32) {
        self.wave.add_modulation(amount);
    }

    pub fn set_hold(&mut self, hold: f32) {
        self.envelope.set_hold(hold);
    }

    pub fn set_freeze(&mut self, freeze: f32) {
        self.envelope.set_freeze(freeze);
    }

    pub fn key_off(&mut self) {
        self.envelope.key_off();
    }

    pub fn sound_off(&mut self) {
        self.envelope.sound_off();
    }

    pub fn is_finished(&self) -> bool {
        self.envelope.is_finished()
    }

    /// The next sample with the output of a modulator, and with `AMS` set the value of the low
    /// frequency oscillator, -256 to 255
    #[inline(always)]
    pub fn next<const AMS: bool>(&mut self, tables: &Tables, ams: i32, modulation: i32) -> i32 {
        let wave = self.wave.next_modulated(tables, modulation);
        let sample = wave.wrapping_mul(self.envelope.next(tables)) >> 15;
        if AMS {
            sample.wrapping_mul(ams * self.ams_factor + self.ams_bias) >> 15
        } else {
            sample
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impossible_cycles_step_as_on_x86() {
        assert_eq!(truncate_as_x86(3.9), 3);
        assert_eq!(truncate_as_x86(-1.5), u32::MAX);
        assert_eq!(truncate_as_x86(4_294_967_298.0), 2);
        assert_eq!(truncate_as_x86(f64::INFINITY), 0);
        assert_eq!(truncate_as_x86(f64::NEG_INFINITY), 0);
        assert_eq!(truncate_as_x86(f64::NAN), 0);
    }
}
