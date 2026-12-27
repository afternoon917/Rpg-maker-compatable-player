//! A standard MIDI file as a list of events with the frames between them (`_WM_ParseNewMidi`,
//! `_WM_SetupMidiEvent`).

/// `_WM_do_*`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Text, tempo and others that do nothing while the song plays
    Nothing,
    /// The value of note events is the key above the velocity or pressure
    NoteOff,
    NoteOn,
    Aftertouch,
    BankSelect,
    Modulation,
    DataEntryCoarse,
    Volume,
    Balance,
    Pan,
    Expression,
    DataEntryFine,
    Hold,
    DataIncrement,
    DataDecrement,
    NonRegisteredFine,
    NonRegisteredCoarse,
    RegisteredFine,
    RegisteredCoarse,
    SoundOff,
    ControllersOff,
    NotesOff,
    Program,
    ChannelPressure,
    Pitch,
    DrumChannel,
    Reset,
    EndOfTrack,
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub kind: Kind,
    pub channel: u8,
    pub value: u32,
    /// Frames until the next event
    pub delay: u32,
}

pub struct Sequence {
    pub events: Vec<Event>,
    /// `approx_total_samples`
    pub frames: u32,
    /// The instruments to load, as bank, drum bit and program
    pub patches: Vec<u16>,
}

/// What the parser has to know about a channel to say which instruments are needed
#[derive(Clone, Copy, Default)]
struct Channel {
    bank: u8,
    is_drum: bool,
}

struct Parser {
    sequence: Sequence,
    channels: [Channel; 16],
    wanted: Box<[bool; 1 << 16]>,
}

impl Parser {
    fn push(&mut self, kind: Kind, channel: u8, value: u32) {
        self.sequence.events.push(Event {
            kind,
            channel,
            value,
            delay: 0,
        });
    }

    fn load(&mut self, patch: u16) {
        if !std::mem::replace(&mut self.wanted[usize::from(patch)], true) {
            self.sequence.patches.push(patch);
        }
    }

    /// Adds the time until the next event to the last one.
    fn wait(&mut self, frames: u32) {
        if let Some(last) = self.sequence.events.last_mut() {
            last.delay = last.delay.wrapping_add(frames);
        }
        self.sequence.frames = self.sequence.frames.wrapping_add(frames);
    }

    /// `_WM_SetupMidiEvent`: reads one event and returns how many bytes it has, `None` if the
    /// file is broken.
    fn event(&mut self, data: &[u8], running: u8) -> Option<usize> {
        let first = *data.first()?;
        let (status, mut rest, mut used) = if first >= 0x80 {
            let rest = &data[1..];
            if rest.is_empty() {
                return None;
            }
            (first, rest, 1)
        } else {
            (running, data, 0)
        };
        let channel = status & 0x0f;
        let pair = |rest: &[u8]| rest.first_chunk::<2>().copied();
        match status & 0xf0 {
            0x80 | 0x90 | 0xa0 => {
                let [key, velocity] = pair(rest)?;
                let key = key & 0x7f;
                let value = u32::from(key) << 8 | u32::from(velocity);
                // A note on with velocity 0 is a note off
                let kind = match status & 0xf0 {
                    0xa0 => Kind::Aftertouch,
                    0x90 if velocity != 0 => Kind::NoteOn,
                    _ => Kind::NoteOff,
                };
                self.push(kind, channel, value);
                let state = self.channels[usize::from(channel)];
                if kind == Kind::NoteOn && state.is_drum {
                    self.load(u16::from(state.bank) << 8 | u16::from(key) | 0x80);
                }
                used += 2;
            }
            0xb0 => {
                let [controller, setting] = pair(rest)?;
                self.control(channel, controller, setting);
                used += 2;
            }
            0xc0 => {
                let program = *rest.first()?;
                self.push(Kind::Program, channel, u32::from(program));
                let state = &mut self.channels[usize::from(channel)];
                if state.is_drum {
                    state.bank = program;
                } else {
                    let bank = state.bank;
                    self.load(u16::from(bank) << 8 | u16::from(program));
                }
                used += 1;
            }
            0xd0 => {
                self.push(Kind::ChannelPressure, channel, u32::from(*rest.first()?));
                used += 1;
            }
            0xe0 => {
                let [low, high] = pair(rest)?;
                let value = u16::from(high) << 7 | u16::from(low & 0x7f);
                self.push(Kind::Pitch, channel, u32::from(value));
                used += 2;
            }
            0xf0 if channel == 0x0f => return Some(used + self.meta(rest)?),
            0xf0 if channel == 0 || channel == 7 => {
                let (length, bytes) = quantity(&mut rest)?;
                used += bytes;
                let message = rest.get(..length as usize)?;
                self.sysex(message);
                used += message.len();
            }
            _ => return None,
        }
        Some(used)
    }

