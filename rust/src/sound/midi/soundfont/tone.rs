//! The sounding part of a voice: makes blocks of 64 values of its waveform with envelopes,
//! oscillators and filter. From FluidSynth 2.6.4 (`src/rvoice/fluid_rvoice.c`), Copyright (C)
//! 2003 Peter Hanappe and others, LGPL 2.1 or later.

use std::f64::consts::LN_10;

use super::BLOCK;
use super::conversions::{amplitude, clip, convex, frequency};
use super::envelope::{Envelope, Oscillator, Section};
use super::filter::LowPass;
use super::preset::Sample;
use super::wave::{Interpolation, Wave, Waveforms};

/// The amplitude below that nothing is heard (`FLUID_NOISE_FLOOR`)
pub const SILENCE: f64 = 2e-7;
/// `FLUID_PEAK_ATTENUATION`: centibels between the loudest sound and silence
const RANGE: f64 = 960.0;
/// `FLUID_MAX_PHASE_INCR`
const MAX_SPEED: f64 = (i32::MAX - 127) as f64;

/// `fluid_loop`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoopMode {
    #[default]
    None,
    Always,
    /// No loop, and nothing is heard before the key is released.
    StartOnRelease,
    UntilRelease,
}

impl LoopMode {
    pub fn from_generator(value: f64) -> Self {
        match value as i32 {
            1 => Self::Always,
            2 => Self::StartOnRelease,
            3 => Self::UntilRelease,
            _ => Self::None,
        }
    }
}

/// How much something changes the pitch (in cents), the filter (cents) and the volume
/// (centibels)
#[derive(Clone, Copy, Debug, Default)]
pub struct Depth {
    pub pitch: f64,
    pub cutoff: f64,
    pub volume: f64,
}

/// The amplitude of a side: now, and the one that it has to reach in a block
#[derive(Clone, Copy, Debug, Default)]
pub struct Side {
    pub now: f64,
    pub goal: f64,
}

/// `fluid_rvoice_t`
#[derive(Clone, Debug, Default)]
pub struct Tone {
    sample: Option<Sample>,
    pub loop_mode: LoopMode,
    pub wave: Wave,
    /// The generators have changed the start, the end or the loop.
    pub is_wave_changed: bool,
    pub interpolation: Interpolation,
    /// It has not yet gone to the start of the wave.
    is_new: bool,

    pub volume: Envelope,
    pub modulation: Envelope,
    pub modulation_depth: Depth,
    pub oscillator: Oscillator,
    pub oscillator_depth: Depth,
    pub vibrato: Oscillator,
    pub vibrato_depth: f64,
    pub filter: LowPass,

    /// In cents
    pub pitch: f64,
    /// The frequency at which the sample is played as it is
    pub root_frequency: f64,
    /// For the portamento: is added to the pitch, and changes in each block until it is 0
    slide: f64,
    slide_step: f64,

    /// In centibels: now, before the last change, and the lowest that modulators can set
    attenuation: f64,
    last_attenuation: f64,
    pub min_attenuation: f64,
    gain: f64,
    /// The amplitudes at that the waveform cannot be heard any more, before and in the loop
    silence: f64,
    loop_silence: f64,
    /// Left and right
    pub sides: [Side; 2],

    frames: u32,
    /// The frame at which it is released, if a key was let go too early
    release_frame: u32,
}

/// What [`Tone::write`] has made
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// A block that cannot be heard
    Silence,
    /// If these are less values than a block, the voice has finished.
    Sound(usize),
}

impl Tone {
    /// `fluid_rvoice_reset`, `fluid_rvoice_set_sample` and `fluid_rvoice_set_synth_gain`: for
    /// another note. The settings of the last one stay until the generators set them.
    pub fn start(&mut self, sample: Sample, gain: f64) {
        self.wave.has_looped = false;
        self.frames = 0;
        self.release_frame = 0;
        self.sides = [Side::default(); 2];
        self.slide = 0.0;
        self.slide_step = 0.0;
        self.modulation.reset();
        self.volume.reset();
        self.vibrato.reset();
        self.oscillator.reset();
        self.filter.reset();
        self.is_new = true;
        self.sample = Some(sample);
        self.loop_mode = LoopMode::None;
        self.gain = gain;
        self.silence = SILENCE / gain;
        self.loop_silence = SILENCE / gain;
        self.is_wave_changed = true;
    }

