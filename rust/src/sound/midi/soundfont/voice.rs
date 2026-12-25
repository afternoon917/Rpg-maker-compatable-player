//! A voice: one zone of an instrument that sounds for a key. From FluidSynth 2.6.4
//! (`src/synth/fluid_voice.c`), Copyright (C) 2003 Peter Hanappe and others, LGPL 2.1 or later.

use super::channel::{Channel, controller};
use super::conversions::{
    amplitude, clip, delay_seconds, frequency, pan, seconds, unlimited_seconds,
};
use super::envelope::{Course, Section};
use super::generator::{self, Generator};
use super::modulator::{self, Input, Modulator, Note};
use super::preset::{Range, Sample};
use super::tone::{LoopMode, Tone};
use super::{BLOCK, RATE};

/// `synth.gain`, which is a single number in the settings
const GAIN: f64 = 0.6_f32 as f64;
/// `synth.min-note-length` (10 milliseconds) in frames
const MIN_LENGTH: u32 = 441;

/// A generator: the value of the soundfont, what the modulators add and what NRPN messages add
#[derive(Clone, Copy, Debug, Default)]
struct Parameter {
    value: f64,
    modulation: f64,
    offset: f64,
}

/// `fluid_voice_status`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Off,
    On,
    /// The key was let go, but a pedal holds the note.
    HeldBySustain,
    HeldBySostenuto,
}

/// What starts a voice
#[derive(Clone, Copy, Debug)]
pub struct NoteStart {
    /// All voices of a key have the same.
    pub id: u32,
    pub channel: u8,
    pub key: u8,
    pub velocity: u8,
    /// In frames since the start of the synthesizer
    pub time: u32,
}

/// The pitch goes from the key `from` to that of the note.
#[derive(Clone, Copy, Debug)]
pub struct Portamento {
    pub from: u8,
    /// See [`Channel::portamento_time`]
    pub has_lsb: bool,
}

/// The zone of the soundfont that a voice plays
#[derive(Clone, Copy, Debug, Default)]
pub struct ZoneOfVoice {
    pub range: Range,
    pub number: usize,
}

/// `fluid_voice_t`
#[derive(Clone, Debug)]
pub struct Voice {
    status: Status,
    channel: Option<u8>,
    pub id: u32,
    pub key: u8,
    velocity: u8,
    start_time: u32,
    /// The key was let go and nothing holds the note.
    pub is_released: bool,
    pub zone: ZoneOfVoice,
    sample: Option<Sample>,
    parameters: [Parameter; generator::COUNT],
    modulators: Vec<Modulator>,
    attenuation: f64,
    /// In cents
    root_key: f64,

    /// A voice that is taken for another note needs a second one until the first has stopped.
    tones: [Tone; 2],
    current: usize,
    is_tone_free: [bool; 2],
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            status: Status::Off,
            channel: None,
            id: 0,
            key: 0,
            velocity: 0,
            start_time: 0,
            is_released: false,
            zone: ZoneOfVoice::default(),
            sample: None,
            parameters: [Parameter::default(); generator::COUNT],
            modulators: Vec::with_capacity(modulator::MAX_COUNT),
            attenuation: 0.0,
            root_key: 0.0,
            tones: [Tone::default(), Tone::default()],
            current: 0,
            is_tone_free: [true; 2],
        }
    }
}

impl Voice {
    /// `_AVAILABLE`: it can be used without a stop of its last note.
    pub fn is_available(&self) -> bool {
        self.status == Status::Off && self.is_tone_free[self.current]
    }

    pub fn is_playing(&self) -> bool {
        self.status != Status::Off
    }

    /// `fluid_voice_is_on`: the key is still pressed.
    pub fn is_on(&self) -> bool {
        self.status == Status::On && !self.is_released
    }

    pub fn is_held_by_sustain(&self) -> bool {
        self.status == Status::HeldBySustain
    }

    pub fn is_held_by_sostenuto(&self) -> bool {
        self.status == Status::HeldBySostenuto
    }

    pub fn is_in(&self, channel: usize) -> bool {
        self.channel.is_some_and(|own| usize::from(own) == channel)
    }

