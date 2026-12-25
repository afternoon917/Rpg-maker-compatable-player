//! Modulators: they let a controller, the pitch bend or the velocity of a key change a
//! generator of a voice. From FluidSynth 2.6.4 (`src/synth/fluid_mod.c` and
//! `src/sfloader/fluid_defsfont.c`), Copyright (C) 2003 Peter Hanappe and others, LGPL 2.1 or
//! later.

use super::channel::{Channel, controller};
use super::conversions::{concave, convex};
use super::generator::{self, Generator};

/// Most modulators of a voice, and of a zone of the file (`FLUID_NUM_MOD`)
pub const MAX_COUNT: usize = 64;

/// The numbers of the sources that are no MIDI controllers
pub mod source {
    pub const NONE: u8 = 0;
    pub const VELOCITY: u8 = 2;
    pub const KEY: u8 = 3;
    pub const KEY_PRESSURE: u8 = 10;
    pub const CHANNEL_PRESSURE: u8 = 13;
    pub const PITCH_BEND: u8 = 14;
    pub const PITCH_BEND_RANGE: u8 = 16;
}

/// What makes a voice change
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Controller(u8),
    /// One of [`source`]
    Other(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Linear,
    Concave,
    Convex,
    Switch,
}

/// An input and how its value is brought to the range from 0 or -1 to 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub input: Input,
    pub curve: Curve,
    pub is_negative: bool,
    pub is_bipolar: bool,
}

/// The value is `amount` times those of the two sources.
#[derive(Clone, Copy, Debug)]
pub struct Modulator {
    pub sources: [Source; 2],
    pub destination: u8,
    pub is_absolute: bool,
    pub amount: f64,
}

/// What the sources need to know about the note
#[derive(Clone, Copy, Debug)]
pub struct Note {
    /// The key that is pressed
    pub key: u8,
    /// Key and velocity that sound; the soundfont can set them
    pub sounding_key: i32,
    pub sounding_velocity: i32,
}

impl Source {
    const NONE: Self = Self::linear(Input::Other(source::NONE));

    const fn linear(input: Input) -> Self {
        Self {
            input,
            curve: Curve::Linear,
            is_negative: false,
            is_bipolar: false,
        }
    }

    /// `fluid_zone_mod_source_import_sfont`. The second value is `false` if the curve is
    /// unknown.
    fn from_file(source: u16) -> (Self, bool) {
        let number = (source & 127) as u8;
        let curve = match source >> 10 {
            0 => Some(Curve::Linear),
            1 => Some(Curve::Concave),
            2 => Some(Curve::Convex),
            3 => Some(Curve::Switch),
            _ => None,
        };
        let source = Self {
            input: if source & 1 << 7 != 0 {
                Input::Controller(number)
            } else {
                Input::Other(number)
            },
            curve: curve.unwrap_or(Curve::Linear),
            is_negative: source & 1 << 8 != 0,
            is_bipolar: source & 1 << 9 != 0,
        };
        (source, curve.is_some())
    }

    /// `fluid_mod_check_sources` for one source
    fn is_allowed(&self) -> bool {
        match self.input {
            Input::Controller(number) => !matches!(
                number,
                controller::BANK_MSB
                    | controller::BANK_LSB
                    | controller::DATA_MSB
                    | controller::DATA_LSB
                    | controller::NRPN_LSB..=controller::RPN_MSB
                    | controller::ALL_SOUND_OFF..
            ),
            Input::Other(number) => matches!(
                number,
                source::NONE
                    | source::VELOCITY
                    | source::KEY
                    | source::KEY_PRESSURE
                    | source::CHANNEL_PRESSURE
                    | source::PITCH_BEND
                    | source::PITCH_BEND_RANGE
            ),
        }
    }

