//! Plays MIDI files: `src/audio_decoder_midi.cpp`.
//!
//! A [`Sequencer`] reads the file and tells what is due, the [`Player`] adds volume, balance and
//! tempo to its messages, and a [`Synth`] has the instruments. The GUS patches of [`gus`] are
//! different: they read the file themselves, and then only its tempos count here.

pub mod fm;
pub mod gus;
pub mod sequencer;
pub mod soundfont;

use super::Format;
use super::volume::{self, Stereo};
use sequencer::{DEFAULT_TEMPO, Sequencer};

/// Of every [`Synth`]: `EP_MIDI_FREQ`
pub const FORMAT: Format = Format {
    rate: 44100,
    channels: 2,
};

/// Instruments that are played with messages: `MidiDecoder`
pub trait Synth: Send {
    /// The first byte is in the lowest bits.
    fn message(&mut self, message: u32);

    /// With `f0` at the start and `f7` at the end
    fn sysex(&mut self, message: &[u8]);

    /// Fills `samples` with the next stereo frames, see [`FORMAT`].
    fn read(&mut self, samples: &mut [i16]);

    /// Wants a message that ends all notes when a file begins: `NeedsSoftReset`.
    fn needs_soft_reset(&self) -> bool {
        false
    }

    /// The song of instruments that have read the file and take no messages, as WildMidi:
    /// `SupportsMidiMessages` is false
    fn song(&mut self) -> Option<&mut gus::Song> {
        None
    }
}

impl Synth for gus::Song {
    fn message(&mut self, _message: u32) {}

    fn sysex(&mut self, _message: &[u8]) {}

    fn read(&mut self, samples: &mut [i16]) {
        self.render(samples);
    }

    fn song(&mut self) -> Option<&mut gus::Song> {
        Some(self)
    }
}

/// Messages are sent before each of these steps, about every 1.5 ms: `samples_per_play`
const FRAMES_OF_STEP: usize = 64;

const CHANNELS: u8 = 16;

/// `midi_event_control_change`
const CONTROL_CHANGE: u8 = 0xb0;

mod controller {
    pub const DATA_ENTRY: u8 = 6;
    pub const VOLUME: u8 = 7;
    pub const PAN: u8 = 10;
    pub const DATA_ENTRY_FINE: u8 = 38;
    pub const PARAMETER_FINE: u8 = 100;
    pub const PARAMETER: u8 = 101;
    pub const ALL_SOUND_OFF: u8 = 120;
    pub const RESET_ALL: u8 = 121;
}

/// `AudioDecoderMidi`
///
/// The original sends a reset when it is destroyed. Here its instruments end with it, so nobody
/// would hear that.
pub struct Player {
    sequencer: Sequencer,
    performer: Performer,
    /// The tempo in percent
    pitch: f32,
    /// The loop begins at the end. Then there is silence for ever, as in RPG_RT.
    loops_to_end: bool,
    fade: Option<Fade>,
    /// The instruments play the file themselves and take no messages
    is_song: bool,
}

struct Fade {
    steps_left: i32,
    step: f32,
    /// When the last step was, in microseconds of the music
    last: i64,
}

impl Player {
    /// `Open`. `None` if the file is no MIDI.
    pub fn open(file: &[u8], mut synth: Box<dyn Synth>) -> Option<Self> {
        let is_song = synth.song().is_some();
        let mut performer = Performer::new(synth);
        sequencer::Output::reset(&mut performer);
        let sequencer = Sequencer::load(file)?;
        performer.tempos.division = sequencer.division();
        performer.time = sequencer.start_skipping_silence();
        performer.seek_song(performer.time);
        Some(Self {
            sequencer,
            performer,
            pitch: 1.0,
            loops_to_end: false,
            fade: None,
            is_song,
        })
    }

    /// `FillBuffer`: returns how many samples are written.
    pub fn read(&mut self, samples: &mut [i16]) -> usize {
        if self.loops_to_end {
            samples.fill(0);
            return samples.len();
        }
        let mut size = samples.len() - samples.len() % FORMAT.channels;
        // A song is filled in one piece
        let frames_of_step = match self.is_song {
            true => (size / FORMAT.channels).max(1),
            false => FRAMES_OF_STEP,
        };
        for step in samples[..size].chunks_mut(frames_of_step * FORMAT.channels) {
            let frames = step.len() / FORMAT.channels;
            let seconds = frames as f32 / (FORMAT.rate as f32 * 100.0 / self.pitch);
            self.performer.time += i64::from((seconds * 1_000_000.0) as i32);
            self.sequencer
                .play(self.performer.time, &mut self.performer);
            match self.performer.synth.song() {
                Some(song) => size = song.render(step),
                None => self.performer.synth.read(step),
            }
        }
        size
    }

