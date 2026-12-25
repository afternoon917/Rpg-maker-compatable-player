//! The parameters of a voice. A generator is one of them; the soundfont and MIDI messages set
//! and change it. From FluidSynth 2.6.4 (`src/synth/fluid_gen.c`), Copyright (C) 2003 Peter
//! Hanappe and others, LGPL 2.1 or later.

/// Number of a generator: 0 to 58 as in the file, then those of FluidSynth
pub type Generator = usize;

pub const START_OFFSET: Generator = 0;
pub const END_OFFSET: Generator = 1;
pub const LOOP_START_OFFSET: Generator = 2;
pub const LOOP_END_OFFSET: Generator = 3;
pub const START_COARSE_OFFSET: Generator = 4;
pub const MOD_LFO_TO_PITCH: Generator = 5;
pub const VIB_LFO_TO_PITCH: Generator = 6;
pub const MOD_ENV_TO_PITCH: Generator = 7;
pub const FILTER_CUTOFF: Generator = 8;
pub const FILTER_Q: Generator = 9;
pub const MOD_LFO_TO_FILTER: Generator = 10;
pub const MOD_ENV_TO_FILTER: Generator = 11;
pub const END_COARSE_OFFSET: Generator = 12;
pub const MOD_LFO_TO_VOLUME: Generator = 13;
pub const CHORUS: Generator = 15;
pub const REVERB: Generator = 16;
pub const PAN: Generator = 17;
pub const MOD_LFO_DELAY: Generator = 21;
pub const MOD_LFO_FREQUENCY: Generator = 22;
pub const VIB_LFO_DELAY: Generator = 23;
pub const VIB_LFO_FREQUENCY: Generator = 24;
pub const MOD_ENV_DELAY: Generator = 25;
pub const MOD_ENV_ATTACK: Generator = 26;
pub const MOD_ENV_HOLD: Generator = 27;
pub const MOD_ENV_DECAY: Generator = 28;
pub const MOD_ENV_SUSTAIN: Generator = 29;
pub const MOD_ENV_RELEASE: Generator = 30;
pub const KEY_TO_MOD_ENV_HOLD: Generator = 31;
pub const KEY_TO_MOD_ENV_DECAY: Generator = 32;
pub const VOLUME_ENV_DELAY: Generator = 33;
pub const VOLUME_ENV_ATTACK: Generator = 34;
pub const VOLUME_ENV_HOLD: Generator = 35;
pub const VOLUME_ENV_DECAY: Generator = 36;
pub const VOLUME_ENV_SUSTAIN: Generator = 37;
pub const VOLUME_ENV_RELEASE: Generator = 38;
pub const KEY_TO_VOLUME_ENV_HOLD: Generator = 39;
pub const KEY_TO_VOLUME_ENV_DECAY: Generator = 40;
pub const INSTRUMENT: Generator = 41;
pub const KEY_RANGE: Generator = 43;
pub const VELOCITY_RANGE: Generator = 44;
pub const LOOP_START_COARSE_OFFSET: Generator = 45;
pub const KEY: Generator = 46;
pub const VELOCITY: Generator = 47;
pub const ATTENUATION: Generator = 48;
pub const LOOP_END_COARSE_OFFSET: Generator = 50;
pub const COARSE_TUNE: Generator = 51;
pub const FINE_TUNE: Generator = 52;
pub const SAMPLE: Generator = 53;
pub const SAMPLE_MODE: Generator = 54;
pub const SCALE_TUNE: Generator = 56;
pub const EXCLUSIVE_CLASS: Generator = 57;
pub const ROOT_KEY: Generator = 58;
/// Not in the file: the pitch of the key
pub const PITCH: Generator = 59;
/// Not in the file: controller 8
pub const BALANCE: Generator = 60;

/// With two for a filter that is not there
pub const COUNT: usize = 63;

/// `gen_info`: the value before anything has changed it
pub const DEFAULTS: [f64; COUNT] = {
    let mut values = [0.0; COUNT];
    values[FILTER_CUTOFF] = 13500.0;
    values[SCALE_TUNE] = 100.0;
    let unset = [KEY, VELOCITY, ROOT_KEY];
    let mut i = 0;
    while i < unset.len() {
        values[unset[i]] = -1.0;
        i += 1;
    }
    let short_times = [
        MOD_LFO_DELAY,
        VIB_LFO_DELAY,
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
    ];
    let mut i = 0;
    while i < short_times.len() {
        values[short_times[i]] = -12000.0;
        i += 1;
    }
    values
};

/// What one step of a NRPN message changes
const MESSAGE_STEPS: [u8; COUNT] = [
    1, 1, 1, 1, 1, 2, 2, 2, 2, 1, 2, 2, 1, 1, 0, 1, 1, 1, 0, 0, 0, 2, 4, 2, 4, 2, 2, 2, 2, 1, 2, 1,
    1, 2, 2, 2, 2, 1, 2, 1, 1, 0, 0, 0, 0, 1, 0, 1, 1, 0, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 2, 1,
];

/// `fluid_gen_scale_nrpn`: the value of a NRPN message, 0 to 16383, in the unit of the generator
pub fn message_value(generator: Generator, data: i32) -> f64 {
    f64::from((data - 8192) * i32::from(MESSAGE_STEPS[generator]))
}