    /// `fluid_mod_get_source_value` and `fluid_mod_transform_source_value`
    fn value(&self, channel: &Channel, note: Note) -> f64 {
        let mut range = 128.0;
        let value = match self.input {
            Input::Controller(0) | Input::Other(source::NONE) => return 1.0,
            Input::Controller(controller::PORTAMENTO_CONTROL) => {
                f64::from(channel.portamento_key().unwrap_or(0))
            }
            Input::Controller(number) => f64::from(channel.controller(number)),
            Input::Other(source::VELOCITY) => f64::from(note.sounding_velocity),
            Input::Other(source::KEY) => f64::from(note.sounding_key),
            Input::Other(source::KEY_PRESSURE) => f64::from(channel.key_pressure(note.key)),
            Input::Other(source::CHANNEL_PRESSURE) => f64::from(channel.pressure),
            Input::Other(source::PITCH_BEND) => {
                range = f64::from(0x4000);
                f64::from(channel.pitch_bend)
            }
            Input::Other(source::PITCH_BEND_RANGE) => f64::from(channel.pitch_bend_range),
            Input::Other(_) => 0.0,
        };
        self.transform(value, range)
    }

    fn transform(&self, value: f64, range: f64) -> f64 {
        let max = (range - 1.0) / range;
        let mut value = value / range;
        if self.is_negative {
            value = 1.0 - 1.0 / range - value;
        }
        if self.is_bipolar {
            if value != max {
                value = -1.0 + 2.0 * value;
            }
            let curve = |curve: fn(f64) -> f64| {
                if value >= 0.0 {
                    curve(128.0 * value).min(max)
                } else {
                    -curve(128.0 * -value)
                }
            };
            match self.curve {
                Curve::Linear => value,
                Curve::Concave => curve(concave),
                Curve::Convex => curve(convex),
                Curve::Switch if value >= 0.0 => 1.0,
                Curve::Switch => -1.0,
            }
        } else {
            match self.curve {
                Curve::Linear => value,
                Curve::Concave => concave(128.0 * value).min(max),
                Curve::Convex => convex(128.0 * value).min(max),
                Curve::Switch if value >= 0.5 => 1.0,
                Curve::Switch => 0.0,
            }
        }
    }

    /// Whether its number is that of one of the inputs that can make a note louder
    fn can_change_while_playing(&self) -> bool {
        match self.input {
            Input::Controller(_) => true,
            Input::Other(number) => matches!(
                number,
                source::KEY_PRESSURE | source::CHANNEL_PRESSURE | source::PITCH_BEND
            ),
        }
    }
}

impl Modulator {
    /// `fluid_mod_import_sfont`: from the five numbers of the file. `None` if it changes
    /// another modulator or a generator that is unknown.
    pub fn from_file(
        [source, destination, amount, amount_source, transform]: [u16; 5],
    ) -> Option<Self> {
        let destination = u8::try_from(destination).ok()?;
        if usize::from(destination) >= generator::COUNT {
            return None;
        }
        let (first, is_first_known) = Source::from_file(source);
        let (second, is_second_known) = Source::from_file(amount_source);
        let is_known = is_first_known && is_second_known && matches!(transform, 0 | 2);
        Some(Self {
            sources: [first, second],
            destination,
            is_absolute: transform == 2,
            amount: if is_known {
                f64::from(amount.cast_signed())
            } else {
                0.0
            },
        })
    }

    pub fn destination(&self) -> Generator {
        self.destination.into()
    }

    /// `fluid_mod_test_identity`: whether one replaces the other
    pub fn is_same(&self, other: &Self) -> bool {
        self.destination == other.destination && self.sources == other.sources
    }

    /// `fluid_mod_check_sources`
    pub fn is_allowed(&self) -> bool {
        let [first, second] = &self.sources;
        first.input == Input::Other(source::NONE) || (first.is_allowed() && second.is_allowed())
    }

    /// `fluid_mod_has_source`
    pub fn has_input(&self, input: Input) -> bool {
        self.sources.iter().any(|source| source.input == input)
    }

    /// `fluid_mod_get_value`
    pub fn value(&self, channel: &Channel, note: Note) -> f64 {
        // As in the standard it would not be what soundfonts want, so it does nothing
        if self.is_same(&DEFAULTS[1]) {
            return 0.0;
        }
        let [first, second] = &self.sources;
        let mut first_value = first.value(channel, note);
        if first.input == Input::Controller(controller::MODULATION)
            && matches!(
                self.destination(),
                generator::VIB_LFO_TO_PITCH | generator::MOD_LFO_TO_PITCH
            )
        {
            first_value *= f64::from(channel.modulation_range / 50.0);
        }
        let value = self.amount * first_value * second.value(channel, note);
        if self.is_absolute { value.abs() } else { value }
    }