    pub fn channel(&self) -> Option<usize> {
        self.channel.map(usize::from)
    }

    /// The number of the tone that plays the note, for [`Self::tone`]
    pub fn current_tone(&self) -> usize {
        self.current
    }

    pub fn tone(&mut self, index: usize) -> &mut Tone {
        &mut self.tones[index & 1]
    }

    fn now(&mut self) -> &mut Tone {
        &mut self.tones[self.current]
    }

    /// `fluid_voice_get_overflow_prio`: the voice with the lowest number is taken if there is
    /// none left.
    pub fn priority(&self, channel: &Channel, now: u32) -> f32 {
        if !self.is_tone_free[self.current ^ 1] {
            return 999_999.0;
        }
        let mut priority = 0.0;
        if channel.is_drum {
            priority += 4000.0;
        } else if self.is_released {
            priority -= 2000.0;
        } else if self.is_held_by_sustain() || self.is_held_by_sostenuto() {
            priority -= 1000.0;
        }
        let age = now.wrapping_sub(self.start_time).max(1);
        // Each sum is rounded to a single number.
        let sum = |priority: f32, term: f64| (f64::from(priority) + term) as f32;
        priority = sum(priority, 1000.0 * RATE / f64::from(age));
        sum(priority, 500.0 / self.attenuation.max(f64::from(0.1_f32)))
    }

    /// `fluid_voice_init`: takes it for another note. Generators and modulators can be set
    /// before [`Self::start`].
    pub fn prepare(
        &mut self,
        sample: Sample,
        zone: ZoneOfVoice,
        note: NoteStart,
        channel: &Channel,
    ) {
        if !self.is_tone_free[self.current] {
            self.current ^= 1;
        }
        self.zone = zone;
        self.id = note.id;
        self.channel = Some(note.channel);
        self.key = note.key;
        self.velocity = note.velocity;
        self.start_time = note.time;
        self.is_released = false;
        self.sample = Some(sample);
        self.modulators.clear();
        let values = generator::DEFAULTS.iter().zip(&channel.generators);
        for (parameter, (&value, &offset)) in self.parameters.iter_mut().zip(values) {
            *parameter = Parameter {
                value,
                modulation: 0.0,
                offset,
            };
        }
        let tone = self.now();
        tone.start(sample, GAIN);
        tone.interpolation = channel.interpolation;
    }

    /// `fluid_voice_gen_set`
    pub fn set(&mut self, generator: Generator, value: f32) {
        self.parameters[generator].value = value.into();
        if generator == generator::SAMPLE_MODE {
            let tone = self.now();
            tone.loop_mode = LoopMode::from_generator(value.into());
            tone.is_wave_changed = true;
        }
    }

    /// `fluid_voice_gen_incr`
    pub fn add(&mut self, generator: Generator, value: f32) {
        self.parameters[generator].value += f64::from(value);
    }

