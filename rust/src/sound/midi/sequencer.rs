//! Reads MIDI files and tells what is due: `src/midisequencer.cpp`.
//!
//! After the sequencer of FmMidi, Copyright (c) 2003-2006 yuno, three-clause BSD licence.
//!
//! All times are in microseconds. A time that is too long for an `i32` is undefined in the
//! original. Here it is the longest one, as on the ARM processors of phones.

use crate::engine::output;

/// Microseconds of a quarter note
pub const DEFAULT_TEMPO: u32 = 500_000;

/// This bit of the division says that times are in frames and not in parts of a quarter note.
const IS_SMPTE: u32 = 0x8000;

/// The original warns for each missing byte, which can be 4 billion times.
const MOST_WARNINGS: u32 = 1000;

/// Gets what is due
pub trait Output {
    /// The first byte is in the lowest bits.
    fn message(&mut self, message: u32);

    /// With `f0` at the start and `f7` at the end
    fn sysex(&mut self, message: &[u8]);

    /// Microseconds of a quarter note
    fn tempo(&mut self, tempo: u32);

    /// Everything back to its start
    fn reset(&mut self);
}

#[derive(Clone, Copy, Debug)]
enum Event {
    Message(u32),
    /// A part of [`Sequencer::sysex`]
    SysEx {
        start: usize,
        end: usize,
    },
    Tempo(u32),
    /// Without any effect, but it takes time.
    Nothing,
}

impl Event {
    /// Controller 111 of any channel, as RPG Maker does it: `is_loop_start`
    fn is_loop_start(self) -> bool {
        matches!(self, Event::Message(message) if message & 0xfff0 == 0x6fb0)
    }

    fn is_note_on(self) -> bool {
        matches!(self, Event::Message(message) if message & 0xf0 == 0x90)
    }
}

/// `midi_message`
#[derive(Clone, Copy, Debug)]
struct Entry {
    /// In ticks until all tracks are read
    time: i64,
    /// Which counts from here on, once all tracks are read
    tempo: u32,
    event: Event,
}

/// `midisequencer::sequencer`
pub struct Sequencer {
    /// Of all tracks, sorted by time. Those of the same time are in the order of the file.
    entries: Vec<Entry>,
    /// The bytes of all [`Event::SysEx`]
    sysex: Vec<u8>,
    division: u32,
    /// How many entries were played
    position: usize,
    loop_start: usize,
}

impl Sequencer {
    /// `load`, `None` if the file is no MIDI. Of a file that is cut off it plays what is there,
    /// the original hangs.
    pub fn load(file: &[u8]) -> Option<Self> {
        let mut file = Reader::new(file);
        if !file.is_next(b"MThd") {
            output::warning(format_args!("Midi sequencer: unsupported format"));
            return None;
        }
        if !file.is_next(&[0, 0, 0, 6, 0]) {
            output::warning(format_args!("Midi sequencer: invalid file header"));
        }
        if !matches!(file.byte(), Some(0 | 1)) {
            output::warning(format_args!("Midi sequencer: unsupported format type"));
        }
        let track_count = file.u16();
        let mut sequencer = Self {
            entries: Vec::new(),
            sysex: Vec::new(),
            division: file.u16().map_or(u32::MAX, u32::from),
            position: 0,
            loop_start: 0,
        };
        if sequencer.read_tracks(&mut file, track_count).is_none() {
            output::warning(format_args!("Midi sequencer: unexpected EOF"));
        }
        sequencer.entries.sort_by_key(|entry| entry.time);
        if !sequencer.is_smpte() {
            sequencer.apply_tempo();
            sequencer.find_loop();
        }
        Some(sequencer)
    }

    fn is_smpte(&self) -> bool {
        self.division & IS_SMPTE != 0
    }

    /// `load_smf`, `None` if the file ends too early.
    fn read_tracks(&mut self, file: &mut Reader, count: Option<u16>) -> Option<()> {
        for _ in 0..count? {
            if !file.is_next(b"MTrk") {
                output::warning(format_args!("Midi sequencer: invalid track header"));
            }
            self.read_track(file)?;
        }
        Some(())
    }

