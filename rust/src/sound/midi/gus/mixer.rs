//! A song that is open: the notes that sound and what the events do to them (`internal_midi.c`,
//! `WM_GetOutput_Linear` and `WildMidi_FastSeek` of `wildmidi_lib.c`).

use std::collections::HashMap;
use std::sync::Arc;

use super::Bank;
use super::config::{CLAMPED, ENVELOPE, LOOP, SUSTAIN};
use super::patch::Sample;
use super::sequence::{Event, Kind, Sequence};
use super::tables::{FREQUENCIES, LIN_VOLUME, PAN_DECIBELS};

/// `HOLD_OFF`: the key is up, but the pedal holds the note
const HELD: u8 = 0x02;
/// `VIB_BLOCK`
const VIBRATO_FRAMES: u32 = 64;
const VIBRATO_RATE: u32 = 5;
const VIBRATO_DEPTH: i16 = 50;
const VIBRATO_LIMIT: i32 = 600;
/// `_WM_MasterVolume`, and `VOL_DIVISOR`
const MASTER_VOLUME: f64 = 948.0 / 1024.0 / 4.0;

/// The instrument of a program, after its file was read
#[derive(Clone, Copy)]
pub struct Instrument {
    /// The key that is played instead of the one in the song, 0 for none
    pub note: u8,
    pub first: usize,
    pub count: usize,
}

#[derive(Clone, Copy, Default)]
struct Channel {
    bank: u8,
    /// Number of the instrument, as `bank << 8 | program`
    patch: Option<u16>,
    hold: u8,
    volume: u8,
    expression: u8,
    balance: i8,
    pan: i8,
    pitch: i16,
    pitch_range: i16,
    pitch_adjust: i32,
    parameter: u16,
    is_unregistered: bool,
    is_drum: bool,
    modulation: u8,
    modulation_range: i16,
}

/// `struct _note`
#[derive(Clone, Copy, Default)]
struct Note {
    channel: u8,
    key: u8,
    velocity: u8,
    fixed_key: u8,
    sample: usize,
    position: u32,
    step: u32,
    envelope_step: i32,
    stage: u8,
    level: i32,
    modes: u8,
    hold: u8,
    is_active: bool,
    /// The note with the same key that follows this one
    next: Option<u16>,
    left: i32,
    right: i32,
    is_released: bool,
    vibrato_depth: i32,
    vibrato_phase: u16,
    vibrato_step: u16,
}

impl Note {
    /// The envelope goes on to a stage.
    fn enter(&mut self, stage: u8, sample: &Sample) {
        self.stage = stage;
        let index = usize::from(stage.min(6));
        let rate = sample.rates[index];
        self.envelope_step = if self.level > sample.targets[index] {
            -rate
        } else {
            rate
        };
    }

    /// `_WM_do_note_off_extra`
    fn release(&mut self, sample: &Sample) {
        self.is_released = false;
        if self.modes & ENVELOPE == 0 {
            self.modes &= !LOOP;
            self.envelope_step = 0;
        } else if self.hold != 0 {
            self.hold |= HELD;
        } else if self.modes & CLAMPED != 0 {
            if self.stage < 5 {
                self.enter(5, sample);
            }
        } else if self.stage < 3 {
            self.enter(3, sample);
        }
    }

