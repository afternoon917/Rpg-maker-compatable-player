//! Controllers, registered parameters (RPN) and others (NRPN), channel modes and system
//! exclusive messages. From FluidSynth 2.6.4 (`src/synth/fluid_synth.c`), Copyright (C) 2003
//! Peter Hanappe and others, LGPL 2.1 or later.

use super::channel::{BankStyle, DRUM_BANK, Membership, Mode, controller};
use super::conversions::{cents, timecents};
use super::generator::{self, Generator};
use super::modulator::{Input, source};
use super::synth::{CHANNEL_COUNT, Synthesizer};
use super::sysex::Command;
use super::tuning::TuningId;

impl Synthesizer {
    /// `fluid_synth_cc`
    pub fn change_controller(&mut self, channel: usize, number: u8, value: u8) {
        if self.channels[channel].is_enabled() {
            self.control(channel, number, value);
            return;
        }
        // The channel before a monophonic group changes all channels of the group.
        let first = (channel + 1) % CHANNEL_COUNT;
        let state = &self.channels[first];
        if let Membership::Basic { size } = state.membership
            && state.mode.is_mono
            && state.mode.is_omni_off
        {
            for channel in first..first + size {
                self.control(channel, number, value);
            }
        }
    }

    /// `fluid_synth_cc_LOCAL`
    fn control(&mut self, channel: usize, number: u8, value: u8) {
        let state = &mut self.channels[channel];
        let last_value = state.controller(number);
        state.set(number, value);
        match number {
            controller::LOCAL_CONTROL => {}
            controller::OMNI_OFF..=controller::POLY_ON => self.change_mode(channel, number, value),
            controller::LEGATO => state.legato_changed(),
            controller::PORTAMENTO => state.forget_previous_if_staccato(),
            controller::SUSTAIN => {
                if value < 64 {
                    self.end_sustain(channel);
                }
            }
            controller::SOSTENUTO => {
                if value < 64 {
                    self.end_sostenuto(channel);
                } else if last_value < 64 {
                    state.sostenuto_limit = self.next_note;
                }
            }
            controller::BANK_MSB => state.set_bank_msb(value, self.bank_style),
            controller::BANK_LSB => state.set_bank_lsb(value, self.bank_style),
            controller::ALL_NOTES_OFF => self.release_channel(channel),
            controller::ALL_SOUND_OFF => self.stop_channel(channel),
            controller::ALL_CONTROLLERS_OFF => self.reset_controllers(channel),
            controller::DATA_MSB | controller::DATA_LSB => self.enter_data(channel, number),
            controller::NRPN_MSB => {
                state.set(controller::NRPN_LSB, 0);
                state.clear_data();
                state.nrpn_generator = 0;
                state.is_nrpn = true;
            }
            controller::NRPN_LSB => {
                state.clear_data();
                if state.controller(controller::NRPN_MSB) == 120 {
                    let step = match value {
                        ..=100 => value.into(),
                        101 => 1000,
                        102 => 10000,
                        _ => 0,
                    };
                    state.nrpn_generator = state.nrpn_generator.saturating_add(step);
                }
                state.is_nrpn = true;
            }
            controller::RPN_MSB | controller::RPN_LSB => {
                state.is_nrpn = false;
                state.clear_data();
            }
            _ => {
                self.has_portamento_lsb |= number == controller::PORTAMENTO_TIME_LSB;
                self.modulate(channel, Some(Input::Controller(number)));
            }
        }
    }

    fn reset_controllers(&mut self, channel: usize) {
        self.channels[channel].reset_controllers();
        self.end_sustain(channel);
        self.end_sostenuto(channel);
        self.modulate(channel, None);
    }

    /// `fluid_synth_damp_voices_by_sustain_LOCAL`
    fn end_sustain(&mut self, channel: usize) {
        let state = &mut self.channels[channel];
        for voice in &mut self.voices {
            if voice.is_in(channel) && voice.is_held_by_sustain() {
                state.sustained_key.take_if(|key| *key == voice.key);
                voice.release();
            }
        }
    }

    /// `fluid_synth_damp_voices_by_sostenuto_LOCAL`
    fn end_sostenuto(&mut self, channel: usize) {
        let state = &mut self.channels[channel];
        for voice in &mut self.voices {
            if !voice.is_in(channel) || !voice.is_held_by_sostenuto() {
                continue;
            }
            if state.is_on(controller::SUSTAIN) {
                voice.hold_by_sustain();
            } else {
                state.sustained_key.take_if(|key| *key == voice.key);
                voice.release();
            }
        }
    }

