//! Tunings: MIDI messages can give each key another pitch. From FluidSynth 2.6.4
//! (`src/synth/fluid_tuning.c`), Copyright (C) 2003 Peter Hanappe and others, LGPL 2.1 or
//! later.

use std::collections::BTreeMap;

/// Bank and program, both from 0 to 127
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct TuningId {
    pub bank: u8,
    pub program: u8,
}

/// The pitch of each key in cents
pub type Pitches = [f64; 128];

pub const EQUAL_TUNING: Pitches = {
    let mut pitches = [0.0; 128];
    let mut key = 0;
    while key < 128 {
        pitches[key] = key as f64 * 100.0;
        key += 1;
    }
    pitches
};

/// All that messages have changed. The others are equal tunings.
#[derive(Debug, Default)]
pub struct Tunings {
    changed: BTreeMap<TuningId, Box<Pitches>>,
}

impl Tunings {
    pub fn get(&self, id: TuningId) -> &Pitches {
        self.changed
            .get(&id)
            .map_or(&EQUAL_TUNING, |pitches| pitches)
    }

    pub fn reset(&mut self, id: TuningId) {
        self.changed.remove(&id);
    }

    /// `fluid_synth_tune_notes`
    pub fn tune_keys(&mut self, id: TuningId, keys: impl IntoIterator<Item = (u8, f64)>) {
        let pitches = self
            .changed
            .entry(id)
            .or_insert_with(|| Box::new(EQUAL_TUNING));
        for (key, pitch) in keys {
            pitches[usize::from(key & 127)] = pitch;
        }
    }

    /// `fluid_tuning_set_octave`: the same differences from the equal tuning in each octave
    pub fn tune_octaves(&mut self, id: TuningId, differences: &[f64; 12]) {
        let mut pitches = EQUAL_TUNING;
        for (pitch, difference) in pitches.iter_mut().zip(differences.iter().cycle()) {
            *pitch += difference;
        }
        self.changed.insert(id, Box::new(pitches));
    }
}