    /// `Seek(0)`: to the start of the loop.
    pub fn rewind(&mut self) {
        let time = self.sequencer.rewind_to_loop();
        self.performer.time = time;
        self.performer.tempos.go_back(time);
        self.loops_to_end = time >= self.sequencer.total_time();
        self.performer.seek_song(match self.loops_to_end {
            true => self.sequencer.total_time(),
            false => time,
        });
    }

    pub fn is_finished(&self) -> bool {
        !self.loops_to_end && self.sequencer.is_at_end()
    }

    /// `GetTicks`: in the unit of the file.
    pub fn ticks(&self) -> i32 {
        self.performer.tempos.ticks(self.performer.time)
    }

    /// `GetVolume` of a song, whose instruments know no volume: the mixer makes it quieter.
    /// `None` if the messages have the volume.
    pub fn heard(&self) -> Option<Stereo> {
        let volume = self.performer.volume * 100.0;
        let heard = || volume::heard(volume, self.performer.balance);
        self.is_song.then(heard)
    }

    /// Percent
    pub fn set_volume(&mut self, volume: i32) {
        self.fade = None;
        self.performer.set_volume(volume as f32 / 100.0);
    }

    /// Goes to the volume `end` in some milliseconds. Nothing happens if they are fewer than 100.
    pub fn fade(&mut self, end: i32, milliseconds: i32) {
        if milliseconds <= 0 {
            self.set_volume(end);
            return;
        }
        let steps = milliseconds / 100;
        self.fade = (steps > 0).then(|| Fade {
            steps_left: steps,
            step: (end as f32 / 100.0 - self.performer.volume) / steps as f32,
            last: 0,
        });
    }

    /// 0 is left and 100 right.
    pub fn set_balance(&mut self, balance: i32) {
        self.performer.set_balance(balance);
    }

    /// The tempo in percent: `SetPitch`. False for a song, which only the resampler can make
    /// faster.
    pub fn set_pitch(&mut self, pitch: i32) -> bool {
        self.pitch = if self.is_song { 100.0 } else { pitch as f32 };
        !self.is_song
    }

    /// `Update`: goes on with the fade.
    pub fn update(&mut self) {
        const TIME_OF_STEP: i64 = 100_000;
        let time = self.performer.time;
        let Some(fade) = &mut self.fade else {
            return;
        };
        if time - fade.last <= TIME_OF_STEP {
            return;
        }
        let volume = (self.performer.volume + fade.step).clamp(0.0, 1.0);
        self.performer.set_volume(volume);
        fade.last = time;
        fade.steps_left -= 1;
        if fade.steps_left == 0 {
            self.fade = None;
        }
    }
}

/// Plays what is due on the instruments, with its own volume and balance.
struct Performer {
    synth: Box<dyn Synth>,
    /// Position in the music in microseconds
    time: i64,
    /// 0 to 1
    volume: f32,
    /// 0 to 100
    balance: i32,
    /// As the file wants them
    channels: [Channel; CHANNELS as usize],
    tempos: Tempos,
}

#[derive(Clone, Copy)]
struct Channel {
    volume: u8,
    pan: u8,
}

impl Performer {
    fn new(synth: Box<dyn Synth>) -> Self {
        let channel = Channel {
            volume: 127,
            pan: 64,
        };
        Self {
            synth,
            time: 0,
            volume: 0.0,
            balance: 50,
            channels: [channel; _],
            tempos: Tempos::default(),
        }
    }

    /// `Seek` of `WildMidiDecoder`: to the frame of a time
    fn seek_song(&mut self, time: i64) {
        // A time before the last tempo can be negative: then the library does nothing
        let frame = self.tempos.samples(time) as u32;
        if let Some(song) = self.synth.song() {
            song.seek(frame);
        }
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
        for channel in 0..CHANNELS {
            self.send_volume(channel);
        }
    }

    fn set_balance(&mut self, balance: i32) {
        self.balance = balance.clamp(0, 100);
        for channel in 0..CHANNELS {
            self.send_pan(channel);
        }
    }

    fn send_volume(&mut self, channel: u8) {
        let volume = f32::from(self.channels[usize::from(channel)].volume) * self.volume;
        // More than a byte wraps around, less than 0 is 0 as on the ARM processors of phones
        self.control(channel, controller::VOLUME, volume as u32 as u8);
    }

    /// `ChannelPan`
    fn send_pan(&mut self, channel: u8) {
        let pan = i32::from(self.channels[usize::from(channel)].pan) + (self.balance - 50) * 2;
        self.control(channel, controller::PAN, pan.clamp(0, 127) as u8);
    }

    fn control(&mut self, channel: u8, number: u8, value: u8) {
        let message = u32::from_le_bytes([CONTROL_CHANGE | channel, number, value, 0]);
        self.synth.message(message);
    }
}