    /// Mixes until the output is full, and returns `None`, or until the note ends, and returns
    /// the frame where it ended.
    fn mix(
        &mut self,
        sample: &Sample,
        loudness: &[i32; 1024],
        output: &mut [[i32; 2]],
        mut frame: usize,
    ) -> Option<usize> {
        let data = sample.data.as_slice();
        while let Some(out) = output.get_mut(frame) {
            let at = (self.position >> 10) as usize;
            let (first, second) = match data.get(at..at + 2) {
                Some(&[first, second]) => (first, second),
                _ => (data.get(at).copied().unwrap_or(0), 0),
            };
            let (first, second) = (i32::from(first), i32::from(second));
            let between = (second - first).wrapping_mul((self.position & 1023) as i32) / 1024;
            let amplitude = loudness[(self.level >> 12) as usize & 1023];
            let value = (first + between).wrapping_mul(amplitude) / 1024;
            out[0] = out[0].wrapping_add(value.wrapping_mul(self.left) / 1024);
            out[1] = out[1].wrapping_add(value.wrapping_mul(self.right) / 1024);

            self.position = self.position.wrapping_add(self.step);
            if self.modes & LOOP != 0 {
                if self.position > sample.loop_end {
                    // The original crashes for an empty loop
                    let past = self.position.wrapping_sub(sample.loop_start);
                    let past = past.checked_rem(sample.loop_size).unwrap_or(0);
                    self.position = sample.loop_start.wrapping_add(past);
                }
            } else if self.position >= sample.data_length {
                return Some(frame);
            }

            if self.envelope_step == 0 {
                frame += 1;
                continue;
            }
            self.level = self.level.wrapping_add(self.envelope_step);
            let target = sample.targets[usize::from(self.stage.min(6))];
            let is_on_the_way = if self.envelope_step < 0 {
                self.level > target
            } else {
                self.level < target
            };
            if is_on_the_way {
                frame += 1;
                continue;
            }
            self.level = target;
            match self.stage {
                0 if self.modes & ENVELOPE == 0 => self.envelope_step = 0,
                2 => {
                    if self.modes & SUSTAIN != 0 {
                        self.envelope_step = 0;
                        frame += 1;
                    } else {
                        let stage = if self.modes & CLAMPED != 0 { 5 } else { 4 };
                        self.enter(stage, sample);
                    }
                    // Without sustain the original mixes this frame a second time
                    continue;
                }
                5 => {
                    if self.level == 0 {
                        return Some(frame);
                    }
                    self.modes &= !LOOP;
                    self.envelope_step = 0;
                }
                6 => return Some(frame),
                _ => {
                    self.stage += 1;
                    if self.is_released {
                        self.release(sample);
                    } else {
                        let index = usize::from(self.stage.min(6));
                        let rate = sample.rates[index];
                        let is_above = self.level >= sample.targets[index];
                        self.envelope_step = if is_above { -rate } else { rate };
                    }
                }
            }
            frame += 1;
        }
        None
    }
}

/// `struct _mdi`
pub struct Song {
    bank: Arc<Bank>,
    instruments: HashMap<u16, Instrument>,
    samples: Vec<Sample>,
    events: Vec<Event>,
    /// `current_event`
    next_event: usize,
    /// Frames until the next event
    waiting: u32,
    position: u32,
    length: u32,
    rate: u16,
    channels: [Channel; 16],
    /// Two notes for each key of each channel: the one that sounds and the one that follows
    notes: Vec<Note>,
    /// The notes that sound, in the order in which they are mixed
    sounding: Vec<u16>,
    vibrato_count: u32,
    /// `env_amp_table`
    loudness: Box<[i32; 1024]>,
    mixed: Vec<[i32; 2]>,
}

fn loudness_table() -> Box<[i32; 1024]> {
    Box::new(std::array::from_fn(|level| {
        let exponent = (level as f64 / 1023.0 - 1.0) * 6.0;
        (1024.0 * 2f64.powf(exponent) + 0.5) as i32
    }))
}

/// The frequency of a key, in the unit of the frequencies in a patch times 100. `cents` are
/// below 12800 in a sound file.
fn frequency(cents: u32) -> u32 {
    FREQUENCIES[(cents % 1200) as usize].wrapping_shr(10u32.wrapping_sub(cents / 1200))
}

/// The place of a note in `Song::notes`
fn slot(second: bool, channel: u8, key: u8) -> usize {
    usize::from(second) * 2048 + usize::from(channel) * 128 + usize::from(key)
}

impl Song {
    pub(super) fn new(
        bank: Arc<Bank>,
        instruments: HashMap<u16, Instrument>,
        samples: Vec<Sample>,
        sequence: Sequence,
        rate: u16,
    ) -> Self {
        let mut song = Self {
            bank,
            instruments,
            samples,
            events: sequence.events,
            next_event: 0,
            waiting: 0,
            position: 0,
            length: sequence.frames,
            rate,
            channels: [Channel::default(); 16],
            notes: vec![Note::default(); 4096],
            sounding: Vec::new(),
            vibrato_count: 0,
            loudness: loudness_table(),
            mixed: Vec::new(),
        };
        song.reset();
        song
    }

    /// `approx_total_samples`: the length in frames
    pub fn length(&self) -> u32 {
        self.length
    }