    /// `fluid_rvoice_voiceoff`: at once
    pub fn stop(&mut self) {
        self.volume.enter(Section::Finished);
        self.modulation.enter(Section::Finished);
    }

    /// `fluid_rvoice_noteoff`, but not before `min_frames` have been played
    pub fn release(&mut self, min_frames: u32) {
        if min_frames > self.frames {
            self.release_frame = min_frames;
            return;
        }
        self.release_frame = 0;
        // The attack counts amplitudes and the release centibels, so the value is another.
        let value = self.volume.value;
        if self.volume.section() == Section::Attack && value > 0.0 {
            let tremolo = self.tremolo();
            let loudness = value * amplitude(tremolo);
            let value = -(((-200.0 / LN_10) * loudness.ln() - tremolo) / RANGE - 1.0);
            self.volume.value = clip(value, 0.0, 1.0);
        }
        let value = self.modulation.value;
        if self.modulation.section() == Section::Attack && value > 0.0 {
            self.modulation.value = clip(convex(127.0 * value), 0.0, 1.0);
        }
        self.volume.enter(Section::Release);
        self.modulation.enter(Section::Release);
    }

    /// `fluid_rvoice_multi_retrigger_attack`: the next note of a legato, without a jump
    pub fn attack_again(&mut self) {
        let mut value = self.volume.value;
        if self.volume.section() >= Section::Hold {
            value = clip(amplitude(RANGE * (1.0 - value)), 0.0, 1.0);
        }
        self.volume.value =
            (value * amplitude(self.last_attenuation)) / amplitude(self.attenuation);
        self.volume.attack_again();

        let value = self.modulation.value;
        if self.modulation.section() >= Section::Hold {
            self.modulation.value = clip(amplitude((1.0 - value) * RANGE / 2.0), 0.0, 1.0);
        }
        self.modulation.enter(Section::Attack);
    }

    /// `fluid_rvoice_set_portamento`: starts `cents` away and is there after so many blocks.
    pub fn slide(&mut self, blocks: u32, cents: f64) {
        if blocks > 0 {
            self.slide += cents;
            self.slide_step = -self.slide / f64::from(blocks);
        }
    }

    pub fn set_attenuation(&mut self, centibels: f64) {
        self.last_attenuation = self.attenuation;
        self.attenuation = centibels;
    }

    /// The mixer may give its place to another one.
    pub fn is_finished(&self) -> bool {
        self.volume.section() == Section::Finished
    }

    /// What the oscillator adds to the attenuation
    fn tremolo(&self) -> f64 {
        self.oscillator.value * -self.oscillator_depth.volume
    }

    /// `fluid_rvoice_check_sample_sanity`: brings all points into the sample.
    fn check_wave(&mut self, sample: &Sample) {
        let wave = &mut self.wave;
        let (first, last) = (sample.start.cast_signed(), sample.end.cast_signed());
        wave.start = wave.start.clamp(first, last);
        wave.end = wave.end.clamp(first, last);
        if wave.start > wave.end {
            std::mem::swap(&mut wave.start, &mut wave.end);
        }
        if wave.start == wave.end {
            self.stop();
            return;
        }
        let is_released = self.volume.section() >= Section::Release;
        let has_loop = matches!(self.loop_mode, LoopMode::Always | LoopMode::UntilRelease);
        if has_loop {
            wave.loop_start = wave.loop_start.clamp(first, last + 1);
            wave.loop_end = wave.loop_end.clamp(first, last + 1);
            if wave.loop_start > wave.loop_end {
                std::mem::swap(&mut wave.loop_start, &mut wave.loop_end);
            }
            if wave.loop_start >= sample.loop_start.cast_signed()
                && wave.loop_end <= sample.loop_end.cast_signed()
            {
                self.loop_silence = if self.loop_mode == LoopMode::Always {
                    sample.silence / self.gain
                } else {
                    self.silence
                };
            }
        }
        if self.is_new {
            wave.go_to(wave.start);
        }
        let is_looping = has_loop && (self.loop_mode == LoopMode::Always || !is_released);
        if is_looping && wave.index() >= wave.loop_end {
            wave.go_to(wave.loop_start);
        }
        self.is_new = false;
        self.is_wave_changed = false;
    }