    /// How much louder than now it can make the note, in centibels: a part of
    /// `fluid_voice_get_lower_boundary_for_attenuation`
    pub fn possible_gain(&self, channel: &Channel, note: Note) -> f64 {
        if self.destination() != generator::ATTENUATION
            || !self.sources.iter().any(Source::can_change_while_playing)
        {
            return 0.0;
        }
        let min = if self.sources.iter().any(|source| source.is_bipolar) || self.amount < 0.0 {
            -self.amount.abs()
        } else {
            0.0
        };
        (self.value(channel, note) - min).max(0.0)
    }
}

/// `fluid_defpreset_noteon_add_mod_to_voice`, the first step: the modulators of a zone, and
/// those of the global zone that they do not replace
pub fn with_global(local: &[Modulator], global: &[Modulator]) -> Vec<Modulator> {
    let is_new = |modulator: &&Modulator| !local.iter().any(|other| other.is_same(modulator));
    let global = global.iter().filter(is_new);
    local
        .iter()
        .chain(global)
        .take(MAX_COUNT)
        .copied()
        .collect()
}

/// `fluid_zone_check_mod` and `fluid_limit_mod_list`: without modulators that cannot work, and
/// only the last of several that are the same
pub fn checked(modulators: &[Modulator]) -> Vec<Modulator> {
    let is_last = |i: usize| {
        let modulator = &modulators[i];
        !modulators[i + 1..]
            .iter()
            .any(|other| other.is_same(modulator))
    };
    let checked = modulators.iter().enumerate();
    checked
        .filter(|&(i, modulator)| modulator.is_allowed() && is_last(i))
        .map(|(_, modulator)| *modulator)
        .take(MAX_COUNT)
        .collect()
}

/// The modulators of every voice if the soundfont has no others (`fluid_synth_init`)
pub const DEFAULTS: [Modulator; 11] = {
    const fn other(number: u8) -> Source {
        Source::linear(Input::Other(number))
    }
    const fn controlled(number: u8) -> Source {
        Source::linear(Input::Controller(number))
    }
    const fn to(sources: [Source; 2], destination: Generator, amount: f64) -> Modulator {
        Modulator {
            sources,
            destination: destination as u8,
            is_absolute: false,
            amount,
        }
    }
    const fn louder(source: Source) -> Modulator {
        let source = Source {
            curve: Curve::Concave,
            is_negative: true,
            ..source
        };
        to([source, Source::NONE], generator::ATTENUATION, 960.0)
    }
    let velocity = other(source::VELOCITY);
    [
        louder(velocity),
        // It does nothing: see `Modulator::value`
        to(
            [
                Source {
                    is_negative: true,
                    ..velocity
                },
                Source {
                    curve: Curve::Switch,
                    ..velocity
                },
            ],
            generator::FILTER_CUTOFF,
            -2400.0,
        ),
        to(
            [other(source::CHANNEL_PRESSURE), Source::NONE],
            generator::VIB_LFO_TO_PITCH,
            50.0,
        ),
        to(
            [controlled(controller::MODULATION), Source::NONE],
            generator::VIB_LFO_TO_PITCH,
            50.0,
        ),
        louder(controlled(controller::VOLUME)),
        to(
            [
                Source {
                    is_bipolar: true,
                    ..controlled(controller::PAN)
                },
                Source::NONE,
            ],
            generator::PAN,
            500.0,
        ),
        louder(controlled(controller::EXPRESSION)),
        to(
            [controlled(controller::EFFECTS_1), Source::NONE],
            generator::REVERB,
            200.0,
        ),
        to(
            [controlled(controller::EFFECTS_3), Source::NONE],
            generator::CHORUS,
            200.0,
        ),
        to(
            [
                Source {
                    is_bipolar: true,
                    ..other(source::PITCH_BEND)
                },
                other(source::PITCH_BEND_RANGE),
            ],
            generator::FINE_TUNE,
            12700.0,
        ),
        to(
            [
                Source {
                    curve: Curve::Concave,
                    is_bipolar: true,
                    ..controlled(controller::BALANCE)
                },
                Source::NONE,
            ],
            generator::BALANCE,
            960.0,
        ),
    ]
};