impl sequencer::Output for Performer {
    fn message(&mut self, message: u32) {
        let [status, number, value, _] = message.to_le_bytes();
        let channel = status & 0x0f;
        let settings = &mut self.channels[usize::from(channel)];
        match (status & 0xf0, number) {
            (CONTROL_CHANGE, controller::VOLUME) => {
                settings.volume = value;
                self.send_volume(channel);
            }
            (CONTROL_CHANGE, controller::PAN) => {
                settings.pan = value;
                self.send_pan(channel);
            }
            (_, 0..128) => self.synth.message(message),
            // Some synthesizers would crash: `midimsg_validate`
            _ => {}
        }
    }

    fn sysex(&mut self, message: &[u8]) {
        self.synth.sysex(message);
    }

    fn tempo(&mut self, tempo: u32) {
        self.tempos.change(tempo, self.time);
    }

    fn reset(&mut self) {
        const GM_SYSTEM_ON: [u8; 6] = [0xf0, 0x7e, 0x7f, 0x09, 0x01, 0xf7];
        for channel in 0..CHANNELS {
            self.control(channel, controller::RESET_ALL, 0);
        }
        self.synth.sysex(&GM_SYSTEM_ON);
        if self.synth.needs_soft_reset() {
            for channel in 0..CHANNELS {
                self.control(channel, controller::ALL_SOUND_OFF, 0);
            }
        }
        // The range of the pitch bend
        for channel in 0..CHANNELS {
            self.control(channel, controller::PARAMETER, 0);
            self.control(channel, controller::PARAMETER_FINE, 0);
            self.control(channel, controller::DATA_ENTRY, 2);
            self.control(channel, controller::DATA_ENTRY_FINE, 0);
        }
    }
}

/// The tempo changes up to the current position, which tell the ticks: `MidiTempoData`
#[derive(Default)]
struct Tempos {
    division: u32,
    /// The latest is at the end. Before the first one counts [`DEFAULT_TEMPO`].
    changes: Vec<Tempo>,
}

#[derive(Clone, Copy)]
struct Tempo {
    ticks_per_microsecond: f64,
    /// Where it begins
    time: i64,
    ticks: i32,
    /// The frame that belongs to `time`
    samples: i32,
}

impl Tempos {
    fn current(&self) -> Tempo {
        self.changes.last().copied().unwrap_or(Tempo {
            ticks_per_microsecond: self.ticks_per_microsecond(DEFAULT_TEMPO),
            time: 0,
            ticks: 0,
            samples: 0,
        })
    }

    fn ticks_per_microsecond(&self, tempo: u32) -> f64 {
        f64::from(self.division as f32 / tempo as f32)
    }

    fn ticks(&self, time: i64) -> i32 {
        self.current().ticks_at(time)
    }

    fn change(&mut self, tempo: u32, time: i64) {
        // The original takes the new tempo for the ticks before it, too.
        let mut change = self.current();
        change.ticks_per_microsecond = self.ticks_per_microsecond(tempo);
        let ticks = change.ticks_since(time);
        change.ticks = change.ticks.wrapping_add(ticks);
        let samples = ticks.wrapping_mul(change.samples_per_tick());
        change.samples = change.samples.wrapping_add(samples);
        change.time = time;
        // `go_back` would never stop at those from here on
        while self.changes.pop_if(|last| last.time >= time).is_some() {}
        self.changes.push(change);
    }

    /// `GetSamples`: the frame of a time
    fn samples(&self, time: i64) -> i32 {
        let tempo = self.current();
        let samples = tempo
            .ticks_since(time)
            .wrapping_mul(tempo.samples_per_tick());
        tempo.samples.wrapping_add(samples)
    }

    /// `reset_tempos_after_loop`: forgets what comes after `time`.
    fn go_back(&mut self, time: i64) {
        while self.changes.pop_if(|last| last.time > time).is_some() {}
    }
}

impl Tempo {
    fn ticks_since(self, time: i64) -> i32 {
        (self.ticks_per_microsecond * (time - self.time) as f64) as i32
    }

    fn ticks_at(self, time: i64) -> i32 {
        self.ticks.wrapping_add(self.ticks_since(time))
    }