    /// `fluid_rvoice_calc_amp`: sets the amplitude that the filter goes to. `None` if the voice
    /// has become too quiet, otherwise whether it can be heard.
    fn set_amplitude(&mut self) -> Option<bool> {
        let value = self.volume.value;
        let goal = match self.volume.section() {
            Section::Delay => return Some(false),
            Section::Attack => amplitude(self.attenuation) * amplitude(self.tremolo()) * value,
            _ => {
                let silence = if self.wave.has_looped {
                    self.loop_silence
                } else {
                    self.silence
                };
                if amplitude(self.min_attenuation) * value < silence {
                    return None;
                }
                amplitude(self.attenuation) * amplitude(RANGE * (1.0 - value) + self.tremolo())
            }
        };
        Some(self.filter.go_to_amplitude(goal))
    }

    /// `fluid_rvoice_write`: the next block
    pub fn write(&mut self, waveforms: &Waveforms, block: &mut [f64; BLOCK]) -> Written {
        const FINISHED: Written = Written::Sound(0);
        let Some(sample) = self.sample else {
            return FINISHED;
        };
        if self.is_new || self.is_wave_changed {
            self.check_wave(&sample);
        }
        if self.release_frame != 0 && self.frames >= self.release_frame {
            self.release(0);
        }
        self.volume.advance();
        if self.volume.section() == Section::Finished {
            return FINISHED;
        }
        self.modulation.advance();
        self.oscillator.advance(self.frames);
        self.vibrato.advance(self.frames);
        self.frames = self.frames.wrapping_add(BLOCK as u32);
        let Some(is_heard) = self.set_amplitude() else {
            return FINISHED;
        };

        let modulation = match self.modulation.section() {
            Section::Attack => convex(127.0 * self.modulation.value),
            _ => self.modulation.value,
        };
        let pitch = self.pitch
            + self.slide
            + self.oscillator.value * self.oscillator_depth.pitch
            + self.vibrato.value * self.vibrato_depth
            + modulation * self.modulation_depth.pitch;
        let speed = clip(frequency(pitch) / self.root_frequency, 0.0, MAX_SPEED);
        self.advance_slide();

        let is_released = self.volume.section() >= Section::Release;
        if self.loop_mode == LoopMode::StartOnRelease && !is_released {
            return Written::Silence;
        }
        let wave = &mut self.wave;
        let is_looping = match self.loop_mode {
            LoopMode::Always => true,
            LoopMode::UntilRelease => !is_released,
            LoopMode::None | LoopMode::StartOnRelease => false,
        };
        // A loop before the start cannot be: this is a wave that `check_wave` has given up.
        let is_looping = is_looping
            && wave.loop_start >= 0
            && wave.loop_end >= wave.loop_start.saturating_add(2);

        self.filter.prepare(
            self.oscillator.value * self.oscillator_depth.cutoff
                + modulation * self.modulation_depth.cutoff,
        );
        if !is_heard {
            return if wave.skip(speed, is_looping) < BLOCK {
                FINISHED
            } else {
                Written::Silence
            };
        }
        let count = wave.read(waveforms, speed, is_looping, self.interpolation, block);
        self.filter.apply(&mut block[..count]);
        Written::Sound(count)
    }

    fn advance_slide(&mut self) {
        let last = self.slide_step;
        self.slide += last;
        if (last > 0.0 && self.slide > 0.0) || (last < 0.0 && self.slide < 0.0) {
            self.slide = 0.0;
            self.slide_step = 0.0;
        }
    }
}