    fn read_track(&mut self, file: &mut Reader) -> Option<()> {
        const END: u8 = 0x2f;
        const TEMPO: u8 = 0x51;
        const SMPTE_OFFSET: u8 = 0x54;
        let size = file.u32()?;
        let start = file.position;
        // Only the end event ends a track. Before it this can go below zero.
        let size_left = |file: &Reader| size.wrapping_sub((file.position - start) as u32);

        let mut ticks: u32 = 0;
        let mut offset = 0.0;
        let mut status = 0;
        let mut event = Event::Nothing;
        loop {
            if size_left(file) < 4 {
                output::warning(format_args!(
                    "Midi sequencer: unexpected EOF (track_length)"
                ));
            }
            ticks = ticks.wrapping_add(file.variable()?);
            let time = self.time(ticks, offset);
            let first = file.byte()?;
            match first {
                0xf0 => {
                    let size = file.variable()?;
                    event = self.add_sysex(file.take(size)?);
                }
                0xf7 => continue,
                0xff => {
                    let kind = file.byte()?;
                    let size = file.variable()?;
                    if kind == END {
                        self.add(time, Event::Nothing);
                        let missing = file.skip(size);
                        let missing = file.skip(size_left(file).wrapping_sub(missing));
                        for _ in 0..missing.min(MOST_WARNINGS) {
                            output::warning(format_args!(
                                "Midi sequencer: unexpected EOF (tailer padding)"
                            ));
                        }
                        return Some(());
                    }
                    let data = file.take(size)?;
                    event = match (kind, data) {
                        (TEMPO, &[high, middle, low]) => {
                            Event::Tempo(u32::from_be_bytes([0, high, middle, low]))
                        }
                        _ => Event::Nothing,
                    };
                    if kind == SMPTE_OFFSET {
                        if data.len() != 5 {
                            output::warning(format_args!(
                                "Midi sequencer: invalid SMTPE offset metaevent length"
                            ));
                        }
                        if time == 0 && self.is_smpte() {
                            ticks = 0;
                            offset = smpte_offset(data);
                        }
                    }
                }
                _ => {
                    let value = if first & 0x80 != 0 {
                        status = first;
                        file.byte()?
                    } else {
                        first
                    };
                    match status & 0xf0 {
                        0xc0 | 0xd0 => {
                            event = Event::Message(u32::from_le_bytes([status, value, 0, 0]));
                        }
                        0x80..=0xe0 => {
                            let bytes = [status, value, file.byte()?, 0];
                            event = Event::Message(u32::from_le_bytes(bytes));
                        }
                        // The event before comes once more. The original takes a random one
                        // if there is none.
                        _ => output::warning(format_args!("Midi sequencer: invalid midi message")),
                    }
                }
            }
            self.add(time, event);
        }
    }

    fn time(&self, ticks: u32, offset: f64) -> i64 {
        if !self.is_smpte() {
            return ticks.into();
        }
        // The upper byte is meant to be negative, but its sign gets lost. So this divides by a
        // huge number, and everything comes at once. Without frames the original crashes on
        // the PC and gets 0 on a phone.
        let frame_rate = (self.division >> 8).wrapping_neg();
        let ticks_of_second = (self.division & 0xff).wrapping_mul(frame_rate);
        let time = ticks.checked_div(ticks_of_second).unwrap_or(0);
        i64::from((f64::from(time) + offset) as i32)
    }

    fn add(&mut self, time: i64, event: Event) {
        self.entries.push(Entry {
            time,
            // Stays with SMPTE, where the original takes a small random number
            tempo: 0,
            event,
        });
    }

    fn add_sysex(&mut self, data: &[u8]) -> Event {
        let start = self.sysex.len();
        self.sysex.push(0xf0);
        self.sysex.extend_from_slice(data);
        if data.last() != Some(&0xf7) {
            output::debug(format_args!("Midi sequencer: missing sysex terminator"));
            self.sysex.push(0xf7);
        }
        Event::SysEx {
            start,
            end: self.sysex.len(),
        }
    }

    /// Makes microseconds of the ticks.
    fn apply_tempo(&mut self) {
        let mut tempo = DEFAULT_TEMPO;
        // Where it begins to count
        let (mut start_ticks, mut start) = (0, 0);
        for entry in &mut self.entries {
            let ticks = entry.time;
            let time = (ticks - start_ticks) as f64 * f64::from(tempo) / f64::from(self.division);
            entry.time = i64::from((time + start as f64) as i32);
            if let Event::Tempo(new_tempo) = entry.event {
                tempo = new_tempo;
                (start_ticks, start) = (ticks, entry.time);
            }
            entry.tempo = tempo;
        }
    }

    /// The last mark of a loop counts, together with everything of the same time. Only the very
    /// first entry is left out then.
    fn find_loop(&mut self) {
        let mut entries = self.entries.iter();
        let Some(mark) = entries.rposition(|entry| entry.event.is_loop_start()) else {
            return;
        };
        let time = self.entries[mark].time;
        let same_time = (1..=mark)
            .rev()
            .take_while(|&index| self.entries[index].time >= time);
        self.loop_start = same_time.last().unwrap_or(0);
    }