    /// The messages for monophonic and polyphonic mode and which channels belong together
    fn change_mode(&mut self, channel: usize, message: u8, value: u8) {
        let state = &self.channels[channel];
        let Membership::Basic { size: old_size } = state.membership else {
            return;
        };
        let mut mode = state.mode;
        let mut mono_size = state.mono_size;
        match message {
            controller::POLY_OFF => {
                mode.is_mono = true;
                mono_size = value.into();
            }
            controller::POLY_ON => mode.is_mono = false,
            controller::OMNI_OFF => mode.is_omni_off = true,
            _ => mode.is_omni_off = false,
        }
        let wanted = if mode.is_mono && mode.is_omni_off {
            mono_size
        } else {
            0
        };
        let Some(size) = self.possible_group(channel, mode, wanted) else {
            return;
        };
        self.channels[channel].mono_size = mono_size;
        // `fluid_synth_reset_basic_channel_LOCAL`
        for channel in channel..channel + old_size {
            for voice in &mut self.voices {
                if voice.is_playing() && !voice.is_released && voice.is_in(channel) {
                    voice.release();
                }
            }
            let state = &mut self.channels[channel];
            state.mode = Mode::default();
            state.membership = Membership::None;
        }
        self.set_group(channel, mode, size);
    }

    /// `fluid_synth_check_next_basic_channel`: how many channels the group has. 0 is all until
    /// the next group. `None` if there are not enough.
    fn possible_group(&self, first: usize, mode: Mode, wanted: usize) -> Option<usize> {
        if mode.is_omni_off && !mode.is_mono {
            return Some(1);
        }
        let mut others = self.channels.iter().skip(first + 1);
        let next = others.position(|other| matches!(other.membership, Membership::Basic { .. }));
        let free = next.map_or(CHANNEL_COUNT - first, |distance| distance + 1);
        if wanted == 0 {
            Some(free)
        } else {
            (wanted <= free).then_some(wanted)
        }
    }

    /// `fluid_synth_set_basic_channel_LOCAL`
    pub fn set_group(&mut self, first: usize, mode: Mode, size: usize) {
        for channel in first..first + size {
            self.release_channel(channel);
            let state = &mut self.channels[channel];
            state.mode = mode;
            state.membership = if channel == first {
                Membership::Basic { size }
            } else {
                Membership::Member
            };
        }
    }

    /// The value of the parameter that was chosen before
    fn enter_data(&mut self, channel: usize, number: u8) {
        let state = &mut self.channels[channel];
        let msb = state.controller(controller::DATA_MSB);
        let lsb = state.controller(controller::DATA_LSB);
        let data = i32::from(msb) << 7 | i32::from(lsb);
        if state.is_nrpn {
            let parameter = state.controller(controller::NRPN_LSB);
            match state.controller(controller::NRPN_MSB) {
                // A generator of the soundfont. The MSB comes last.
                120 if parameter < 100 => {
                    if number == controller::DATA_MSB {
                        let generator = std::mem::take(&mut state.nrpn_generator);
                        if generator < generator::COUNT {
                            let value = generator::message_value(generator, data);
                            self.set_generator(channel, generator, value);
                        }
                    }
                }
                127 => self.change_awe32_parameter(channel, parameter, data, lsb),
                // The vibrato of a GS device
                1 if self.bank_style == BankStyle::Gs && matches!(parameter, 8..=10) => {
                    self.change_controller(channel, controller::SOUND_7 + (parameter - 8), msb);
                }
                _ => {}
            }
            return;
        }
        if state.controller(controller::RPN_MSB) != 0 {
            return;
        }
        match state.controller(controller::RPN_LSB) {
            0 => {
                state.pitch_bend_range = f32::from(msb) + f32::from(lsb) / 100.0;
                self.modulate(channel, Some(Input::Other(source::PITCH_BEND_RANGE)));
            }
            1 => {
                let cents = (data - 8192) as f32 * (100.0 / 8192.0);
                self.set_generator(channel, generator::FINE_TUNE, cents.into());
            }
            2 => {
                let semitones = f64::from(msb) - 64.0;
                self.set_generator(channel, generator::COARSE_TUNE, semitones);
            }
            3 => {
                let tuning = TuningId {
                    bank: state.tuning_bank,
                    program: msb,
                };
                self.use_tuning(channel, tuning, true);
            }
            4 => state.tuning_bank = msb,
            5 if !state.is_drum => {
                state.modulation_range = f32::from(msb) * 100.0 + f32::from(lsb) * 100.0 / 128.0;
                self.modulate(channel, Some(Input::Controller(controller::MODULATION)));
            }
            _ => {}
        }
    }

    /// `fluid_synth_set_gen_LOCAL`
    fn set_generator(&mut self, channel: usize, generator: Generator, value: f64) {
        self.channels[channel].generators[generator] = value;
        let state = &self.channels[channel];
        for voice in self.voices.iter_mut().filter(|voice| voice.is_in(channel)) {
            voice.set_offset(generator, value, state);
        }
    }

