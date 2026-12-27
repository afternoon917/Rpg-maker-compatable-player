//! The MIDI macros of an Impulse Tracker file. Of all the MIDI bytes that they can write, only
//! those that set the filter have an effect.

/// `struct midi_macro_data`
pub struct Midi {
    pub param: [[u8; 32]; 16],
    pub fixed: [[u8; 32]; 128],
}

/// The values that the letters of a macro stand for
#[derive(Default)]
pub struct Values {
    pub parameter: i32,
    pub key: i32,
    pub channel: i32,
    pub offset: i32,
    pub reverse: i32,
    pub velocity: i32,
    pub volume: i32,
    pub pan: i32,
    pub final_pan: i32,
}

/// The filter settings that a macro changes
pub struct Target<'a> {
    pub cutoff: &'a mut i32,
    pub resonance: &'a mut i32,
}

impl Target<'_> {
    /// `apply_midi_macro_effect`
    pub fn apply(&mut self, kind: i32, value: i32) {
        match kind {
            0 => *self.cutoff = value << 1,
            1 => *self.resonance = value << 1,
            _ => {}
        }
    }
}

struct Reader<'a> {
    text: &'a [u8],
    values: &'a Values,
    buffered: Option<u8>,
}

impl Reader<'_> {
    /// `midi_nibble`
    fn nibble(&mut self) -> Option<i32> {
        if let Some(nibble) = self.buffered.take() {
            return Some(i32::from(nibble));
        }
        while let Some((&c, rest)) = self.text.split_first() {
            if c == 0 {
                break;
            }
            self.text = rest;
            let v = self.values;
            let byte = match c {
                b'0'..=b'9' => return Some(i32::from(c - b'0')),
                b'A'..=b'F' => return Some(i32::from(c - b'A') + 10),
                b'z' => v.parameter,
                b'n' => v.key & 0x7f,
                b'h' => v.channel,
                b'o' => v.offset,
                b'm' => v.reverse,
                b'v' => v.velocity,
                b'u' => v.volume,
                b'x' => v.pan,
                b'y' => v.final_pan,
                b'a' | b'b' | b'p' | b's' => 0,
                b'c' => return Some(0),
                _ => continue,
            };
            if byte >= 0 {
                self.buffered = Some((byte & 0xf) as u8);
                return Some((byte >> 4) & 0xf);
            }
        }
        None
    }

    fn byte(&mut self) -> i32 {
        let high = self.nibble();
        let low = self.nibble();
        match (high, low) {
            (Some(high), Some(low)) => (high << 4) | low,
            _ => -1,
        }
    }
}

/// `execute_midi_macro`
pub fn execute(text: &[u8], values: &Values, target: &mut Target) {
    let mut reader = Reader {
        text,
        values,
        buffered: None,
    };
    while reader.text.first().is_some_and(|&c| c != 0) {
        let mut command = -1;
        let mut byte = reader.byte();
        if byte == 0xf0 {
            byte = reader.byte();
            if byte == 0xf0 || byte == 0xf1 {
                command = byte & 0xf;
            }
        }
        if command < 0 {
            if byte == 0xfa || byte == 0xfc || byte == 0xff {
                target.apply(0, 127);
                target.apply(1, 0);
            }
            continue;
        }
        command = reader.byte() | (command << 8);
        let value = reader.byte();
        if (0..0x80).contains(&command) && (0..0x80).contains(&value) {
            target.apply(command, value);
        }
    }
}
