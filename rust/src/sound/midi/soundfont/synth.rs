//! The synthesizer: gives the notes of 16 channels to 256 voices. From FluidSynth 2.6.4
//! (`src/synth/fluid_synth.c`, `fluid_synth_monopoly.c`), Copyright (C) 2003 Peter Hanappe and
//! others, LGPL 2.1 or later.

use std::sync::Arc;

use super::channel::{BankStyle, Channel, DRUM_BANK, DRUM_CHANNEL, HeldNote, Mode, controller};
use super::dither::Dither;
use super::mixer::{MAX_BLOCKS, Mixer};
use super::modulator::{Input, source};
use super::tuning::{TuningId, Tunings};
use super::voice::{NoteStart, Portamento, Voice, ZoneOfVoice};
use super::wave::Interpolation;
use super::{BLOCK, SoundFont, filter};

/// `synth.polyphony`: the default, and what the original sets
const VOICE_COUNT: usize = 256;
pub const CHANNEL_COUNT: usize = 16;

/// A tone of a voice that sounds
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ToneId {
    voice: usize,
    tone: usize,
}

/// `fluid_synth_t`
pub struct Synthesizer {
    font: Arc<SoundFont>,
    pub(super) channels: Vec<Channel>,
    pub(super) voices: Vec<Voice>,
    pub(super) bank_style: BankStyle,
    pub(super) tunings: Tunings,
    /// A song has sent the lower part of the portamento time, so the time has 14 bits.
    pub(super) has_portamento_lsb: bool,

    /// Number of the next note
    pub(super) next_note: u32,
    /// Number of the voices that start now
    note: u32,
    /// The key from that the pitch of the next voices slides
    portamento_from: Option<u8>,
    /// Zones that the next note leaves out because their voices go on from the last one. See
    /// `PresetZone::first_zone`.
    skipped_zones: Vec<usize>,

    /// The tones that sound, in the order in which they are added to each other
    active: Vec<ToneId>,
    /// Those that have finished since the last block. FluidSynth has no room for more than
    /// [`VOICE_COUNT`]: see [`Self::finish`].
    finished: Vec<ToneId>,
    /// How many tones have finished since the last message
    finished_count: usize,
    mixer: Mixer,
    dither: Dither,
    /// Frames made so far
    time: u32,
    /// The part of the mixer that was not yet read, in frames
    unread: std::ops::Range<usize>,
}

impl Synthesizer {
    /// `written`: how many frames another synthesizer has already made. The noise goes on there.
    pub fn new(font: Arc<SoundFont>, written: usize) -> Self {
        filter::prepare_tables();
        let mut synth = Self {
            font,
            channels: vec![Channel::new(); CHANNEL_COUNT],
            // Not `vec!`: a clone has no room for the modulators.
            voices: std::iter::repeat_with(Voice::default)
                .take(VOICE_COUNT)
                .collect(),
            bank_style: BankStyle::default(),
            tunings: Tunings::default(),
            has_portamento_lsb: false,
            next_note: 0,
            note: 0,
            portamento_from: None,
            skipped_zones: Vec::with_capacity(VOICE_COUNT),
            active: Vec::with_capacity(VOICE_COUNT),
            finished: Vec::with_capacity(VOICE_COUNT),
            finished_count: 0,
            mixer: Mixer::new(),
            dither: Dither::new(written),
            time: 0,
            unread: 0..0,
        };
        synth.reset(BankStyle::default());
        for index in 0..CHANNEL_COUNT {
            synth.change_program(index, 0);
            // `fluid_synth_set_interp_method`: the player asks for this only here, so a reset
            // message in a song takes it back.
            synth.channels[index].interpolation = Interpolation::Linear;
        }
        synth
    }

    /// `fluid_synth_system_reset`, for one of the messages that say how banks are chosen
    pub fn reset(&mut self, style: BankStyle) {
        self.bank_style = style;
        for voice in self.voices.iter_mut().filter(|voice| voice.is_playing()) {
            voice.stop();
        }
        for (index, channel) in self.channels.iter_mut().enumerate() {
            channel.reset(index == DRUM_CHANNEL, style);
            channel.preset = self.font.instruments.find(channel.bank, 0);
        }
        self.tunings.reset(TuningId::default());
        self.set_group(0, Mode::default(), CHANNEL_COUNT);
        self.has_portamento_lsb = false;
    }