    /// `WildMidi_GetOutput`: fills `output` with stereo samples and returns how many there are.
    /// Fewer than `output` holds means that the song is over; the rest is silence.
    pub fn render(&mut self, output: &mut [i16]) -> usize {
        output.fill(0);
        let frames = output.len() / 2;
        let mut mixed = std::mem::take(&mut self.mixed);
        mixed.clear();
        mixed.resize(frames, [0; 2]);
        let mut done = 0;
        while done < frames {
            if self.waiting == 0 {
                while self.waiting == 0 && self.next_event < self.events.len() {
                    let event = self.events[self.next_event];
                    self.perform(event);
                    // What the end of a track set stays
                    self.waiting = self.waiting.wrapping_add(event.delay);
                    self.next_event += 1;
                }
                if self.waiting == 0 {
                    if self.position >= self.length {
                        break;
                    }
                    let rest = self.length - self.position;
                    self.waiting = rest.min((frames - done) as u32);
                }
            }
            let now = (frames - done).min(self.waiting as usize);
            self.mix(&mut mixed[done..done + now]);
            done += now;
            self.position = self.position.wrapping_add(now as u32);
            self.waiting -= now as u32;
        }
        for (out, value) in output
            .iter_mut()
            .zip(mixed.as_flattened().iter().take(done * 2))
        {
            *out = (*value).clamp(-32768, 32767) as i16;
        }
        self.mixed = mixed;
        done * 2
    }

    /// `WildMidi_FastSeek`: goes to a frame and starts with no note.
    pub fn seek(&mut self, frame: u32) {
        let frame = frame.min(self.length);
        if frame == self.length {
            return;
        }
        if self.position > frame {
            self.next_event = 0;
            self.waiting = 0;
            self.position = 0;
            self.reset();
        }
        let ahead = self.position.wrapping_add(self.waiting);
        if ahead > frame {
            self.waiting = ahead - frame;
            self.position = frame;
        } else {
            self.position = ahead;
            self.waiting = 0;
            while self.waiting == 0 && self.next_event < self.events.len() {
                let event = self.events[self.next_event];
                self.perform(event);
                self.waiting = event.delay;
                let ahead = self.position.wrapping_add(self.waiting);
                if ahead > frame {
                    self.waiting = ahead - frame;
                    self.position = frame;
                } else {
                    self.position = ahead;
                    self.waiting = 0;
                }
                self.next_event += 1;
            }
        }
        for &id in &self.sounding {
            let note = &mut self.notes[usize::from(id)];
            note.is_active = false;
            note.next = None;
        }
        self.sounding.clear();
    }

    /// Mixes all notes, in parts between two steps of the vibrato.
    fn mix(&mut self, output: &mut [[i32; 2]]) {
        let mut rest = output;
        while !rest.is_empty() {
            self.vibrato_count += 1;
            if self.vibrato_count >= VIBRATO_FRAMES {
                self.vibrato_count = 0;
                self.step_vibrato();
            }
            let free = (VIBRATO_FRAMES - self.vibrato_count) as usize;
            let mut length = rest.len().min(free);
            // A note that follows but sounds already: then the order of the notes matters
            let sounds = |next: u16| self.sounding.contains(&next);
            if self.sounding.iter().any(|&id| {
                let next = self.notes[usize::from(id)].next;
                next.is_some_and(sounds)
            }) {
                length = 1;
            }
            self.vibrato_count += length as u32 - 1;
            let (now, later) = rest.split_at_mut(length);
            self.mix_notes(now);
            rest = later;
        }
    }

    fn mix_notes(&mut self, output: &mut [[i32; 2]]) {
        let mut index = 0;
        while let Some(&id) = self.sounding.get(index) {
            let mut id = id;
            let mut frame = 0;
            let is_over = loop {
                let note = &mut self.notes[usize::from(id)];
                let Some(sample) = self.samples.get(note.sample) else {
                    break true;
                };
                let Some(end) = note.mix(sample, &self.loudness, output, frame) else {
                    break false;
                };
                frame = end;
                note.is_active = false;
                let Some(next) = note.next else {
                    break true;
                };
                index = self.replace(index, next);
                id = next;
                self.notes[usize::from(id)].is_active = true;
            };
            if is_over {
                self.sounding.remove(index);
            } else {
                index += 1;
            }
        }
    }