    /// `fluid_voice_add_mod_local`: `change` is applied to the modulator that is already there,
    /// if there is one among those that the voice had before this list.
    pub fn add_modulators<'a>(
        &mut self,
        modulators: impl IntoIterator<Item = &'a Modulator>,
        change: impl Fn(&mut Modulator, &Modulator),
    ) {
        let count = self.modulators.len();
        for modulator in modulators {
            let mut present = self.modulators[..count].iter_mut();
            if let Some(present) = present.find(|present| present.is_same(modulator)) {
                change(present, modulator);
            } else if self.modulators.len() < modulator::MAX_COUNT {
                self.modulators.push(*modulator);
            }
        }
    }

    fn value(&self, generator: Generator) -> f64 {
        let parameter = &self.parameters[generator];
        parameter.value + parameter.modulation + parameter.offset
    }

    pub fn exclusive_class(&self) -> i32 {
        self.value(generator::EXCLUSIVE_CLASS) as i32
    }

    /// `fluid_voice_get_actual_key`: the soundfont can set another one.
    fn sounding_key(&self) -> i32 {
        let key = self.value(generator::KEY);
        if key >= 0.0 {
            key.min(127.0) as i32
        } else {
            self.key.into()
        }
    }

    fn sounding_velocity(&self) -> i32 {
        let velocity = self.value(generator::VELOCITY);
        if velocity > 0.0 {
            velocity as i32
        } else {
            self.velocity.into()
        }
    }

    fn note(&self) -> Note {
        Note {
            key: self.key,
            sounding_key: self.sounding_key(),
            sounding_velocity: self.sounding_velocity(),
        }
    }

    /// `fluid_voice_start`: the note begins.
    pub fn start(&mut self, channel: &Channel, portamento: Option<Portamento>) {
        const GENERATORS: [Generator; 33] = {
            use generator::*;
            [
                START_OFFSET,
                END_OFFSET,
                LOOP_START_OFFSET,
                LOOP_END_OFFSET,
                MOD_LFO_TO_PITCH,
                VIB_LFO_TO_PITCH,
                MOD_ENV_TO_PITCH,
                FILTER_CUTOFF,
                FILTER_Q,
                MOD_LFO_TO_FILTER,
                MOD_ENV_TO_FILTER,
                MOD_LFO_TO_VOLUME,
                PAN,
                MOD_LFO_DELAY,
                MOD_LFO_FREQUENCY,
                VIB_LFO_DELAY,
                VIB_LFO_FREQUENCY,
                MOD_ENV_DELAY,
                MOD_ENV_ATTACK,
                MOD_ENV_HOLD,
                MOD_ENV_DECAY,
                MOD_ENV_RELEASE,
                VOLUME_ENV_DELAY,
                VOLUME_ENV_ATTACK,
                VOLUME_ENV_HOLD,
                VOLUME_ENV_DECAY,
                VOLUME_ENV_RELEASE,
                KEY,
                VELOCITY,
                ATTENUATION,
                ROOT_KEY,
                PITCH,
                BALANCE,
            ]
        };
        for i in 0..self.modulators.len() {
            let modulator = self.modulators[i];
            let value = modulator.value(channel, self.note());
            self.parameters[modulator.destination()].modulation += value;
        }
        for generator in GENERATORS {
            self.update(generator, channel);
        }
        if let Some(portamento) = portamento {
            self.slide_from(portamento, self.sounding_key(), channel);
        }
        let note = self.note();
        let modulators = self.modulators.iter();
        let gain: f64 = modulators.fold(0.0, |sum, modulator| {
            sum + modulator.possible_gain(channel, note)
        });
        self.now().min_attenuation = (self.attenuation - gain).max(0.0);
        self.status = Status::On;
        self.is_tone_free[self.current] = false;
    }

    /// `fluid_voice_set_param`: from a NRPN message
    pub fn set_offset(&mut self, generator: Generator, offset: f64, channel: &Channel) {
        self.parameters[generator].offset = offset;
        self.update(generator, channel);
    }

    /// `fluid_voice_modulate` and `fluid_voice_modulate_all`: `input` has changed, or any if it
    /// is `None`.
    pub fn modulate(&mut self, input: Option<Input>, channel: &Channel) {
        let mut updated = 0_u64;
        for i in 0..self.modulators.len() {
            let modulator = &self.modulators[i];
            let generator = modulator.destination();
            let is_changed = input.is_none_or(|input| modulator.has_input(input));
            if !is_changed || updated & 1 << generator != 0 {
                continue;
            }
            updated |= 1 << generator;
            let same = self
                .modulators
                .iter()
                .filter(|other| other.destination() == generator);
            let note = self.note();
            let modulation = same.fold(0.0, |sum, other| sum + other.value(channel, note));
            self.parameters[generator].modulation = modulation;
            self.update(generator, channel);
        }
    }

    /// `fluid_voice_calculate_pitch`: the pitch of a key in cents, with the tuning and the scale
    /// of the soundfont
    fn pitch_of(&self, key: i32, channel: &Channel) -> f64 {
        let root_key = clip(self.root_key * f64::from(1.0 / 100.0_f32), 0.0, 127.0);
        let root_pitch = channel.pitches[(root_key + 0.5) as usize & 127];
        let pitch = channel.pitches[key.clamp(0, 127) as usize];
        self.parameters[generator::SCALE_TUNE].value / 100.0 * (pitch - root_pitch) + root_pitch
    }

    fn update_pitch_of_key(&mut self, channel: &Channel) {
        self.parameters[generator::PITCH].value = self.pitch_of(self.sounding_key(), channel);
    }

    /// A part of `fluid_synth_update_voice_tuning_LOCAL`
    pub fn tuning_changed(&mut self, channel: &Channel) {
        self.update_pitch_of_key(channel);
        self.update(generator::PITCH, channel);
    }

    /// `fluid_voice_update_portamento`
    fn slide_from(&mut self, portamento: Portamento, to: i32, channel: &Channel) {
        let from = portamento.from;
        let cents = self.pitch_of(from.into(), channel) - self.pitch_of(to, channel);
        let milliseconds = channel.portamento_time(from, to, portamento.has_lsb);
        let blocks = RATE * f64::from(0.001_f32) * f64::from(milliseconds) / BLOCK as f64 + 0.5;
        self.now().slide(blocks as u32, cents);
    }

    /// `fluid_voice_update_multi_retrigger_attack`: plays another key of a legato.
    pub fn go_on_with(
        &mut self,
        key: u8,
        velocity: u8,
        portamento: Option<Portamento>,
        channel: &Channel,
    ) {
        self.key = key;
        self.velocity = velocity;
        self.modulate(Some(Input::Other(modulator::source::VELOCITY)), channel);
        for generator in [
            generator::KEY_TO_MOD_ENV_HOLD,
            generator::KEY_TO_MOD_ENV_DECAY,
            generator::KEY_TO_VOLUME_ENV_HOLD,
            generator::KEY_TO_VOLUME_ENV_DECAY,
        ] {
            self.update(generator, channel);
        }
        self.tuning_changed(channel);
        self.now().attack_again();
        if let Some(portamento) = portamento {
            self.slide_from(portamento, key.into(), channel);
        }
    }

    /// `fluid_voice_noteoff`: a pedal can hold it.
    pub fn key_released(&mut self, channel: &Channel) {
        if channel.is_on(controller::SOSTENUTO) && channel.sostenuto_limit > self.id {
            self.status = Status::HeldBySostenuto;
        } else if channel.is_on(controller::SUSTAIN) {
            self.status = Status::HeldBySustain;
        } else {
            self.release();
        }
    }

    /// `fluid_voice_release`
    pub fn release(&mut self) {
        self.now().release(MIN_LENGTH);
        self.is_released = true;
    }

    /// The sostenuto pedal is up, but the other one is still down.
    pub fn hold_by_sustain(&mut self) {
        self.status = Status::HeldBySustain;
    }

    /// `fluid_voice_kill_excl`: fast, because another note of the same class begins
    pub fn end_class(&mut self, channel: &Channel) {
        if self.is_playing() {
            self.set(generator::EXCLUSIVE_CLASS, 0.0);
            self.set(generator::VOLUME_ENV_RELEASE, -2000.0);
            self.update(generator::VOLUME_ENV_RELEASE, channel);
            self.now().release(MIN_LENGTH);
        }
    }

    /// `fluid_voice_off`: at once. [`Self::tone_finished`] comes later.
    pub fn stop(&mut self) {
        self.now().stop();
    }

    /// `fluid_rvoice_eventhandler_finished_voice_callback`: the tone will not sound any more.
    pub fn tone_finished(&mut self, tone: usize) {
        self.is_tone_free[tone & 1] = true;
        if tone == self.current {
            self.status = Status::Off;
            self.channel = None;
            self.sample = None;
            self.is_released = true;
        }
    }

    /// `fluid_voice_update_param`: a generator has changed.
    pub fn update(&mut self, generator: Generator, channel: &Channel) {
        use generator::*;

        let value = self.value(generator);
        match generator {
            PAN | BALANCE => {
                let (position, balance) = (self.value(PAN), self.value(BALANCE));
                let level = |amplitude: f64| amplitude * GAIN / 8_388_608.0;
                let [left, right] = &mut self.now().sides;
                left.goal = level(pan(-position) * balance_level(balance));
                right.goal = level(pan(position) * balance_level(-balance));
            }
            ATTENUATION => {
                self.attenuation = clip(value, 0.0, 1440.0);
                let attenuation = self.attenuation;
                self.now().set_attenuation(attenuation);
            }
            PITCH | COARSE_TUNE | FINE_TUNE => {
                self.now().pitch =
                    self.value(PITCH) + 100.0 * self.value(COARSE_TUNE) + self.value(FINE_TUNE);
            }
            ROOT_KEY => self.update_root_key(channel),
            FILTER_CUTOFF => self.now().filter.cutoff = clip(value, 1500.0, 13500.0),
            FILTER_Q => self.now().filter.set_q(clip(value, 0.0, 960.0)),
            MOD_LFO_TO_PITCH => self.now().oscillator_depth.pitch = octaves(value),
            MOD_LFO_TO_VOLUME => {
                self.now().oscillator_depth.volume = clip(value, -960.0, 960.0);
            }
            MOD_LFO_TO_FILTER => self.now().oscillator_depth.cutoff = octaves(value),
            MOD_LFO_DELAY => self.now().oscillator.delay = delay_frames(value),
            MOD_LFO_FREQUENCY => self.now().oscillator.set_step(oscillator_step(value)),
            VIB_LFO_TO_PITCH => self.now().vibrato_depth = octaves(value),
            VIB_LFO_DELAY => self.now().vibrato.delay = delay_frames(value),
            VIB_LFO_FREQUENCY => self.now().vibrato.set_step(oscillator_step(value)),
            MOD_ENV_TO_PITCH => self.now().modulation_depth.pitch = octaves(value),
            MOD_ENV_TO_FILTER => self.now().modulation_depth.cutoff = octaves(value),
            START_OFFSET | START_COARSE_OFFSET => {
                self.update_wave(START_OFFSET, START_COARSE_OFFSET);
            }
            END_OFFSET | END_COARSE_OFFSET => self.update_wave(END_OFFSET, END_COARSE_OFFSET),
            LOOP_START_OFFSET | LOOP_START_COARSE_OFFSET => {
                self.update_wave(LOOP_START_OFFSET, LOOP_START_COARSE_OFFSET);
            }
            LOOP_END_OFFSET | LOOP_END_COARSE_OFFSET => {
                self.update_wave(LOOP_END_OFFSET, LOOP_END_COARSE_OFFSET);
            }
            VOLUME_ENV_DELAY..=VOLUME_ENV_RELEASE
            | KEY_TO_VOLUME_ENV_HOLD
            | KEY_TO_VOLUME_ENV_DECAY => {
                let (section, course) = self.course(generator, VOLUME_ENV_DELAY, channel);
                self.now().volume.set_course(section, course);
            }
            MOD_ENV_DELAY..=KEY_TO_MOD_ENV_DECAY => {
                let (section, course) = self.course(generator, MOD_ENV_DELAY, channel);
                self.now().modulation.set_course(section, course);
            }
            _ => {}
        }
    }

    fn update_root_key(&mut self, channel: &Channel) {
        let Some(sample) = self.sample else {
            return;
        };
        let key = self.parameters[generator::ROOT_KEY].value;
        self.root_key = if key > -1.0 {
            key * 100.0
        } else {
            f64::from(sample.key) * 100.0
        };
        // A rate of 0 makes it infinite, then the first value sounds for ever.
        let root_frequency = frequency(self.root_key - f64::from(sample.correction))
            * (RATE / f64::from(sample.rate));
        self.now().root_frequency = root_frequency;
        self.update_pitch_of_key(channel);
    }

    /// One of the four points of the wave. A coarse step is 32768 values.
    fn update_wave(&mut self, fine: Generator, coarse: Generator) {
        let Some(sample) = self.sample else {
            return;
        };
        let offset = (self.value(coarse) as i32)
            .wrapping_mul(32768)
            .wrapping_add(self.value(fine) as i32);
        let tone = self.now();
        let (point, position) = match fine {
            generator::START_OFFSET => (&mut tone.wave.start, sample.start),
            generator::END_OFFSET => (&mut tone.wave.end, sample.end),
            generator::LOOP_START_OFFSET => (&mut tone.wave.loop_start, sample.loop_start),
            _ => (&mut tone.wave.loop_end, sample.loop_end),
        };
        *point = position.cast_signed().wrapping_add(offset);
        tone.is_wave_changed = true;
    }

    /// The section of an envelope that a generator changes. The generators of both envelopes
    /// have the same order; `first` is the delay.
    fn course(
        &self,
        generator: Generator,
        first: Generator,
        channel: &Channel,
    ) -> (Section, Course) {
        const DELAY: usize = 0;
        const ATTACK: usize = 1;
        const HOLD: usize = 2;
        const DECAY: usize = 3;
        const SUSTAIN: usize = 4;
        // 5 is the release.
        const KEY_TO_HOLD: usize = 6;
        const KEY_TO_DECAY: usize = 7;

        let value = self.value(generator);
        let is_volume = first == generator::VOLUME_ENV_DELAY;
        let blocks = |seconds: f64| (RATE * seconds / BLOCK as f64) as u32;
        match generator - first {
            DELAY => {
                let count = blocks(delay_seconds(clip(value, -12000.0, 5000.0)));
                (Section::Delay, Course::delay(count))
            }
            ATTACK => {
                let count = 1 + blocks(seconds(clip(value, -12000.0, 8000.0)));
                (Section::Attack, Course::attack(count))
            }
            HOLD | KEY_TO_HOLD => {
                let time = self.time_for_key(first + HOLD, first + KEY_TO_HOLD, channel);
                let count = if time <= -32768.0 {
                    0
                } else {
                    blocks_for(time.min(5000.0))
                };
                (Section::Hold, Course::hold(count))
            }
            DECAY | SUSTAIN | KEY_TO_DECAY => {
                let sustain = 1.0 - f64::from(0.001_f32) * self.value(first + SUSTAIN);
                let time = self.time_for_key(first + DECAY, first + KEY_TO_DECAY, channel);
                let count = blocks_for(time.min(8000.0));
                (
                    Section::Decay,
                    Course::decay(count, clip(sustain, 0.0, 1.0)),
                )
            }
            _ => {
                let (shortest, max) = if is_volume {
                    (-7200.0, 1.0)
                } else {
                    (-12000.0, 2.0)
                };
                let count = 1 + blocks(seconds(clip(value, shortest, 8000.0)));
                (Section::Release, Course::release(count, max))
            }
        }
    }

    /// A part of `calculate_hold_decay_buffers`: timecents, shorter or longer for high keys
    fn time_for_key(&self, time: Generator, by_key: Generator, channel: &Channel) -> f64 {
        let key_pitch = channel.key_pitch(self.sounding_key());
        self.value(time) + self.value(by_key) * (60.0 - key_pitch / 100.0)
    }
}

/// The rest of `calculate_hold_decay_buffers`
fn blocks_for(timecents: f64) -> u32 {
    let seconds = unlimited_seconds(timecents.max(-12000.0));
    (RATE * seconds / BLOCK as f64 + 0.5) as u32
}

/// Limits the depth of an oscillator or envelope to 10 octaves.
fn octaves(cents: f64) -> f64 {
    clip(cents, -12000.0, 12000.0)
}

fn delay_frames(timecents: f64) -> u32 {
    (RATE * delay_seconds(clip(timecents, -12000.0, 5000.0))) as u32
}

/// For one block: a wave goes four times from 0 to its highest point or back.
fn oscillator_step(cents: f64) -> f64 {
    4.0 * BLOCK as f64 * frequency(clip(cents, -16000.0, 4500.0)) / RATE
}

/// `fluid_balance` for the left side: it is quieter if the balance is above 0.
fn balance_level(balance: f64) -> f64 {
    if balance <= 0.0 {
        1.0
    } else {
        amplitude(balance)
    }
}