    /// `fluid_synth_process_awe32_nrpn_LOCAL`: `parameter` is that of a sound card of the time.
    /// 8192 is the middle of `data`; some parameters only have the lower 7 bits.
    fn change_awe32_parameter(&mut self, channel: usize, parameter: u8, data: i32, lsb: u8) {
        use generator::*;

        let time = |max: i32, milliseconds: f64| {
            let count = (data - 8192).clamp(0, max);
            timecents(f64::from(count) * (milliseconds / 1000.0))
        };
        let depth = |min: i32, max: i32, unit: f64| f64::from((data - 8192).clamp(min, max)) * unit;
        let low = f64::from(lsb);
        let speed = cents(low * 0.084);
        let sustain = low * (0.75 * 10.0);
        let (generator, value, is_immediate) = match parameter {
            0 => (MOD_LFO_DELAY, time(5900, 4.0), false),
            1 => (MOD_LFO_FREQUENCY, speed, true),
            2 => (VIB_LFO_DELAY, time(5900, 4.0), false),
            3 => (VIB_LFO_FREQUENCY, speed, true),
            4 => (MOD_ENV_DELAY, time(5900, 4.0), false),
            5 => (MOD_ENV_ATTACK, time(5940, 1.0), false),
            6 => (MOD_ENV_HOLD, time(8191, 1.0), false),
            7 => (MOD_ENV_DECAY, time(5940, 4.0), false),
            8 => (MOD_ENV_SUSTAIN, sustain, false),
            9 => (MOD_ENV_RELEASE, time(5940, 4.0), false),
            10 => (VOLUME_ENV_DELAY, time(5900, 4.0), false),
            11 => (VOLUME_ENV_ATTACK, time(5940, 1.0), false),
            12 => (VOLUME_ENV_HOLD, time(8191, 1.0), false),
            13 => (VOLUME_ENV_DECAY, time(5940, 4.0), false),
            14 => (VOLUME_ENV_SUSTAIN, sustain, false),
            15 => (VOLUME_ENV_RELEASE, time(5940, 4.0), false),
            16 => {
                self.bend_pitch(channel, data as u16);
                return;
            }
            17 => (MOD_LFO_TO_PITCH, depth(-127, 127, 9.375), true),
            18 => (VIB_LFO_TO_PITCH, depth(-127, 127, 9.375), true),
            19 => (MOD_ENV_TO_PITCH, depth(-127, 127, 9.375), false),
            20 => (MOD_LFO_TO_VOLUME, low * (0.1875 * 10.0), true),
            21 => (FILTER_CUTOFF, low * 59.0 + 4500.0, true),
            22 => (FILTER_Q, low * ((22.0 / 127.0) * 10.0), true),
            23 => (MOD_LFO_TO_FILTER, depth(-64, 63, 56.25), true),
            24 => (MOD_ENV_TO_FILTER, depth(-127, 127, 56.25), false),
            // Chorus and reverb, which are off, and what the card did not have
            _ => return,
        };
        let value = value as f32;
        self.channels[channel].overrides[generator] = Some(value);
        if is_immediate {
            let state = &self.channels[channel];
            for voice in &mut self.voices {
                if voice.is_playing() && voice.is_in(channel) {
                    voice.set(generator, value);
                    voice.update(generator, state);
                }
            }
        }
    }

    /// `fluid_synth_activate_tuning`
    fn use_tuning(&mut self, channel: usize, tuning: TuningId, is_immediate: bool) {
        let state = &mut self.channels[channel];
        state.tuning = tuning;
        state.pitches = *self.tunings.get(tuning);
        if is_immediate {
            self.retune_voices(channel);
        }
    }

    /// `fluid_synth_replace_tuning_LOCK`: after a change, for all channels that use it
    fn tuning_changed(&mut self, tuning: TuningId, is_immediate: bool) {
        for channel in 0..CHANNEL_COUNT {
            if self.channels[channel].tuning == tuning {
                self.use_tuning(channel, tuning, is_immediate);
            }
        }
    }

    /// `fluid_synth_update_voice_tuning_LOCAL`
    fn retune_voices(&mut self, channel: usize) {
        let state = &self.channels[channel];
        for voice in &mut self.voices {
            if voice.is_on() && voice.is_in(channel) {
                voice.tuning_changed(state);
            }
        }
    }

    /// `fluid_synth_sysex`
    pub fn run(&mut self, command: Command) {
        match command {
            Command::Reset(style) => self.reset(style),
            Command::SetDrums { channel, is_drum } => {
                if self.bank_style == BankStyle::Gs {
                    self.channels[channel].is_drum = is_drum;
                    self.reset_controllers(channel);
                    self.channels[channel].bank = if is_drum { DRUM_BANK } else { 0 };
                    self.change_program(channel, 0);
                }
            }
            Command::TuneKeys {
                tuning,
                keys,
                is_immediate,
            } => {
                self.tunings.tune_keys(tuning, keys);
                self.tuning_changed(tuning, is_immediate);
            }
            Command::TuneOctaves {
                differences,
                channels,
                is_immediate,
            } => {
                let tuning = TuningId::default();
                self.tunings.tune_octaves(tuning, &differences);
                self.tuning_changed(tuning, is_immediate);
                for channel in (0..CHANNEL_COUNT).filter(|channel| channels & 1 << channel != 0) {
                    self.use_tuning(channel, tuning, is_immediate);
                }
            }
        }
    }
}