    /// Puts a note in the place of the one at `index` and returns where it is then. The
    /// original links its notes, so a note that sounds already drops others.
    fn replace(&mut self, index: usize, next: u16) -> usize {
        match self.sounding.iter().position(|&id| id == next) {
            Some(before) if before < index => {
                self.sounding.drain(before + 1..=index);
                before
            }
            // Here the original loops forever
            Some(after) if after > index => {
                self.sounding.truncate(after);
                self.sounding[index] = next;
                index
            }
            _ => {
                self.sounding[index] = next;
                index
            }
        }
    }

    fn step_vibrato(&mut self) {
        for index in 0..self.sounding.len() {
            let id = usize::from(self.sounding[index]);
            let note = &mut self.notes[id];
            if note.vibrato_depth != 0 {
                note.vibrato_phase = note.vibrato_phase.wrapping_add(note.vibrato_step);
                self.apply_vibrato(id);
            }
        }
    }

    /// `_WM_update_note_vibrato_at_phase`: a triangle wave
    fn apply_vibrato(&mut self, id: usize) {
        let note = self.notes[id];
        let phase = i32::from(note.vibrato_phase);
        let wave = match phase {
            ..16384 => phase * 2,
            16384..49152 => 65536 - phase * 2,
            _ => phase * 2 - 131072,
        };
        let cents = note.vibrato_depth.wrapping_mul(wave) / 32768;
        self.notes[id].step = self.step_of(&note, cents);
    }

    /// `get_inc_detune`: how far a note goes in its sample for each frame
    fn step_of(&self, note: &Note, cents: i32) -> u32 {
        let Some(sample) = self.samples.get(note.sample) else {
            return 0;
        };
        let key = match note.fixed_key {
            0 => note.key,
            key => key,
        };
        let adjust = self.channels[usize::from(note.channel)].pitch_adjust;
        let played = (i32::from(key) * 100)
            .wrapping_add(adjust)
            .wrapping_add(cents);
        let pivot = i32::from(sample.scale_frequency) * 100;
        let scaled = i64::from(played.wrapping_sub(pivot)) * i64::from(sample.scale_factor) / 1024;
        let played = pivot.wrapping_add(scaled as i32).clamp(0, 12700);
        let per_frame = frequency(played as u32) / (u32::from(self.rate) * 100 / 1024);
        // The original divides by 0 for a patch with a tiny root frequency
        let step = per_frame
            .wrapping_mul(1024)
            .checked_div(sample.step_divisor);
        step.unwrap_or(0)
    }

    /// `set_note_vibrato`
    fn set_vibrato(&mut self, id: usize) {
        let mut note = self.notes[id];
        let channel = &self.channels[usize::from(note.channel)];
        let depth = i32::from(channel.modulation) * i32::from(channel.modulation_range) / 127;
        note.vibrato_depth = match channel.modulation {
            0 => 0,
            _ => depth.min(VIBRATO_LIMIT),
        };
        note.vibrato_phase = 0;
        note.step = self.step_of(&note, 0);
        let rate = u32::from(self.rate);
        note.vibrato_step = match note.vibrato_depth {
            0 => 0,
            _ => (((VIBRATO_RATE * VIBRATO_FRAMES * 65536 + rate / 2) / rate) as u16).max(1),
        };
        self.notes[id] = note;
    }

    /// The notes of a channel that sound
    fn of_channel(&self, channel: u8) -> impl Iterator<Item = usize> + use<> {
        let all = self.sounding.iter().map(|&id| usize::from(id));
        let notes: Vec<usize> = all
            .filter(|&id| self.notes[id].channel == channel)
            .collect();
        notes.into_iter()
    }

    fn set_channel_vibrato(&mut self, channel: u8) {
        for id in self.of_channel(channel) {
            self.set_vibrato(id);
        }
    }

    /// `_WM_AdjustNoteVolumes`, with the settings of the channel `channel`
    fn set_note_volume(&mut self, id: usize, channel: u8) {
        let channel = &self.channels[usize::from(channel)];
        let note = &mut self.notes[id];
        let pan = (i32::from(channel.balance) + i32::from(channel.pan) - 64) as u8;
        let pan = usize::from(pan.min(127));
        let loudness = i32::from(channel.expression) * i32::from(channel.volume) / 127;
        let loudness = i32::from(note.velocity) * loudness / 127;
        // A velocity or volume over 127 is past the table in the original: silent here
        let linear = LIN_VOLUME.get(loudness as usize).copied().unwrap_or(0);
        let linear = f64::from(linear) / 1024.0;
        let side = |decibels: f64| {
            let premix = linear * 10f64.powf(decibels / 20.0) * MASTER_VOLUME;
            (premix * 1024.0) as i32
        };
        note.left = side(PAN_DECIBELS[127 - pan]);
        note.right = side(PAN_DECIBELS[pan]);
    }