    /// Returns the time there. The entry before it comes once more.
    pub fn rewind_to_loop(&mut self) -> i64 {
        self.position = self.loop_start.saturating_sub(1);
        // A file without tracks crashes the original.
        let first = self.entries.get(self.loop_start);
        first.map_or(0, |entry| entry.time)
    }

    pub fn is_at_end(&self) -> bool {
        self.position == self.entries.len()
    }

    pub fn total_time(&self) -> i64 {
        self.entries.last().map_or(0, |entry| entry.time)
    }

    /// Ticks of a quarter note: `get_division`
    pub fn division(&self) -> u32 {
        self.division
    }

    /// Everything before `time`. If that was played already, all comes again from the start.
    pub fn play(&mut self, time: i64, output: &mut impl Output) {
        let played = &self.entries[..self.position];
        if played.last().is_some_and(|entry| entry.time >= time) {
            self.position = 0;
        }
        let rest = &self.entries[self.position..];
        let due = rest.iter().take_while(|entry| entry.time < time);
        for entry in due {
            if self.position == 0 {
                output.reset();
            }
            self.position += 1;
            match entry.event {
                Event::Message(message) => output.message(message),
                Event::SysEx { start, end } => output.sysex(&self.sysex[start..end]),
                Event::Tempo(tempo) => output.tempo(tempo),
                Event::Nothing => {}
            }
        }
    }

    /// `get_start_skipping_silence`: a little before the first note or the mark of a loop, if
    /// there is no message for the whole device before it.
    pub fn start_skipping_silence(&self) -> i64 {
        let first = self.entries.iter().find(|entry| {
            let event = entry.event;
            event.is_loop_start() || event.is_note_on() || matches!(event, Event::SysEx { .. })
        });
        match first {
            Some(entry) if !matches!(entry.event, Event::SysEx { .. }) => {
                let time = entry.time as f32 - entry.tempo as f32 / 2.1;
                i64::from(time as i32).max(0)
            }
            _ => 0,
        }
    }
}