    /// `midi_setup_control`
    fn control(&mut self, channel: u8, controller: u8, setting: u8) {
        let kind = match controller {
            0 => {
                self.channels[usize::from(channel)].bank = setting;
                Kind::BankSelect
            }
            1 => Kind::Modulation,
            6 => Kind::DataEntryCoarse,
            7 => Kind::Volume,
            8 => Kind::Balance,
            10 => Kind::Pan,
            11 => Kind::Expression,
            38 => Kind::DataEntryFine,
            64 => Kind::Hold,
            96 => Kind::DataIncrement,
            97 => Kind::DataDecrement,
            98 => Kind::NonRegisteredFine,
            99 => Kind::NonRegisteredCoarse,
            100 => Kind::RegisteredFine,
            101 => Kind::RegisteredCoarse,
            120 => Kind::SoundOff,
            121 => Kind::ControllersOff,
            123 => Kind::NotesOff,
            _ => Kind::Nothing,
        };
        self.push(kind, channel, u32::from(setting));
    }

    /// A meta event after its first byte
    fn meta(&mut self, data: &[u8]) -> Option<usize> {
        let [kind, second] = *data.first_chunk::<2>()?;
        // Meta events of a fixed length, with all their bytes
        let fixed = match (kind, second) {
            (0x00, 0x02) | (0x59, 0x02) => Some(4),
            (0x20, 0x01) | (0x21, 0x01) => Some(3),
            (0x2f, 0x00) => Some(2),
            (0x51, 0x03) => Some(5),
            (0x54, 0x05) => Some(7),
            (0x58, 0x04) => Some(6),
            _ => None,
        };
        if let Some(length) = fixed {
            data.get(..length)?;
            let kind = if kind == 0x2f {
                Kind::EndOfTrack
            } else {
                Kind::Nothing
            };
            self.push(kind, 0, 0);
            return Some(length);
        }
        let mut rest = &data[1..];
        let (length, bytes) = quantity(&mut rest)?;
        rest.get(..length as usize)?;
        // Texts are events, other kinds are not
        if (1..=7).contains(&kind) && length != 0 {
            self.push(Kind::Nothing, 0, 0);
        }
        Some(1 + bytes + length as usize)
    }

    /// The system exclusive messages that do something
    fn sysex(&mut self, message: &[u8]) {
        if message.last() != Some(&0xf7) {
            return;
        }
        if message.len() >= 10 && message.starts_with(&[0x41, 0x10, 0x42, 0x12]) {
            // Roland: the checksum is that of the bytes up to the one before the next F7
            let mut sum = 0u8;
            let mut at = 4;
            loop {
                sum = sum.wrapping_add(message[at]);
                if sum > 0x7f {
                    sum -= 0x80;
                }
                at += 1;
                if message.get(at + 1).is_none_or(|&byte| byte == 0xf7) {
                    break;
                }
            }
            if 128u8.wrapping_sub(sum) != message[at] || message[4] != 0x40 {
                return;
            }
            if message[5] & 0xf0 == 0x10 && message[6] == 0x15 {
                let channel = match message[5] & 0x0f {
                    0 => 9,
                    part @ 1..=9 => part - 1,
                    part => part,
                };
                let value = message[7];
                self.push(Kind::DrumChannel, channel, u32::from(value));
                self.channels[usize::from(channel)].is_drum = value > 0;
            } else if message[5..8] == [0x00, 0x7f, 0x00] {
                self.push(Kind::Reset, 0, 0);
            }
        } else if message.starts_with(&[0x7e, 0x7f, 0x09, 0x01, 0xf7])
            || message.starts_with(&[0x43, 0x10, 0x4c, 0x00, 0x00, 0x7e, 0x00, 0xf7])
        {
            self.push(Kind::Reset, 0, 0);
        }
    }
}