    /// `fluid_synth_program_change`: takes a similar instrument if there is none.
    pub fn change_program(&mut self, channel: usize, program: u8) {
        let channel = &mut self.channels[channel];
        if !channel.is_enabled() {
            return;
        }
        let normal = if channel.is_drum { DRUM_BANK } else { 0 };
        let presets = [(channel.bank, program), (normal, program), (normal, 0)];
        let find = |(bank, program)| self.font.instruments.find(bank, program);
        channel.preset = presets.into_iter().find_map(find);
        channel.program = program;
    }

    /// `fluid_synth_noteon`
    pub fn press_key(&mut self, channel: usize, key: u8, velocity: u8) {
        if !self.channels[channel].is_enabled() {
            return;
        }
        if velocity == 0 {
            self.release_key(channel, key);
            return;
        }
        let state = &mut self.channels[channel];
        if state.preset.is_none() {
            return;
        }
        let note = HeldNote { key, velocity };
        if !state.is_mono() {
            state.held.set_only(note);
            self.release_same_key(channel, Some(key));
            self.play_after(channel, None, note);
            return;
        }
        // `fluid_synth_noteon_mono_LOCAL`
        state.held.add(note);
        if state.held.is_legato {
            let previous = state.held.previous;
            self.play_after(channel, previous, note);
        } else {
            let sustained = state.sustained_key;
            self.release_same_key(channel, sustained);
            self.choose_portamento(channel, None);
            self.play(channel, note);
        }
    }

    /// `fluid_synth_noteoff`
    pub fn release_key(&mut self, channel: usize, key: u8) {
        let state = &mut self.channels[channel];
        if !state.is_enabled() {
            return;
        }
        if !state.is_mono() {
            if state.held.last().is_some_and(|last| last.key == key) {
                state.held.clear();
            }
            self.release_voices(channel, key, false);
        } else {
            // `fluid_synth_noteoff_mono_LOCAL`
            match state.held.remove(key) {
                // Pressed before the channel was monophonic
                None => self.release_voices(channel, key, false),
                Some(next) if state.held.is_legato && state.preset.is_some() => {
                    if let Some(next) = next {
                        self.play_after(channel, Some(key), next);
                    }
                }
                Some(_) => self.release_voices(channel, key, true),
            }
        }
        self.channels[channel].forget_previous_if_staccato();
    }

    /// `fluid_synth_noteoff_monopoly`
    fn release_voices(&mut self, channel: usize, key: u8, is_mono: bool) {
        let state = &mut self.channels[channel];
        if is_mono {
            state.sustained_key = None;
        }
        for voice in &mut self.voices {
            if voice.is_on() && voice.is_in(channel) && voice.key == key {
                voice.key_released(state);
                if is_mono && (voice.is_held_by_sustain() || voice.is_held_by_sostenuto()) {
                    state.sustained_key = Some(key);
                }
            }
        }
    }

    /// `fluid_synth_release_voice_on_same_note_LOCAL`: before another note. If a pedal holds
    /// the last one, it holds the new one as well.
    fn release_same_key(&mut self, channel: usize, key: Option<u8>) {
        self.note = self.next_note;
        self.next_note = self.next_note.wrapping_add(1);
        let Some(key) = key else {
            return;
        };
        for voice in &mut self.voices {
            if voice.is_playing() && voice.is_in(channel) && voice.key == key {
                if voice.is_held_by_sostenuto() && !voice.is_released {
                    self.note = voice.id;
                }
                voice.key_released(&self.channels[channel]);
            }
        }
    }

    /// `fluid_synth_get_fromkey_portamento_legato`: sets the key from that the pitch slides.
    /// `from` is the last note of a legato. Returns the key whose voices go on.
    fn choose_portamento(&mut self, channel: usize, from: Option<u8>) -> Option<u8> {
        let state = &mut self.channels[channel];
        if let Some(key) = state.take_portamento_key() {
            self.portamento_from = Some(key);
            return from.or(self.portamento_from);
        }
        let previous = state.held.previous;
        let is_sliding = state.is_on(controller::PORTAMENTO);
        self.portamento_from = from.or(previous).filter(|_| is_sliding);
        from.or(previous.filter(|_| state.is_mono() && state.held.is_legato))
    }

    fn portamento(&self) -> Option<Portamento> {
        self.portamento_from.map(|from| Portamento {
            from,
            has_lsb: self.has_portamento_lsb,
        })
    }

