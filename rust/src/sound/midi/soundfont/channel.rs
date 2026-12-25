//! The state of one of the 16 MIDI channels. From FluidSynth 2.6.4 (`src/synth/fluid_chan.c`),
//! Copyright (C) 2003 Peter Hanappe and others, LGPL 2.1 or later.

use super::conversions::{concave, convex};
use super::generator;
use super::tuning::{EQUAL_TUNING, Pitches, TuningId};
use super::wave::Interpolation;

/// The numbers of the MIDI controllers (`fluid_midi_control_change`)
pub mod controller {
    pub const BANK_MSB: u8 = 0;
    pub const MODULATION: u8 = 1;
    pub const PORTAMENTO_TIME: u8 = 5;
    pub const DATA_MSB: u8 = 6;
    pub const VOLUME: u8 = 7;
    pub const BALANCE: u8 = 8;
    pub const PAN: u8 = 10;
    pub const EXPRESSION: u8 = 11;
    pub const BANK_LSB: u8 = 32;
    pub const PORTAMENTO_TIME_LSB: u8 = 37;
    pub const DATA_LSB: u8 = 38;
    pub const VOLUME_LSB: u8 = 39;
    pub const BALANCE_LSB: u8 = 40;
    pub const PAN_LSB: u8 = 42;
    pub const EXPRESSION_LSB: u8 = 43;
    pub const SUSTAIN: u8 = 64;
    pub const PORTAMENTO: u8 = 65;
    pub const SOSTENUTO: u8 = 66;
    pub const LEGATO: u8 = 68;
    pub const SOUND_1: u8 = 70;
    pub const SOUND_7: u8 = 76;
    pub const SOUND_10: u8 = 79;
    pub const PORTAMENTO_CONTROL: u8 = 84;
    pub const EFFECTS_1: u8 = 91;
    pub const EFFECTS_3: u8 = 93;
    pub const EFFECTS_5: u8 = 95;
    pub const NRPN_LSB: u8 = 98;
    pub const NRPN_MSB: u8 = 99;
    pub const RPN_LSB: u8 = 100;
    pub const RPN_MSB: u8 = 101;
    pub const ALL_SOUND_OFF: u8 = 120;
    pub const ALL_CONTROLLERS_OFF: u8 = 121;
    pub const LOCAL_CONTROL: u8 = 122;
    pub const ALL_NOTES_OFF: u8 = 123;
    pub const OMNI_OFF: u8 = 124;
    pub const POLY_OFF: u8 = 126;
    pub const POLY_ON: u8 = 127;
}

pub const DRUM_BANK: u16 = 128;
/// The channel that plays drums (`channum == 9`)
pub const DRUM_CHANNEL: usize = 9;

/// How the bank controllers choose a bank (`fluid_midi_bank_select`)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BankStyle {
    Gm,
    #[default]
    Gs,
    Xg,
    Gm2,
}

/// The mode messages of MIDI (`fluid_channel_mode_flags`)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mode {
    pub is_mono: bool,
    pub is_omni_off: bool,
}

/// Several channels can be a group that the first one, the basic channel, controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Membership {
    /// The channel is disabled.
    None,
    Basic {
        size: usize,
    },
    Member,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldNote {
    pub key: u8,
    pub velocity: u8,
}

/// The keys that are held, the last one plays if the channel is monophonic
/// (`fluid_channel_add_monolist` and others). In polyphonic mode only the last one is kept.
#[derive(Clone, Debug, Default)]
pub struct HeldNotes {
    notes: Vec<HeldNote>,
    /// The key before the last one, where a portamento can start
    pub previous: Option<u8>,
    /// Another key was held when the last one was pressed.
    pub is_legato: bool,
}

impl HeldNotes {
    const MAX_COUNT: usize = 10;

    fn new() -> Self {
        Self {
            notes: Vec::with_capacity(Self::MAX_COUNT),
            ..Self::default()
        }
    }

    fn reset(&mut self) {
        self.notes.clear();
        self.previous = None;
    }

    pub fn last(&self) -> Option<HeldNote> {
        self.notes.last().copied()
    }

    pub fn add(&mut self, note: HeldNote) {
        self.is_legato = !self.notes.is_empty();
        if let Some(last) = self.last() {
            self.previous = Some(last.key);
        }
        if self.notes.len() == Self::MAX_COUNT {
            self.notes.remove(0);
        }
        self.notes.push(note);
    }