/// When a track begins. What is missing counts as 0.
fn smpte_offset(data: &[u8]) -> f64 {
    let number = |index| data.get(index).copied().map_or(0, i32::from);
    let hour = number(0);
    let frame_rate = match hour >> 5 {
        1 => 25.0,
        2 => 29.97,
        3 => 30.0,
        _ => 24.0,
    };
    let seconds = (hour & 0x1f) * 3600 + number(1) * 60 + number(2);
    let frames = f64::from(number(3)) + f64::from(number(4)) / 100.0;
    f64::from(seconds) + frames * frame_rate
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn byte(&mut self) -> Option<u8> {
        let byte = self.bytes.get(self.position).copied()?;
        self.position += 1;
        Some(byte)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes([self.byte()?, self.byte()?]))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from(self.u16()?) << 16 | u32::from(self.u16()?))
    }

    /// Goes on right after the first byte that is different.
    fn is_next(&mut self, bytes: &[u8]) -> bool {
        bytes.iter().all(|&byte| self.byte() == Some(byte))
    }

    /// `read_variable_value`: 7 bits in each byte. The lowest 32 bits count.
    fn variable(&mut self) -> Option<u32> {
        let mut value = 0;
        loop {
            let byte = self.byte()?;
            value = value << 7 | u32::from(byte & 0x7f);
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
    }

    fn take(&mut self, size: u32) -> Option<&'a [u8]> {
        let bytes = self.bytes[self.position..].get(..size as usize)?;
        self.position += bytes.len();
        Some(bytes)
    }

    /// Returns how many bytes are missing.
    fn skip(&mut self, size: u32) -> u32 {
        let left = self.bytes.len() - self.position;
        let skipped = left.min(size as usize);
        self.position += skipped;
        size - skipped as u32
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const END: [u8; 4] = [0, 0xff, 0x2f, 0];

    /// A file with tracks that have an end already
    pub fn file(division: u16, tracks: &[&[u8]]) -> Vec<u8> {
        let mut file = b"MThd\0\0\0\x06\0\x01".to_vec();
        file.extend((tracks.len() as u16).to_be_bytes());
        file.extend(division.to_be_bytes());
        for track in tracks {
            file.extend(b"MTrk");
            file.extend((track.len() as u32 + 4).to_be_bytes());
            file.extend(*track);
            file.extend(END);
        }
        file
    }

    #[derive(Default)]
    struct Recorder(Vec<String>);

    impl Output for Recorder {
        fn message(&mut self, message: u32) {
            self.0.push(format!("{message:06x}"));
        }

        fn sysex(&mut self, message: &[u8]) {
            self.0.push(format!("sysex {message:02x?}"));
        }

        fn tempo(&mut self, tempo: u32) {
            self.0.push(format!("tempo {tempo}"));
        }

        fn reset(&mut self) {
            self.0.push("reset".into());
        }
    }

    /// What comes before `time`
    fn play(sequencer: &mut Sequencer, time: i64) -> String {
        let mut recorder = Recorder::default();
        sequencer.play(time, &mut recorder);
        recorder.0.join(" ")
    }

    #[test]
    fn events_of_the_same_time_keep_the_order_of_the_file() {
        let first = [0, 0x90, 1, 2, 5, 3, 4, 0, 0xc1, 9];
        let second = [0, 0xf0, 1, 5, 5, 0x82, 6, 7];
        let mut sequencer = Sequencer::load(&file(100, &[&first, &second])).unwrap();
        // 5 ticks are 25 milliseconds
        assert_eq!(
            play(&mut sequencer, 25_000),
            "reset 020190 sysex [f0, 05, f7]"
        );
        assert_eq!(play(&mut sequencer, 25_000), "");
        assert_eq!(play(&mut sequencer, 25_001), "040390 0009c1 070682");
        assert!(sequencer.is_at_end());
        // Back in time
        assert!(play(&mut sequencer, 1).starts_with("reset 020190"));
    }

    #[test]
    fn a_tempo_counts_from_its_place_on() {
        let tempo = [3, 0xff, 0x51, 3, 0, 0, 100];
        let notes = [3, 0x90, 1, 1, 7, 1, 0];
        let sequencer = Sequencer::load(&file(96, &[&notes, &tempo])).unwrap();
        // 3 * 500000 / 96, then 7 * 100 / 96 more, each without the fraction
        let times = sequencer.entries.iter().map(|entry| entry.time);
        assert_eq!(
            times.collect::<Vec<_>>(),
            [15625, 15625, 15625, 15632, 15632]
        );
        assert_eq!(sequencer.start_skipping_silence(), 0);
    }

    #[test]
    fn a_loop_begins_one_event_early() {
        let track = [
            0, 0xb0, 7, 1, 10, 7, 2, 10, 7, 3, 0, 7, 4, 0, 111, 0, 10, 7, 5,
        ];
        let mut sequencer = Sequencer::load(&file(100, &[&track])).unwrap();
        assert_eq!(sequencer.rewind_to_loop(), 100_000);
        assert_eq!(play(&mut sequencer, 100_001), "0207b0 0307b0 0407b0 006fb0");
        // Shortly before the mark: the tempo by 2.1
        assert_eq!(sequencer.start_skipping_silence(), 0);
        let late = [0x83, 0x60, 0xb0, 111, 0];
        let sequencer = Sequencer::load(&file(96, &[&late])).unwrap();
        assert_eq!(sequencer.start_skipping_silence(), 2_261_904);
    }

    #[test]
    fn a_file_that_is_cut_off_plays_to_its_end() {
        let whole = file(96, &[&[0, 0x90, 1, 2, 5, 0x80, 1, 2], &[0, 0xf0, 1, 5]]);
        for size in 4..whole.len() {
            let mut sequencer = Sequencer::load(&whole[..size]).unwrap();
            let played = play(&mut sequencer, i64::MAX);
            assert_eq!(played.contains("020190"), size >= 26, "{size}: {played}");
        }
        assert!(Sequencer::load(&whole[..3]).is_none());
        // More tracks and longer data than there are
        let mut endless = whole[..22].to_vec();
        endless[10..12].fill(0xff);
        endless.extend([0, 0xf0, 0x8f, 0xff, 0xff, 0xff, 0x7f, 1]);
        let mut sequencer = Sequencer::load(&endless).unwrap();
        assert_eq!(play(&mut sequencer, i64::MAX), "");
        assert_eq!((sequencer.total_time(), sequencer.rewind_to_loop()), (0, 0));
    }

    #[test]
    fn strange_numbers_are_harmless() {
        let track: [&[u8]; _] = [
            &[0xff, 0xff, 0xff, 0x7f, 0x90, 1, 2],
            &[0, 0xff, 0x51, 3, 0, 0, 0],
            &[0, 0xff, 0x54, 1, 0x61, 9, 5],
            &[0, 0xf4, 5, 1, 0xff, 0x51, 3, 0xff, 0xff, 0xff, 1, 1, 1],
        ];
        for division in [0, 1, 0x7fff, 0x8000, 0xe728, 0xffff] {
            let mut sequencer = Sequencer::load(&file(division, &[&track.concat()])).unwrap();
            assert!(play(&mut sequencer, i64::MAX).contains("020190"));
            assert!((0..=i64::from(i32::MAX)).contains(&sequencer.total_time()));
        }
    }
}