    /// `fluid_synth_noteon_monopoly_legato`: voices of the key `from` go on with the new key if
    /// their zone has it, the others end.
    fn play_after(&mut self, channel: usize, from: Option<u8>, note: HeldNote) {
        if let Some(from) = self.choose_portamento(channel, from) {
            let portamento = self.portamento();
            let state = &self.channels[channel];
            for voice in &mut self.voices {
                if !voice.is_on() || !voice.is_in(channel) || voice.key != from {
                    continue;
                }
                let zone = voice.zone;
                let is_skipped = take(&mut self.skipped_zones, zone.number);
                if !is_skipped && zone.range.contains(note.key.into(), note.velocity) {
                    voice.go_on_with(note.key, note.velocity, portamento, state);
                    self.skipped_zones.push(zone.number);
                } else {
                    voice.release();
                }
            }
        }
        self.play(channel, note);
    }

    /// `fluid_defpreset_noteon`: starts a voice for each zone of the instrument.
    fn play(&mut self, channel: usize, HeldNote { key, velocity }: HeldNote) {
        let font = Arc::clone(&self.font);
        let state = &self.channels[channel];
        let Some(preset) = state.preset else {
            return;
        };
        let key_of_zones = if state.is_drum {
            key.into()
        } else {
            (state.key_pitch(key.into()) / 100.0 + 0.5) as i32
        };
        let start = NoteStart {
            id: self.note,
            channel: channel as u8,
            key,
            velocity,
            time: self.time,
        };
        for zone in font.instruments.zones(preset) {
            let settings = &zone.settings;
            if !settings.range.contains(key_of_zones, velocity) {
                continue;
            }
            let instrument = &font.instruments.instruments[zone.instrument];
            for (index, inner) in instrument.iter().enumerate() {
                let number = zone.first_zone + index;
                let is_skipped = take(&mut self.skipped_zones, number);
                if is_skipped || !inner.settings.range.contains(key_of_zones, velocity) {
                    continue;
                }
                let Some(index) = self.free_voice() else {
                    return;
                };
                let state = &self.channels[channel];
                let voice = &mut self.voices[index];
                let zone = ZoneOfVoice {
                    range: settings.range.and(&inner.settings.range),
                    number,
                };
                voice.prepare(inner.sample, zone, start, state);
                voice.add_modulators(&font.instruments.modulators, |_, _| {});
                for &(generator, value) in &inner.settings.generators {
                    voice.set(generator.into(), value);
                }
                voice.add_modulators(&inner.settings.modulators, |present, new| {
                    present.amount = new.amount;
                });
                for &(generator, value) in &settings.generators {
                    voice.add(generator.into(), value);
                }
                for (generator, value) in state.overrides.iter().enumerate() {
                    if let &Some(value) = value {
                        voice.set(generator, value);
                    }
                }
                let added = settings
                    .modulators
                    .iter()
                    .filter(|added| added.amount != 0.0);
                voice.add_modulators(added, |present, added| present.amount += added.amount);
                self.start_voice(index, channel);
            }
        }
    }

    /// `fluid_synth_free_voice_by_kill_LOCAL`: one that does not play, or the least important
    fn free_voice(&mut self) -> Option<usize> {
        let mut lowest = 999_998.0;
        let mut found = None;
        for (index, voice) in self.voices.iter().enumerate() {
            if voice.is_available() {
                return Some(index);
            }
            let Some(channel) = voice.channel() else {
                continue;
            };
            let priority = voice.priority(&self.channels[channel], self.time);
            if priority < lowest {
                lowest = priority;
                found = Some(index);
            }
        }
        self.voices[found?].stop();
        found
    }

    /// `fluid_synth_start_voice`
    fn start_voice(&mut self, index: usize, channel: usize) {
        let state = &self.channels[channel];
        let (id, class) = (self.voices[index].id, self.voices[index].exclusive_class());
        if class != 0 {
            for voice in &mut self.voices {
                if voice.is_playing()
                    && voice.is_in(channel)
                    && voice.exclusive_class() == class
                    && voice.id != id
                {
                    voice.end_class(state);
                }
            }
        }
        let portamento = self.portamento();
        let voice = &mut self.voices[index];
        voice.start(state, portamento);
        let tone = voice.current_tone();
        self.add_tone(ToneId { voice: index, tone });
    }

    /// `fluid_rvoice_mixer_add_voice`
    fn add_tone(&mut self, new: ToneId) {
        if self.active.len() < VOICE_COUNT {
            self.active.push(new);
            return;
        }
        for active in &mut self.active {
            if self.voices[active.voice].tone(active.tone).is_finished() {
                if self.finished.len() < VOICE_COUNT {
                    self.finished.push(*active);
                }
                *active = new;
                return;
            }
        }
    }