    pub fn set_only(&mut self, note: HeldNote) {
        self.add(note);
        self.notes.clear();
        self.notes.push(note);
    }

    /// `None` if the key is not held. Otherwise the note that plays now, if the key was that of
    /// the last one.
    pub fn remove(&mut self, key: u8) -> Option<Option<HeldNote>> {
        let index = self.notes.iter().position(|note| note.key == key)?;
        let was_last = index + 1 == self.notes.len();
        self.notes.remove(index);
        self.is_legato = !self.notes.is_empty();
        if was_last {
            self.previous = Some(key);
        }
        Some(self.last().filter(|_| was_last))
    }

    pub fn clear(&mut self) {
        if let Some(last) = self.last() {
            self.previous = Some(last.key);
            self.notes.clear();
            self.is_legato = false;
        }
    }

    fn keep_last(&mut self) {
        self.notes.drain(..self.notes.len().saturating_sub(1));
    }
}

/// `fluid_channel_t`
#[derive(Clone, Debug)]
pub struct Channel {
    controllers: [u8; 128],
    key_pressures: [u8; 128],
    pub pressure: u8,
    pub pitch_bend: u16,
    /// In semitones
    pub pitch_bend_range: f32,
    /// How many cents the modulation wheel can move the pitch
    pub modulation_range: f32,

    pub is_drum: bool,
    pub bank: u16,
    pub program: u8,
    /// Its index in the soundfont
    pub preset: Option<usize>,
    pub interpolation: Interpolation,

    /// What NRPN messages add to the generators
    pub generators: [f64; generator::COUNT],
    /// What NRPN messages for an AWE32 set instead of the values of the soundfont
    pub overrides: [Option<f32>; generator::COUNT],
    /// The generator that data entries change
    pub nrpn_generator: usize,
    /// The last parameter was a NRPN.
    pub is_nrpn: bool,

    pub mode: Mode,
    pub membership: Membership,
    /// The size of the group that the last "mono" message had
    pub mono_size: usize,

    pub held: HeldNotes,
    /// The key of a monophonic note that a pedal holds
    pub sustained_key: Option<u8>,
    /// The key of the controller for the next portamento
    portamento_key: Option<u8>,
    /// The sostenuto pedal holds the notes before this one.
    pub sostenuto_limit: u32,

    /// The bank of the next tuning that a RPN message chooses
    pub tuning_bank: u8,
    pub tuning: TuningId,
    /// In cents for each key
    pub pitches: Pitches,
}

impl Channel {
    pub fn new() -> Self {
        let mut channel = Self {
            controllers: [0; 128],
            key_pressures: [0; 128],
            pressure: 0,
            pitch_bend: 0,
            pitch_bend_range: 0.0,
            modulation_range: 0.0,
            is_drum: false,
            bank: 0,
            program: 0,
            preset: None,
            interpolation: Interpolation::default(),
            generators: [0.0; generator::COUNT],
            overrides: [None; generator::COUNT],
            nrpn_generator: 0,
            is_nrpn: false,
            mode: Mode::default(),
            membership: Membership::None,
            mono_size: 0,
            held: HeldNotes::new(),
            sustained_key: None,
            portamento_key: None,
            sostenuto_limit: 0,
            tuning_bank: 0,
            tuning: TuningId::default(),
            pitches: EQUAL_TUNING,
        };
        channel.reset(false, BankStyle::default());
        channel
    }

    /// `fluid_channel_reset`. The caller sets the preset.
    pub fn reset(&mut self, is_drum: bool, style: BankStyle) {
        self.sostenuto_limit = 0;
        self.mode = Mode::default();
        self.membership = Membership::None;
        self.mono_size = 0;
        self.held.reset();
        self.held.is_legato = false;
        self.sustained_key = None;
        self.is_drum = is_drum;
        self.bank = if is_drum { DRUM_BANK } else { 0 };
        self.program = 0;
        self.interpolation = Interpolation::Cubic;
        self.tuning_bank = 0;
        self.tuning = TuningId::default();
        self.pitches = EQUAL_TUNING;
        self.nrpn_generator = 0;
        self.is_nrpn = false;

        self.controllers = [0; 128];
        match style {
            BankStyle::Gm2 => self.set(controller::BANK_MSB, if is_drum { 120 } else { 121 }),
            BankStyle::Xg if is_drum => self.set(controller::BANK_MSB, 127),
            _ => {}
        }
        self.reset_playing();
        self.pitch_bend_range = 2.0;
        self.modulation_range = 50.0;
        for number in controller::SOUND_1..=controller::SOUND_10 {
            self.set(number, 64);
        }
        self.set(controller::VOLUME, 100);
        self.set(controller::PAN, 64);
        self.set(controller::BALANCE, 64);
    }