/// A variable length quantity and its number of bytes. Takes it off `data`.
fn quantity(data: &mut &[u8]) -> Option<(u32, usize)> {
    let mut value = 0u32;
    let mut bytes = 0;
    loop {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value = value.wrapping_shl(7).wrapping_add(u32::from(byte & 0x7f));
        bytes += 1;
        if byte <= 0x7f {
            return Some((value, bytes));
        }
    }
}

/// `_WM_GetSamplesPerTick`
fn frames_per_tick(rate: u16, division: u16, tempo: u32) -> f32 {
    let microseconds = tempo as f32 / f32::from(division);
    f32::from(rate) * (microseconds / 1_000_000.0)
}

/// Frames for a number of ticks, with what was left over before
fn frames(ticks: u32, per_tick: f32, remainder: &mut f32) -> Option<u32> {
    let exact = ticks as f32 * per_tick + *remainder;
    if !(0.0..4_294_967_296.0).contains(&exact) {
        return None;
    }
    let whole = exact as u32;
    *remainder = exact - whole as f32;
    Some(whole)
}

struct Track<'a> {
    data: &'a [u8],
    delta: u32,
    running: u8,
    is_ended: bool,
}

impl Track<'_> {
    /// Adds a variable length quantity to the delta.
    fn read_delta(&mut self) -> Option<()> {
        loop {
            let (&byte, rest) = self.data.split_first()?;
            self.data = rest;
            self.delta = self
                .delta
                .wrapping_shl(7)
                .wrapping_add(u32::from(byte & 0x7f));
            if byte <= 0x7f {
                return Some(());
            }
        }
    }

    fn skip(&mut self, bytes: usize) {
        self.data = self.data.get(bytes..).unwrap_or_default();
    }

    /// The new tempo if a tempo event is next
    fn tempo(&self) -> Option<u32> {
        match *self.data {
            [0xff, 0x51, 0x03, a, b, c, ..] => match u32::from_be_bytes([0, a, b, c]) {
                0 => Some(500_000),
                tempo => Some(tempo),
            },
            _ => None,
        }
    }

    /// Keeps the status byte for the events that leave theirs out.
    fn keep_status(&mut self) {
        match self.data.first() {
            Some(&status @ 0x80..0xf0) => self.running = status,
            Some(0xf0 | 0xf7) => self.running = 0,
            _ => {}
        }
    }

    fn is_at_end_event(&self) -> bool {
        self.data.starts_with(&[0xff, 0x2f, 0x00])
    }
}