    /// `fluid_synth_all_notes_off_LOCAL`
    pub fn release_channel(&mut self, channel: usize) {
        let state = &mut self.channels[channel];
        for voice in &mut self.voices {
            if voice.is_playing() && voice.is_in(channel) {
                voice.key_released(state);
            }
        }
        state.held.clear();
    }

    /// `fluid_synth_all_sounds_off_LOCAL`
    pub fn stop_channel(&mut self, channel: usize) {
        for voice in &mut self.voices {
            if voice.is_playing() && voice.is_in(channel) {
                voice.stop();
            }
        }
        self.channels[channel].held.clear();
    }

    /// `fluid_synth_modulate_voices_LOCAL`: an input has changed, or any if it is `None`.
    pub fn modulate(&mut self, channel: usize, input: Option<Input>) {
        let state = &self.channels[channel];
        for voice in self.voices.iter_mut().filter(|voice| voice.is_in(channel)) {
            voice.modulate(input, state);
        }
    }

    /// `fluid_synth_pitch_bend`: 8192 is the middle.
    pub fn bend_pitch(&mut self, channel: usize, value: u16) {
        if self.channels[channel].is_enabled() {
            self.channels[channel].pitch_bend = value;
            self.modulate(channel, Some(Input::Other(source::PITCH_BEND)));
        }
    }

    /// `fluid_synth_channel_pressure`
    pub fn set_pressure(&mut self, channel: usize, value: u8) {
        if self.channels[channel].is_enabled() {
            self.channels[channel].pressure = value;
            self.modulate(channel, Some(Input::Other(source::CHANNEL_PRESSURE)));
        }
    }

    /// `fluid_synth_key_pressure`
    pub fn set_key_pressure(&mut self, channel: usize, key: u8, value: u8) {
        let state = &mut self.channels[channel];
        if state.is_enabled() {
            state.set_key_pressure(key, value);
            for voice in &mut self.voices {
                if voice.is_in(channel) && voice.key == key {
                    voice.modulate(Some(Input::Other(source::KEY_PRESSURE)), state);
                }
            }
        }
    }

    /// `fluid_synth_write_s16`: left and right next to each other
    pub fn read(&mut self, mut samples: &mut [i16]) {
        while samples.len() >= 2 {
            let frames = samples.len() / 2;
            if self.unread.is_empty() {
                let blocks = frames.div_ceil(BLOCK).min(MAX_BLOCKS);
                self.render(blocks);
                self.unread = 0..blocks * BLOCK;
            }
            let count = frames.min(self.unread.len());
            let (now, rest) = samples.split_at_mut(count * 2);
            let range = self.unread.start..self.unread.start + count;
            let sums = self.mixer.sums().map(|sum| &sum[range.clone()]);
            self.dither.write(sums, now);
            self.unread.start = range.end;
            samples = rest;
        }
        samples.fill(0);
    }

    /// `fluid_synth_render_blocks`
    fn render(&mut self, blocks: usize) {
        self.time = self.time.wrapping_add((blocks * BLOCK) as u32);
        self.mixer.clear(blocks);
        for &active in &self.active {
            let tone = self.voices[active.voice].tone(active.tone);
            let is_playing = self.mixer.add(tone, &self.font.waveforms, blocks);
            if !is_playing && self.finished.len() < VOICE_COUNT {
                self.finished.push(active);
            }
        }
        self.finish();
    }

    /// `fluid_mixer_buffer_process_finished_voices`: takes the tones that have finished out of
    /// the list. The last one gets the place, so the order changes.
    ///
    /// If all voices are in use and many of them have been stopped for others, more tones can
    /// finish than FluidSynth can remember until the next message. Their voices are not used
    /// any more.
    fn finish(&mut self) {
        for finished in self.finished.drain(..) {
            if let Some(index) = self.active.iter().position(|&active| active == finished) {
                self.active.swap_remove(index);
            }
            if self.finished_count < VOICE_COUNT {
                self.finished_count += 1;
                self.voices[finished.voice].tone_finished(finished.tone);
            }
        }
    }

    /// Before each message
    pub fn begin_message(&mut self) {
        self.finished_count = 0;
    }
}

/// Removes a number and returns whether it was there.
fn take(numbers: &mut Vec<usize>, number: usize) -> bool {
    let index = numbers.iter().position(|&other| other == number);
    index.map(|index| numbers.swap_remove(index)).is_some()
}