    /// `fluid_channel_init_ctrl` for the message "reset all controllers"
    pub fn reset_controllers(&mut self) {
        for number in 0..controller::ALL_SOUND_OFF {
            let stays = matches!(
                number,
                controller::BANK_MSB
                    | controller::BANK_LSB
                    | controller::VOLUME
                    | controller::VOLUME_LSB
                    | controller::PAN
                    | controller::PAN_LSB
                    | controller::BALANCE
                    | controller::BALANCE_LSB
                    | controller::SOUND_1..=controller::SOUND_10
                    | controller::EFFECTS_1..=controller::EFFECTS_5
            );
            if !stays {
                self.set(number, 0);
            }
        }
        self.reset_playing();
    }

    /// The part of `fluid_channel_init_ctrl` that is the same for all resets
    fn reset_playing(&mut self) {
        self.pressure = 0;
        self.pitch_bend = 0x2000;
        self.generators.fill(0.0);
        self.overrides.fill(None);
        self.portamento_key = None;
        self.key_pressures.fill(0);
        for number in [
            controller::RPN_LSB,
            controller::RPN_MSB,
            controller::NRPN_LSB,
            controller::NRPN_MSB,
            controller::EXPRESSION,
            controller::EXPRESSION_LSB,
        ] {
            self.set(number, 127);
        }
    }

    /// `number` and `value` are at most 127.
    pub fn set(&mut self, number: u8, value: u8) {
        if number == controller::PORTAMENTO_CONTROL {
            self.portamento_key = Some(value);
        }
        self.controllers[usize::from(number & 127)] = value;
    }

    /// Before the value of another parameter comes
    pub fn clear_data(&mut self) {
        self.set(controller::DATA_MSB, 0);
        self.set(controller::DATA_LSB, 0);
    }

    pub fn controller(&self, number: u8) -> u8 {
        self.controllers[usize::from(number & 127)]
    }

    /// A controller that is a switch
    pub fn is_on(&self, number: u8) -> bool {
        self.controller(number) >= 64
    }

    pub fn portamento_key(&self) -> Option<u8> {
        self.portamento_key
    }

    /// The key of the portamento controller counts for one note.
    pub fn take_portamento_key(&mut self) -> Option<u8> {
        self.portamento_key.take()
    }

    pub fn key_pressure(&self, key: u8) -> u8 {
        self.key_pressures[usize::from(key & 127)]
    }

    pub fn set_key_pressure(&mut self, key: u8, value: u8) {
        self.key_pressures[usize::from(key & 127)] = value;
    }

    pub fn is_enabled(&self) -> bool {
        self.membership != Membership::None
    }

    /// `fluid_channel_is_playing_mono`
    pub fn is_mono(&self) -> bool {
        self.mode.is_mono || self.is_on(controller::LEGATO)
    }

    /// `fluid_channel_cc_legato`: the pedal makes a polyphonic channel monophonic.
    pub fn legato_changed(&mut self) {
        if !self.mode.is_mono && !self.is_on(controller::LEGATO) {
            self.held.keep_last();
        }
    }

    /// `fluid_channel_invalid_prev_note_staccato`
    pub fn forget_previous_if_staccato(&mut self) {
        if !self.held.is_legato && !self.is_on(controller::PORTAMENTO) {
            self.held.previous = None;
        }
    }

    /// `fluid_channel_set_bank_msb`
    pub fn set_bank_msb(&mut self, value: u8, style: BankStyle) {
        match style {
            BankStyle::Gm => {}
            BankStyle::Gs => {
                self.bank = u16::from(value) + if self.is_drum { DRUM_BANK } else { 0 };
            }
            BankStyle::Xg => {
                self.is_drum = matches!(value, 120 | 126 | 127);
                if self.is_drum {
                    self.bank = DRUM_BANK;
                }
            }
            BankStyle::Gm2 => match value {
                120 => {
                    self.is_drum = true;
                    self.bank = DRUM_BANK;
                }
                121 => {
                    self.is_drum = false;
                    self.bank &= 127;
                }
                _ => {}
            },
        }
    }