/// `_WM_ParseNewMidi`, `None` for a file that the library does not open
pub fn read(file: &[u8], rate: u16) -> Option<Sequence> {
    // The limits of `WildMidi_OpenBuffer`
    if !(18..=0x1fff_ffff).contains(&file.len()) {
        return None;
    }
    let header: &[u8; 14] = file.first_chunk()?;
    let word = |at: usize| u16::from_be_bytes([header[at], header[at + 1]]);
    let (format, count, division) = (word(8), word(10), word(12));
    if !header.starts_with(b"MThd\0\0\0\x06")
        || format > 2
        || count == 0
        || (format == 0 && count > 1)
        || division & 0x8000 != 0
    {
        return None;
    }
    let mut parser = Parser {
        sequence: Sequence {
            events: Vec::new(),
            frames: 0,
            patches: vec![0],
        },
        channels: [Channel::default(); 16],
        wanted: vec![false; 1 << 16].try_into().ok()?,
    };
    parser.wanted[0] = true;
    parser.channels[9].is_drum = true;
    parser.push(Kind::Nothing, 0, 0);

    let mut rest = &file[14..];
    let mut tracks = Vec::new();
    let mut smallest = 0x7fff_ffff;
    for index in 0..count {
        let header: &[u8; 8] = rest.first_chunk()?;
        let length = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
        if !header.starts_with(b"MTrk") || length < 3 {
            return None;
        }
        let data = rest.get(8..)?.get(..length)?;
        rest = &rest[8 + length..];
        // Some editors add a byte after the end of the track
        let end = [0xff, 0x2f, 0x00];
        let has_end = data.ends_with(&end) || data[..length - 1].ends_with(&end);
        if format != 0 && !has_end {
            return None;
        }
        let mut track = Track {
            data,
            delta: 0,
            running: 0,
            is_ended: false,
        };
        track.read_delta()?;
        if (format == 1 && track.delta < smallest) || (format != 1 && index == 0) {
            smallest = track.delta;
        }
        tracks.push(track);
    }

    let mut per_tick = frames_per_tick(rate, division, 500_000);
    let is_too_long = |ticks: u32, per_tick: f32| ticks as f32 >= 2_147_483_647.0 / per_tick;
    if smallest >= 0x7fff_ffff || is_too_long(smallest, per_tick) {
        return None;
    }
    let mut remainder = 0.0;
    let start = frames(smallest, per_tick, &mut remainder)?;
    parser.wait(start);

    if format == 1 {
        let mut passed = smallest;
        let mut ended = 0;
        while ended != tracks.len() {
            let mut next = 0;
            for track in &mut tracks {
                if track.is_ended {
                    continue;
                }
                let mut is_due = true;
                if track.delta != 0 {
                    track.delta = track.delta.wrapping_sub(passed);
                    is_due = track.delta == 0;
                }
                while is_due {
                    if track.data.is_empty() {
                        return None;
                    }
                    if track.is_at_end_event() {
                        ended += 1;
                        // Only the last end of a track is an event
                        if ended == usize::from(count) {
                            parser.event(track.data, track.running)?;
                        }
                        track.is_ended = true;
                        track.skip(3);
                        break;
                    }
                    track.keep_status();
                    if let Some(tempo) = track.tempo() {
                        per_tick = frames_per_tick(rate, division, tempo);
                    }
                    let used = parser.event(track.data, track.running)?;
                    track.skip(used);
                    track.read_delta()?;
                    is_due = track.delta == 0;
                }
                if !track.is_ended && (next == 0 || next > track.delta) {
                    next = track.delta;
                }
            }
            if is_too_long(next, per_tick) {
                return None;
            }
            passed = next;
            let step = frames(next, per_tick, &mut remainder)?;
            parser.wait(step);
        }
    } else {
        // One track after the other
        remainder = 0.0;
        let mut last = smallest;
        for track in &mut tracks {
            track.running = 0;
            while !track.is_ended {
                let used = parser.event(track.data, track.running)?;
                track.keep_status();
                if track.is_at_end_event() {
                    track.is_ended = true;
                } else {
                    if let Some(tempo) = track.tempo() {
                        per_tick = frames_per_tick(rate, division, tempo);
                    }
                    track.skip(used);
                    track.delta = 0;
                    if track.read_delta().is_none() {
                        if format != 0 {
                            return None;
                        }
                        track.is_ended = true;
                    } else {
                        // The original checks the delta before this one
                        if is_too_long(last, per_tick) {
                            return None;
                        }
                        let step = frames(track.delta, per_tick, &mut remainder)?;
                        parser.wait(step);
                    }
                }
                last = track.delta;
            }
        }
    }
    Some(parser.sequence)
}
