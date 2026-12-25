//! Music that repeats a part of itself, told by comments in the file as for RPG Maker VX:
//! what `src/decoder_oggvorbis.cpp` and `src/decoder_opus.cpp` have in common.

use std::ops::Range;

use crate::sound::decoder::Source;
use crate::sound::{Broken, Format};

/// The numbers of the comments LOOPSTART, LOOPLENGTH and LOOPEND, in frames
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoopTags {
    start: Option<i32>,
    length: Option<i32>,
    end: Option<i32>,
}

impl LoopTags {
    /// Reads the list of comments, which is the same for Vorbis and Opus. Returns also what comes
    /// behind it. `None` if it is damaged.
    pub fn read(bytes: &[u8]) -> Option<(Self, &[u8])> {
        let (_vendor, rest) = split_text(bytes)?;
        let (count, mut rest) = split_number(rest)?;
        if count > rest.len() / 4 {
            return None;
        }
        let mut tags = Self::default();
        for _ in 0..count {
            let comment;
            (comment, rest) = split_text(rest)?;
            tags.add(comment);
        }
        Some((tags, rest))
    }

    /// Only the first comment with a name counts.
    fn add(&mut self, comment: &[u8]) {
        let Some(name_size) = comment.iter().position(|&byte| byte == b'=') else {
            return;
        };
        let (name, value) = (&comment[..name_size], &comment[name_size + 1..]);
        for (tag, number) in [
            ("LOOPSTART", &mut self.start),
            ("LOOPLENGTH", &mut self.length),
            ("LOOPEND", &mut self.end),
        ] {
            if name.eq_ignore_ascii_case(tag.as_bytes()) {
                number.get_or_insert_with(|| parse_number(value));
            }
        }
    }

    /// The part of a sound of `total` frames that is repeated
    pub fn range(self, total: i64) -> Option<Range<i64>> {
        let start = i64::from(self.start?).min(total);
        if start < 0 {
            return None;
        }
        // A length is used even if it is bad: then the end does not count.
        let end = match (self.length.map(i64::from), self.end.map(i64::from)) {
            (Some(length @ 0..), _) => (start + length).min(total),
            (None, Some(end @ 0..)) => end.clamp(start, total),
            _ => total,
        };
        Some(start..if start == total { total } else { end })
    }
}

fn split_number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let (number, rest) = bytes.split_first_chunk()?;
    Some((u32::from_le_bytes(*number) as usize, rest))
}

fn split_text(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (size, rest) = split_number(bytes)?;
    rest.split_at_checked(size)
}

/// `atoi` of the C library on a system with 64 bits: what does not fit is cut off.
fn parse_number(text: &[u8]) -> i32 {
    let is_space = |byte: &u8| matches!(byte, b' ' | b'\t'..=b'\r');
    let start = text.iter().position(|byte| !is_space(byte));
    let text = &text[start.unwrap_or(text.len())..];
    let (is_negative, digits) = match text {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] => (false, digits),
        digits => (false, digits),
    };
    let digits = digits.iter().take_while(|byte| byte.is_ascii_digit());
    let number = digits.fold(0i64, |number, digit| {
        let digit = i64::from(digit - b'0');
        let digit = if is_negative { -digit } else { digit };
        number.saturating_mul(10).saturating_add(digit)
    });
    number as i32
}

/// A file whose position can be told and changed
pub trait Track: Send {
    /// Writes some samples and returns how many, 0 at the end.
    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken>;

    /// Goes to a frame. After a failure the original goes on with whatever it finds.
    fn seek(&mut self, frame: i64);

    /// In frames
    fn position(&self) -> i64;
}

/// A file that ends where its loop ends and is rewound to where the loop starts
pub struct Looped<T> {
    track: T,
    format: Format,
    range: Option<Range<i64>>,
    is_finished: bool,
    /// A loop without any length has been reached: silence for ever.
    is_silent: bool,
}

impl<T: Track> Looped<T> {
    pub fn new(track: T, format: Format, range: Option<Range<i64>>) -> Self {
        Self {
            track,
            format,
            range,
            is_finished: false,
            is_silent: false,
        }
    }
}

impl<T: Track> Source for Looped<T> {
    fn format(&self) -> Format {
        self.format
    }

    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        if self.is_silent {
            samples.fill(0);
            return Ok(samples.len());
        }
        let mut written = 0;
        loop {
            let read = self.track.read(&mut samples[written..])?;
            // What was read last before the end of the loop does not count.
            let is_behind = |range: &Range<i64>| self.track.position() >= range.end;
            if read == 0 || self.range.as_ref().is_some_and(is_behind) {
                self.is_finished = true;
                break;
            }
            written += read;
            if written >= samples.len() {
                break;
            }
        }
        Ok(written)
    }

    fn rewind(&mut self) {
        self.is_finished = false;
        self.track
            .seek(self.range.as_ref().map_or(0, |range| range.start));
        self.is_silent = self.range.as_ref().is_some_and(Range::is_empty);
    }

    fn is_finished(&self) -> bool {
        self.is_finished && !self.is_silent
    }

    fn ticks(&self) -> i32 {
        self.track.position() as i32
    }
}