    /// `fluid_channel_set_bank_lsb`
    pub fn set_bank_lsb(&mut self, value: u8, style: BankStyle) {
        if matches!(style, BankStyle::Xg | BankStyle::Gm2) && !self.is_drum {
            self.bank = value.into();
        }
    }

    /// `fluid_channel_get_key_pitch`: in cents, `key` can be out of range
    pub fn key_pitch(&self, key: i32) -> f64 {
        self.pitches[key.clamp(0, 127) as usize]
            + 100.0 * self.generators[generator::COARSE_TUNE]
            + self.generators[generator::FINE_TUNE]
    }

    /// `fluid_channel_portamentotime_with_mode`: the milliseconds from one key to the other. The
    /// controller has two meanings: with `has_lsb` it is a number of 14 bits, otherwise as on
    /// a GS or XG device.
    pub fn portamento_time(&self, from: u8, to: i32, has_lsb: bool) -> u32 {
        const MAX: f64 = 480_000.0;
        let time = self.controller(controller::PORTAMENTO_TIME);
        if has_lsb {
            let lsb = self.controller(controller::PORTAMENTO_TIME_LSB);
            return u32::from(time) << 7 | u32::from(lsb);
        }
        let time = f64::from(time);
        let slow = concave(time);
        let time = MAX / 2.0 * 2.5 * slow * concave(128.0 * slow) + 400.0 * convex(time * 0.25);
        let distance = to.abs_diff(from.into());
        // Whole milliseconds, then a single number
        let time = time.min(MAX) as u32 * distance;
        (time as f32 / 36.0 + 0.5) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(key: u8) -> HeldNote {
        HeldNote { key, velocity: 100 }
    }

    #[test]
    fn last_held_key_plays() {
        let mut held = HeldNotes::new();
        held.add(note(1));
        assert!(!held.is_legato);
        held.add(note(2));
        held.add(note(3));
        assert!(held.is_legato);
        assert_eq!(held.previous, Some(2));
        assert_eq!(held.remove(1), Some(None));
        assert_eq!(held.remove(3), Some(Some(note(2))));
        assert_eq!(held.previous, Some(3));
        assert_eq!(held.remove(9), None);
        assert_eq!(held.remove(2), Some(None));
        assert!(!held.is_legato && held.last().is_none());
    }

    #[test]
    fn only_ten_keys_are_held() {
        let mut held = HeldNotes::new();
        for key in 0..12 {
            held.add(note(key));
        }
        assert_eq!(held.remove(1), None);
        assert_eq!(held.remove(2), Some(None));
    }

    #[test]
    fn banks() {
        let bank = |style, is_drum, msb, lsb| {
            let mut channel = Channel::new();
            channel.reset(is_drum, style);
            channel.set_bank_msb(msb, style);
            channel.set_bank_lsb(lsb, style);
            (channel.bank, channel.is_drum)
        };
        assert_eq!(bank(BankStyle::Gs, false, 8, 1), (8, false));
        assert_eq!(bank(BankStyle::Gs, true, 1, 0), (129, true));
        assert_eq!(bank(BankStyle::Gm, false, 8, 1), (0, false));
        assert_eq!(bank(BankStyle::Xg, false, 127, 1), (128, true));
        assert_eq!(bank(BankStyle::Xg, true, 0, 3), (3, false));
        assert_eq!(bank(BankStyle::Gm2, false, 120, 3), (128, true));
        assert_eq!(bank(BankStyle::Gm2, true, 121, 3), (3, false));
    }

    #[test]
    fn portamento_times() {
        let mut channel = Channel::new();
        channel.set(controller::PORTAMENTO_TIME, 1);
        channel.set(controller::PORTAMENTO_TIME_LSB, 2);
        assert_eq!(channel.portamento_time(60, 72, true), 130);
        channel.set(controller::PORTAMENTO_TIME, 127);
        assert_eq!(channel.portamento_time(0, 36, false), 480_000);
    }
}
