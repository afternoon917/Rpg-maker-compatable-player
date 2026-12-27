//! MIDI with GUS patches: a port of WildMidi 0.5.1 as far as `src/decoder_wildmidi.cpp` uses it,
//! that is with its plain mixer, without reverb.
//!
//! A [`Bank`] is a configuration file (`wildmidi.cfg` or `timidity.cfg`), a [`Song`] a MIDI
//! file with the instruments it needs.

mod config;
mod mixer;
mod patch;
mod sequence;
mod tables;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

pub use mixer::Song;

/// Reads a whole file by the name the configuration gives it (`_WM_BufferFile`).
pub type Load<'a> = dyn FnMut(&str) -> Option<Vec<u8>> + 'a;

/// Memory for the samples of one song, in values of two bytes. The original has no limit.
const SAMPLE_LIMIT: usize = 64 << 20;

/// The instruments that a configuration file names
pub struct Bank {
    patches: config::Patches,
    rate: u16,
}

impl Bank {
    /// `WildMidi_InitVIO`. The error is the text of `WildMidi_GetError`, which can be empty.
    pub fn open(path: &str, rate: u16, load: &mut Load) -> Result<Self, String> {
        let file = load(path).ok_or_else(String::new)?;
        // A soundfont or an FM bank can be given in place of a configuration. Neither is
        // ported.
        let failed = |line, what| format!("Error (_WM_Init:{line}) {what} (Invalid argument)");
        if file.len() >= 8 + 175 * 36 && file.starts_with(b"#OPL_II#") {
            return Err(failed(1802, "(unable to load op2 bank)"));
        }
        if file.len() >= 12 && file.starts_with(b"RIFF") && &file[8..12] == b"sfbk" {
            return Err(failed(1813, "(unable to load soundfont)"));
        }
        let patches = config::read(path, load)?;
        Ok(Self { patches, rate })
    }

    /// `_WM_get_patch_data`: the instrument for a number of bank, drum bit and program. A bank
    /// is completed by bank 0, and that by the nearest instrument.
    fn find(&self, patch: u16) -> Option<u16> {
        let has = |patch: u16| self.patches.contains_key(&patch).then_some(patch);
        if let Some(found) = has(patch) {
            return Some(found);
        }
        let patch = patch & 0xff;
        let program = i32::from(patch & 0x7f);
        (0..=program.max(127 - program)).find_map(|step| {
            let below = (program >= step).then(|| has(patch.wrapping_sub(step as u16)));
            let above = || (program + step <= 127).then(|| has(patch + step as u16));
            below.flatten().or_else(|| above().flatten())
        })
    }

    /// `WildMidi_OpenBuffer`: reads a standard MIDI file and the instruments it needs. `None`
    /// if the library does not open it.
    pub fn song(self: &Arc<Self>, file: &[u8], load: &mut Load) -> Option<Song> {
        let sequence = sequence::read(file, self.rate)?;
        let mut instruments = HashMap::new();
        let mut samples = Vec::new();
        let mut units = SAMPLE_LIMIT;
        for &wanted in &sequence.patches {
            let Some(number) = self.find(wanted) else {
                continue;
            };
            if instruments.contains_key(&number) {
                continue;
            }
            let definition = &self.patches[&number];
            let mut read = load(&definition.file)
                .and_then(|file| patch::read(&file, self.rate, &mut units))
                .unwrap_or_default();
            patch::adjust(&mut read, number, definition, self.rate);
            let instrument = mixer::Instrument {
                note: definition.note,
                first: samples.len(),
                count: read.len(),
            };
            samples.append(&mut read);
            instruments.insert(number, instrument);
        }
        Some(Song::new(
            self.clone(),
            instruments,
            samples,
            sequence,
            self.rate,
        ))
    }
}