    /// A note and the one that follows it
    fn set_both_volumes(&mut self, id: usize, channel: u8) {
        self.set_note_volume(id, channel);
        if let Some(next) = self.notes[id].next {
            self.set_note_volume(usize::from(next), channel);
        }
    }

    fn set_channel_volume(&mut self, channel: u8) {
        for id in self.of_channel(channel) {
            self.set_both_volumes(id, channel);
        }
    }

    /// The note of a key that is down
    fn active(&self, channel: u8, key: u8) -> Option<usize> {
        let both = [slot(false, channel, key), slot(true, channel, key)];
        both.into_iter().find(|&id| self.notes[id].is_active)
    }

    /// `_WM_do_note_off`
    fn note_off(&mut self, channel: u8, key: u8) {
        let Some(id) = self.active(channel, key) else {
            return;
        };
        let note = &mut self.notes[id];
        // Drums play to their end
        if self.channels[usize::from(channel)].is_drum && note.modes & LOOP == 0 {
            return;
        }
        if note.modes & ENVELOPE != 0 && note.stage == 0 {
            // Not before the attack is over
            note.is_released = true;
        } else if let Some(sample) = self.samples.get(note.sample) {
            note.release(sample);
        }
    }

    /// `_WM_do_note_on`
    fn note_on(&mut self, channel: u8, key: u8, velocity: u8) {
        if velocity == 0 {
            self.note_off(channel, key);
            return;
        }
        let state = self.channels[usize::from(channel)];
        let patch = if state.is_drum {
            let drum = u16::from(state.bank) << 8 | u16::from(key) | 0x80;
            self.bank.find(drum)
        } else {
            state.patch
        };
        let Some(patch) = patch else {
            return;
        };
        let instrument = self.instruments.get(&patch).copied();
        let Some(instrument) = instrument else {
            return;
        };
        let pitched = match instrument.note {
            note if state.is_drum && note != 0 => note,
            _ => key,
        };
        // `_WM_get_sample_data`
        let wanted = frequency(u32::from(pitched) * 100) / 100;
        let samples = &self.samples[instrument.first..][..instrument.count];
        let mut chosen = 0;
        if wanted != 0 {
            for (index, sample) in samples.iter().enumerate() {
                if wanted > sample.low {
                    chosen = index;
                    if wanted < sample.high {
                        break;
                    }
                }
            }
        }
        if samples.is_empty() {
            return;
        }
        let sample = instrument.first + chosen;

        let (first, second) = (slot(false, channel, key), slot(true, channel, key));
        // The note that sounds cannot be replaced while it starts
        let is_starting =
            |note: &Note| note.modes & ENVELOPE != 0 && note.stage < 3 && note.hold & HELD == 0;
        let mut id = first;
        if self.notes[first].is_active {
            if is_starting(&self.notes[first]) {
                return;
            }
            self.fade_out(first, second);
            id = second;
        } else if self.notes[second].is_active {
            if is_starting(&self.notes[first]) {
                return;
            }
            self.fade_out(second, first);
        } else {
            // Its place in the list may be taken: then those after it are lost
            match self
                .sounding
                .iter()
                .position(|&id| usize::from(id) == first)
            {
                Some(place) => self.sounding.truncate(place + 1),
                None => self.sounding.push(first as u16),
            }
            self.notes[first].is_active = true;
        }
        let note = &mut self.notes[id];
        note.channel = channel;
        note.key = key;
        note.fixed_key = instrument.note;
        note.sample = sample;
        note.position = 0;
        self.set_vibrato(id);
        let data = &self.samples[sample];
        let note = &mut self.notes[id];
        note.velocity = velocity;
        note.stage = 0;
        note.envelope_step = data.rates[0];
        note.level = 0;
        note.modes = data.modes;
        note.hold = self.channels[usize::from(channel)].hold;
        note.next = None;
        note.is_released = false;
        self.set_note_volume(id, channel);
    }