    /// In whole frames, so long songs drift
    fn samples_per_tick(self) -> i32 {
        (f64::from(FORMAT.rate) / (self.ticks_per_microsecond * 1_000_000.0)) as i32
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    type Messages = Arc<Mutex<Vec<u32>>>;

    struct Recorder(Messages);

    impl Synth for Recorder {
        fn message(&mut self, message: u32) {
            self.0.lock().unwrap().push(message);
        }

        fn sysex(&mut self, _message: &[u8]) {}

        fn read(&mut self, samples: &mut [i16]) {
            samples.fill(1);
        }
    }

    fn player(track: &[u8]) -> (Player, Messages) {
        let messages = Messages::default();
        let file = sequencer::tests::file(500, &[track]);
        let mut player = Player::open(&file, Box::new(Recorder(messages.clone()))).unwrap();
        player.set_pitch(100);
        messages.lock().unwrap().clear();
        (player, messages)
    }

    fn take(messages: &Messages) -> Vec<u32> {
        std::mem::take(&mut messages.lock().unwrap())
    }

    /// Plays for some milliseconds. A tick is one, too.
    fn play(player: &mut Player, milliseconds: usize) {
        player.read(&mut vec![0; milliseconds * 441 / 10 * 2]);
    }

    #[test]
    fn volume_and_balance_change_the_messages_of_the_file() {
        // Volume, balance and one that is not allowed, after 10 ticks
        let track = [10, 0xb1, 7, 100, 0, 10, 20, 0, 0x91, 200, 1];
        let (mut player, messages) = player(&track);
        player.set_volume(50);
        assert_eq!(take(&messages)[1], 0x3f_07b1);
        player.set_balance(60);
        assert_eq!(take(&messages)[1], 0x54_0ab1);
        play(&mut player, 20);
        let sent = take(&messages);
        assert_eq!(sent[sent.len() - 2..], [0x32_07b1, 0x28_0ab1]);
        player.set_volume(100);
        assert_eq!(take(&messages)[..2], [0x7f_07b0, 0x64_07b1]);
    }

    #[test]
    fn a_fade_goes_in_steps() {
        let (mut player, messages) = player(&[0x87, 0x68, 0x80, 1, 1]);
        player.set_volume(100);
        take(&messages);
        player.fade(0, 250);
        let mut volumes = Vec::new();
        for _ in 0..6 {
            play(&mut player, 110);
            take(&messages);
            player.update();
            volumes.extend(take(&messages).first().map(|message| message >> 16));
        }
        assert_eq!(volumes, [63, 0]);
        // Too short for a step
        player.fade(100, 99);
        play(&mut player, 110);
        player.update();
        assert_eq!(take(&messages), []);
    }

    #[test]
    fn a_loop_at_the_end_is_silent() {
        let (mut player, _) = player(&[10, 0x90, 1, 1, 10, 0xb0, 111, 0]);
        let mut samples = [0; 128];
        assert_eq!(player.read(&mut samples[..127]), 126);
        assert_eq!(samples[..127], [[1; 126].as_slice(), &[0]].concat());
        play(&mut player, 30);
        assert!(player.is_finished());
        player.rewind();
        assert_eq!(player.read(&mut samples), 128);
        assert_eq!(samples, [0; 128]);
        assert!(!player.is_finished());
        assert_eq!(player.ticks(), 20);
    }

    #[test]
    fn ticks_follow_the_tempo() {
        // Four times as slow after 10 ticks
        let track = [
            10, 0xff, 0x51, 3, 0x1e, 0x84, 0x80, 10, 0xb0, 111, 0, 10, 0x80, 1, 1,
        ];
        let (mut player, _) = player(&track);
        play(&mut player, 5);
        assert_eq!(player.ticks(), 4);
        play(&mut player, 60);
        // The original counts the time before the change with the new tempo.
        assert_eq!(player.ticks(), 15);
        player.rewind();
        assert_eq!(player.ticks(), 11);
        assert_eq!(player.performer.tempos.changes.len(), 1);
        // Backwards the change comes again with every step, but the list does not grow.
        player.set_pitch(-10);
        play(&mut player, 90);
        assert_eq!(player.performer.tempos.changes.len(), 2);
    }

    /// GUS patches get no messages: the mixer has the volume, and the resampler the speed.
    #[test]
    fn a_song_takes_its_volume_from_the_mixer() {
        let empty = &mut |name: &str| (name == "a.cfg").then(Vec::new);
        let bank = Arc::new(gus::Bank::open("a.cfg", 44100, empty).unwrap());
        // Two quarters of 500 ms
        let file = sequencer::tests::file(500, &[&[0, 0x90, 60, 100, 0x87, 0x68, 0xff, 0x2f, 0]]);
        let song = bank.song(&file, empty).unwrap();
        let mut player = Player::open(&file, Box::new(song)).unwrap();

        assert!(!player.set_pitch(150));
        player.set_volume(70);
        player.set_balance(20);
        assert_eq!(player.heard(), Some(volume::heard(70.0, 20)));
        player.fade(0, 200);
        play(&mut player, 150);
        player.update();
        assert_eq!(player.heard(), Some(volume::heard(35.0, 20)));
        let mut samples = vec![0; 88200];
        assert!(player.read(&mut samples) < samples.len() && player.is_finished());
        player.rewind();
        assert!(!player.is_finished() && player.read(&mut samples) > 0);
    }
}