/// Rounds to the nearest whole number, halves to the even one. `sample` is in the range of an
/// `i16`.
///
/// Only the last digits are left in a number that is large enough. This is much faster than a
/// call of the C library, which `round_ties_even` is on some processors.
pub fn round(sample: f32) -> i16 {
    const LARGE: f32 = 12_582_912.0; // 1.5 * 2^23
    (sample + LARGE).to_bits() as i16
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn list(comments: &[&str]) -> Vec<u8> {
        let mut bytes = vec![2, 0, 0, 0, b'm', b'e'];
        bytes.extend((comments.len() as u32).to_le_bytes());
        for comment in comments {
            bytes.extend((comment.len() as u32).to_le_bytes());
            bytes.extend(comment.as_bytes());
        }
        bytes
    }

    #[test]
    fn numbers_are_read_like_in_c() {
        let numbers = [
            ("12", 12),
            (" \t\n\x0b-7x9", -7),
            ("+5 6", 5),
            ("- 5", 0),
            ("", 0),
            ("4294967297", 1),
            ("99999999999999999999", -1),
            ("-99999999999999999999", 0),
        ];
        for (text, number) in numbers {
            assert_eq!(parse_number(text.as_bytes()), number, "{text}");
        }
    }

    #[test]
    fn rounds_like_the_processor() {
        for number in (0..0xffff_ffffu32).step_by(9973).map(f32::from_bits) {
            if (-32768.0..=32767.0).contains(&number) {
                assert_eq!(round(number), number.round_ties_even() as i16);
            }
        }
        assert_eq!([0.5, 1.5, -0.5, -2.5].map(round), [0, 2, 0, -2]);
    }

    fn range(comments: &[&str], total: i64) -> Option<Range<i64>> {
        let mut bytes = list(comments);
        bytes.push(1);
        let (tags, rest) = LoopTags::read(&bytes).unwrap();
        assert_eq!(rest, [1]);
        assert!(LoopTags::read(&bytes[..bytes.len() - 2]).is_none() || comments.is_empty());
        tags.range(total)
    }

    #[test]
    fn comments_give_the_loop() {
        assert_eq!(range(&["TITLE=x"], 100), None);
        assert_eq!(range(&["LoopStart=20", "LOOPSTART=5"], 100), Some(20..100));
        assert_eq!(range(&["LOOPSTART=-1", "LOOPLENGTH=5"], 100), None);
        let start = "LOOPSTART=20";
        let cases = [
            (vec![start, "LOOPLENGTH=30", "LOOPEND=40"], 20..50),
            (vec!["LOOPLENGTH=300", start], 20..100),
            (vec![start, "LOOPLENGTH=-1", "LOOPEND=40"], 20..100),
            (vec![start, "LOOPLENGTH=0"], 20..20),
            (vec![start, "LOOPEND=40"], 20..40),
            (vec![start, "LOOPEND=4"], 20..20),
            (vec![start, "LOOPEND=-4"], 20..100),
            (vec!["LOOPSTART=500", "LOOPEND=4"], 100..100),
        ];
        for (comments, loop_range) in cases {
            assert_eq!(range(&comments, 100), Some(loop_range), "{comments:?}");
        }
    }

    /// Gives its frames, all of them the position, in portions of up to 30.
    struct Counting {
        position: i64,
    }

    impl Track for Counting {
        fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
            let count = (100 - self.position).min(30).min(samples.len() as i64);
            for sample in &mut samples[..count as usize] {
                *sample = self.position as i16;
                self.position += 1;
            }
            Ok(count as usize)
        }

        fn seek(&mut self, frame: i64) {
            self.position = frame;
        }

        fn position(&self) -> i64 {
            self.position
        }
    }

    fn looped(position: i64, range: Option<Range<i64>>) -> Looped<Counting> {
        let format = Format {
            rate: 1,
            channels: 1,
        };
        Looped::new(Counting { position }, format, range)
    }

    #[test]
    fn the_portion_with_the_end_of_the_loop_is_lost() {
        let mut looped = looped(0, Some(10..70));
        let mut samples = [0; 40];
        assert_eq!(looped.read(&mut samples), Ok(40));
        assert_eq!(looped.read(&mut samples), Ok(0));
        assert!(looped.is_finished());
        assert_eq!(looped.ticks(), 70);
        looped.rewind();
        assert!(!looped.is_finished());
        assert_eq!((looped.read(&mut samples), samples[0]), (Ok(40), 10));
    }

    #[test]
    fn empty_loop_is_silent() {
        let mut looped = looped(0, Some(50..50));
        let mut samples = [0; 40];
        assert_eq!(looped.read(&mut samples), Ok(40));
        assert_eq!(looped.read(&mut samples), Ok(0));
        looped.rewind();
        assert_eq!((looped.read(&mut samples), samples), (Ok(40), [0; 40]));
        assert!(!looped.is_finished());
    }

    #[test]
    fn without_a_loop_it_ends_at_the_end() {
        let mut looped = looped(60, None);
        assert_eq!(looped.read(&mut [0; 40]), Ok(40));
        assert!(!looped.is_finished());
        assert_eq!(looped.read(&mut [0; 40]), Ok(0));
        assert!(looped.is_finished());
    }
}