    /// The note `old` ends quickly and `new` follows it.
    fn fade_out(&mut self, old: usize, new: usize) {
        let note = &mut self.notes[old];
        note.next = Some(new as u16);
        note.stage = 6;
        if let Some(sample) = self.samples.get(note.sample) {
            note.envelope_step = -sample.rates[6];
        }
    }

    /// `_WM_do_control_channel_hold` when the pedal comes up
    fn release_pedal(&mut self, channel: u8) {
        for id in self.of_channel(channel) {
            let note = &mut self.notes[id];
            if note.hold & HELD != 0
                && let Some(sample) = self.samples.get(note.sample)
            {
                if note.modes & ENVELOPE == 0 {
                    note.modes &= !LOOP;
                    note.envelope_step = 0;
                } else if note.modes & CLAMPED != 0 {
                    if note.stage < 5 {
                        note.enter(5, sample);
                    }
                } else if note.stage < 3 {
                    note.enter(3, sample);
                }
            }
            note.hold = 0;
        }
    }

    /// `_WM_do_sysex_gm_reset`
    fn reset(&mut self) {
        let program = self.bank.find(0);
        for index in 0..16u8 {
            let channel = &mut self.channels[usize::from(index)];
            *channel = Channel {
                patch: if index == 9 { None } else { program },
                volume: 100,
                expression: 127,
                balance: 64,
                pan: 64,
                pitch_range: 200,
                parameter: 0xffff,
                modulation_range: VIBRATO_DEPTH,
                // The original keeps these two
                pitch_adjust: channel.pitch_adjust,
                is_unregistered: channel.is_unregistered,
                ..Channel::default()
            };
            self.set_channel_vibrato(index);
        }
        // All notes get the settings of the last channel
        for index in 0..self.sounding.len() {
            self.set_both_volumes(usize::from(self.sounding[index]), 15);
        }
        self.channels[9].is_drum = true;
    }

    /// `_WM_Release_Allowance`: at the end of a track every note is released, and the song
    /// waits until they are over.
    fn release_all(&mut self) {
        let mut longest = 0;
        for &id in &self.sounding {
            let note = &mut self.notes[usize::from(id)];
            let Some(sample) = self.samples.get(note.sample) else {
                continue;
            };
            let left = sample.data_length.wrapping_sub(note.position);
            let release = if note.modes & ENVELOPE != 0 {
                note.stage = note.stage.max(3);
                let rate = sample.rates[usize::from(note.stage.min(6))];
                note.envelope_step = -rate;
                let release = note.level.checked_div(rate).unwrap_or(0) as u32;
                match left.checked_div(note.step) {
                    Some(left) if note.modes & LOOP == 0 => release.min(left),
                    _ => release,
                }
            } else {
                note.modes &= !LOOP;
                left / if note.step != 0 { note.step } else { 1024 }
            };
            longest = longest.max(release);
            note.next = None;
        }
        self.waiting = longest;
    }

    /// The `_WM_do_*` function of an event
    fn perform(&mut self, event: Event) {
        let Event {
            kind,
            channel: number,
            value,
            ..
        } = event;
        let number = number & 0x0f;
        let (key, low) = ((value >> 8) as u8 & 0x7f, value as u8);
        let channel = &mut self.channels[usize::from(number)];
        // Pitch bend range and vibrato depth
        let is_range = !channel.is_unregistered && channel.parameter == 0;
        let is_depth = !channel.is_unregistered && channel.parameter == 5;
        match kind {
            Kind::Nothing => {}
            Kind::NoteOff => self.note_off(number, key),
            Kind::NoteOn => self.note_on(number, key, low),
            Kind::Aftertouch => {
                if let Some(id) = self.active(number, key) {
                    self.notes[id].velocity = low;
                    if let Some(next) = self.notes[id].next {
                        self.notes[usize::from(next)].velocity = low;
                    }
                    self.set_both_volumes(id, number);
                }
            }
            Kind::BankSelect => channel.bank = low,
            Kind::Modulation => {
                if channel.modulation != low {
                    channel.modulation = low;
                    self.set_channel_vibrato(number);
                }
            }
            Kind::DataEntryCoarse => {
                if is_range {
                    let cents = i32::from(channel.pitch_range % 100);
                    channel.pitch_range = (i32::from(low) * 100 + cents) as i16;
                } else if is_depth {
                    channel.modulation_range = (i32::from(low) * 100) as i16;
                    self.set_channel_vibrato(number);
                }
            }
            Kind::DataEntryFine => {
                if is_range {
                    let semitones = i32::from(channel.pitch_range / 100);
                    channel.pitch_range = (semitones * 100 + i32::from(low)) as i16;
                } else if is_depth {
                    let whole = i32::from(channel.modulation_range / 100) * 100;
                    channel.modulation_range = (whole + i32::from(low) * 100 / 128) as i16;
                    self.set_channel_vibrato(number);
                }
            }
            Kind::Volume => {
                channel.volume = low;
                self.set_channel_volume(number);
            }
            Kind::Balance => {
                channel.balance = low as i8;
                self.set_channel_volume(number);
            }
            Kind::Pan => {
                channel.pan = low as i8;
                self.set_channel_volume(number);
            }
            Kind::Expression => {
                channel.expression = low;
                self.set_channel_volume(number);
            }
            Kind::Hold => {
                channel.hold = u8::from(value > 63);
                if value <= 63 {
                    self.release_pedal(number);
                }
            }
            Kind::DataIncrement => {
                if is_range && channel.pitch_range < 0x3fff {
                    channel.pitch_range += 1;
                }
            }
            Kind::DataDecrement => {
                if is_range && channel.pitch_range > 0 {
                    channel.pitch_range -= 1;
                }
            }
            Kind::NonRegisteredFine | Kind::RegisteredFine => {
                channel.parameter = channel.parameter & 0x3f80 | value as u16;
                channel.is_unregistered = kind == Kind::NonRegisteredFine;
            }
            Kind::NonRegisteredCoarse | Kind::RegisteredCoarse => {
                channel.parameter = channel.parameter & 0x7f | (value << 7) as u16;
                channel.is_unregistered = kind == Kind::NonRegisteredCoarse;
            }
            Kind::SoundOff => {
                for id in self.of_channel(number) {
                    self.notes[id].is_active = false;
                    self.notes[id].next = None;
                }
            }
            Kind::ControllersOff => {
                channel.expression = 127;
                channel.parameter = 0xffff;
                channel.pitch_range = 200;
                channel.pitch = 0;
                channel.pitch_adjust = 0;
                channel.hold = 0;
                channel.modulation = 0;
                channel.modulation_range = VIBRATO_DEPTH;
                self.set_channel_vibrato(number);
                self.set_channel_volume(number);
            }
            Kind::NotesOff => {
                if !channel.is_drum {
                    for id in self.of_channel(number) {
                        let note = &mut self.notes[id];
                        if note.modes & ENVELOPE != 0 && note.stage == 0 {
                            note.is_released = true;
                        } else if let Some(sample) = self.samples.get(note.sample) {
                            note.release(sample);
                        }
                    }
                }
            }
            Kind::Program => {
                if channel.is_drum {
                    channel.bank = low;
                } else {
                    let patch = u16::from(channel.bank) << 8 | value as u16;
                    channel.patch = self.bank.find(patch);
                }
            }
            Kind::ChannelPressure => {
                for id in self.of_channel(number) {
                    self.notes[id].velocity = low;
                    if let Some(next) = self.notes[id].next {
                        self.notes[usize::from(next)].velocity = low;
                    }
                    self.set_both_volumes(id, number);
                }
            }
            Kind::Pitch => {
                channel.pitch = value.wrapping_sub(0x2000) as i16;
                let half = if channel.pitch < 0 { 8192 } else { 8191 };
                let bend = i32::from(channel.pitch_range) * i32::from(channel.pitch);
                channel.pitch_adjust = bend / half;
                for id in self.of_channel(number) {
                    if self.notes[id].vibrato_depth == 0 {
                        self.notes[id].step = self.step_of(&self.notes[id], 0);
                    } else {
                        self.apply_vibrato(id);
                    }
                }
            }
            Kind::DrumChannel => {
                channel.is_drum = value > 0;
                channel.patch = if value > 0 { None } else { self.bank.find(0) };
            }
            Kind::Reset => self.reset(),
            Kind::EndOfTrack => self.release_all(),
        }
    }
}
