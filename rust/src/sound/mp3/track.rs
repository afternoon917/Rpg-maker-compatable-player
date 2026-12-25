//! An open file as mpg123 keeps it: `get_next_frame`, `mpg123_decode`, `mpg123_tell` and
//! `mpg123_seek_frame` of `libmpg123.c`, and the cutting of the silence around the music
//! ("gapless") of `frame.c` and `gapless.h`.
//! Follows mpg123 1.34.1, by Michael Hipp, Thomas Orgis and the mpg123 project, LGPL 2.1.

use super::frame::{FrameDecoder, MAX_SAMPLES};
use super::header::Header;
use super::parser::{Frame, Parser, Stop};
use crate::files::Stream;
use crate::sound::Format;

/// Samples of silence that the filters of a layer III decoder put in front
const DECODER_DELAY: i64 = 529;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Done,
    Error,
    NewFormat,
}

/// The samples of the music among those of all frames, counted in one channel
#[derive(Clone, Copy, Default)]
struct Cut {
    /// Frames that the Info frame announces. 0 cuts nothing.
    frames: i64,
    begin: i64,
    end: i64,
    full_end: i64,
}

pub struct Track {
    parser: Parser,
    decoder: FrameDecoder,
    /// Layer III frames are only counted, not decoded.
    is_silent: bool,
    /// The frame that was read last, if it is not decoded yet
    frame: Option<Frame>,
    /// It is to be heard. Without this it is only decoded if it is before the first one.
    is_due: bool,
    header: Header,
    /// `None` before the first frame
    format: Option<Format>,
    has_new_format: bool,
    /// All that is read has this format, whatever the frames have.
    kept_format: Option<Format>,
    /// How far the last sample of a frame with another rate reaches into the next one
    phase: u32,
    is_fresh: bool,
    cut: Cut,
    /// The first frame that is heard, and the samples of it that are not
    first_frame: i64,
    first_skip: i64,
    /// The last frame that is heard, or -1, and the samples of it that are
    last_frame: i64,
    last_keep: i64,
    /// Frames from here to `first_frame` are decoded for their effect on the following ones.
    ignore_frame: i64,
    /// The samples of the last frame that are not read yet are `buffer[start..end]`.
    buffer: Vec<i16>,
    start: usize,
    end: usize,
}

impl Track {
    pub fn new(file: Stream, resync_limit: u64) -> Self {
        Self {
            parser: Parser::new(file, resync_limit),
            decoder: FrameDecoder::new(),
            is_silent: false,
            frame: None,
            is_due: false,
            header: Header::default(),
            format: None,
            has_new_format: false,
            kept_format: None,
            phase: 0,
            is_fresh: true,
            cut: Cut::default(),
            first_frame: 0,
            first_skip: 0,
            last_frame: -1,
            last_keep: 0,
            ignore_frame: -4,
            buffer: vec![0; MAX_SAMPLES],
            start: 0,
            end: 0,
        }
    }

    /// For finding out whether the file is readable: the samples are not wanted.
    pub fn without_sound(mut self) -> Self {
        self.is_silent = true;
        self
    }

    pub fn into_file(self) -> Stream {
        self.parser.into_file()
    }

    /// `mpg123_format` with the format that the file has now
    pub fn keep_format(&mut self) {
        self.kept_format = Some(self.format());
    }

    /// `mpg123_getformat`, which also takes back the news of a new format
    pub fn take_format(&mut self) -> Format {
        if self.parser.number >= 0 || self.next_frame().is_ok() {
            self.has_new_format = false;
        }
        self.format()
    }

    pub fn format(&self) -> Format {
        // What the original reports is not defined if there is no frame at all
        self.kept_format.or(self.format).unwrap_or(Format {
            rate: 44100,
            channels: 2,
        })
    }

    fn read_frame(&mut self) -> Result<(), Status> {
        self.frame = None;
        self.is_due = false;
        let result = self.parser.next_frame();
        if std::mem::take(&mut self.parser.has_lost_sync) {
            self.decoder.lose_reservoir();
        }
        match result {
            Ok(frame) => {
                self.take(frame);
                Ok(())
            }
            Err(stop) => Err(if stop == Stop::End || self.parser.is_at_end() {
                Status::Done
            } else {
                Status::Error
            }),
        }
    }

    fn take(&mut self, frame: Frame) {
        self.header = frame.header;
        let format = Format {
            rate: self.header.rate(),
            channels: self.header.channels(),
        };
        if self.format != Some(format) {
            self.format = Some(format);
            self.has_new_format = true;
            self.phase = format.rate / 2;
        }
        self.frame = Some(frame);
        self.is_due = true;
    }

    /// Decodes the frame that was read into the buffer.
    fn decode_frame(&mut self) {
        let len = self.header.samples() * self.header.channels();
        self.is_due = false;
        self.start = 0;
        self.end = len;
        self.buffer.clear();
        self.buffer.resize(MAX_SAMPLES, 0);
        let samples = &mut self.buffer[..len];
        if let Some(frame) = self.frame.take()
            && !self.is_silent
        {
            let body = self.parser.body(&frame);
            self.decoder.decode(frame.header, body, samples);
        }
    }

    /// Reads on to the next frame that is to be heard: `get_next_frame`.
    fn next_frame(&mut self) -> Result<(), Status> {
        loop {
            let number = self.parser.number;
            if number < self.first_frame && number >= self.ignore_frame && self.frame.is_some() {
                self.decode_frame();
                self.end = 0;
            }
            self.read_frame()?;
            if self.parser.number >= self.first_frame {
                break;
            }
        }
        if self.is_fresh {
            self.is_fresh = false;
            self.prepare_cut();
            self.seek_frame_bounds(self.parser.number);
            if self.parser.number < self.first_frame {
                return self.next_frame();
            }
        }
        Ok(())
    }

    /// `INT123_frame_gapless_init` and `_realinit`
    fn prepare_cut(&mut self) {
        let Some(encoding) = self.parser.encoding else {
            return;
        };
        let frames = encoding.frames as i64;
        if frames > 0 {
            let full_end = frames.saturating_mul(self.header.samples() as i64);
            self.cut = Cut {
                frames,
                begin: encoding.delay as i64 + DECODER_DELAY,
                end: full_end.saturating_sub(encoding.padding as i64) + DECODER_DELAY,
                full_end,
            };
        }
    }

    /// `INT123_frame_set_frameseek`
    fn seek_frame_bounds(&mut self, frame: i64) {
        let samples = self.header.samples() as i64;
        self.first_frame = frame;
        self.first_skip = 0;
        self.last_frame = -1;
        self.last_keep = 0;
        if self.cut.frames > 0 {
            let begin = self.cut.begin / samples;
            if frame <= begin {
                self.first_frame = begin;
                self.first_skip = self.cut.begin - begin * samples;
            }
            if self.cut.end > 0 {
                self.last_frame = self.cut.end / samples;
                self.last_keep = self.cut.end - self.last_frame * samples;
            }
        }
        let before = if self.header.layer() == 3 { 4 } else { 2 };
        self.ignore_frame = self.first_frame - before;
    }

    /// Takes the silence out of the frame in the buffer: `frame_buffercheck`.
    fn cut_buffer(&mut self) {
        let number = self.parser.number;
        if self.cut.frames > 0 && number >= self.cut.frames {
            return;
        }
        let channels = self.header.channels();
        let samples = |count: i64| usize::try_from(count).map_or(0, |count| count * channels);
        if self.last_frame > -1 && number >= self.last_frame {
            let keep = if number == self.last_frame {
                samples(self.last_keep)
            } else {
                0
            };
            self.end = self.end.min(self.start + keep);
        }
        if self.first_skip != 0 && number == self.first_frame {
            let skip = samples(self.first_skip);
            if self.end - self.start > skip {
                self.start += skip;
            } else {
                self.end = self.start;
            }
            self.first_skip = 0;
        }
    }

    /// Brings the buffer to the format that is kept. A new rate is reached as simply as mpg123
    /// does it: samples are left out or repeated.
    fn convert_buffer(&mut self) {
        let (Some(kept), Some(format)) = (self.kept_format, self.format) else {
            return;
        };
        if kept == format {
            return;
        }
        let mut converted = Vec::new();
        for frame in self.buffer[self.start..self.end].chunks_exact(format.channels) {
            let (left, right) = (i32::from(frame[0]), i32::from(frame[format.channels - 1]));
            let middle = ((left + right) / 2) as i16;
            self.phase += kept.rate;
            while self.phase >= format.rate {
                self.phase -= format.rate;
                match kept.channels {
                    1 => converted.push(middle),
                    _ => converted.extend([left as i16, right as i16]),
                }
            }
        }
        self.buffer = converted;
        self.start = 0;
        self.end = self.buffer.len();
    }

    /// `mpg123_read`: returns how many samples are written to the start of `out`.
    pub fn read(&mut self, out: &mut [i16]) -> (usize, Status) {
        let mut done = 0;
        loop {
            if self.is_due {
                if std::mem::take(&mut self.has_new_format) && self.kept_format.is_none() {
                    return (done, Status::NewFormat);
                }
                self.decode_frame();
                self.cut_buffer();
                self.convert_buffer();
            }
            if self.start < self.end {
                let count = (self.end - self.start).min(out.len() - done);
                out[done..done + count]
                    .copy_from_slice(&self.buffer[self.start..self.start + count]);
                self.start += count;
                done += count;
                if done == out.len() {
                    return (done, Status::Ok);
                }
            } else if let Err(status) = self.next_frame() {
                return (done, status);
            }
        }
    }

    /// `mpg123_tell`: the position in samples of one channel
    pub fn tell(&self) -> i64 {
        let number = self.parser.number;
        if number < 0 {
            return 0;
        }
        let samples = self.header.samples() as i64;
        let format = self.format();
        let (rate, frame_rate) = (i64::from(format.rate), i64::from(self.header.rate()));
        let buffered = ((self.end - self.start) / format.channels) as i64;
        let buffered = buffered * frame_rate / rate;
        let position = if number < self.first_frame || number == self.first_frame && self.is_due {
            self.first_frame * samples + self.first_skip
        } else if self.is_due {
            number * samples - buffered
        } else {
            (number + 1) * samples - buffered
        };
        // `sample_adjust`
        let cut = self.cut;
        let position = if position <= cut.end {
            position - cut.begin
        } else if position < cut.full_end {
            cut.end - cut.begin
        } else {
            position - (cut.full_end - cut.end + cut.begin)
        };
        position.max(0).saturating_mul(rate) / frame_rate
    }

    /// `mpg123_seek_frame` to the start
    pub fn rewind(&mut self) {
        if self.parser.number < 0 && self.next_frame().is_err() {
            return;
        }
        self.seek_frame_bounds(0);
        self.seek(self.ignore_frame.max(0));
    }

    /// `do_the_seek`
    fn seek(&mut self, target: i64) {
        self.start = 0;
        self.end = 0;
        let number = self.parser.number;
        if number < self.first_frame {
            self.is_due = false;
            if number > target {
                return;
            }
        }
        if number == target && (self.is_due || target < self.first_frame) {
            return;
        }
        if number == target - 1 {
            self.is_due = false;
            return;
        }
        self.decoder.reset();
        self.parser.jump(target);
        let (format, was_new) = (self.format, self.has_new_format);
        while self.parser.number < target {
            if self.read_frame().is_err() {
                break;
            }
        }
        // Formats of the frames that were only passed do not count
        self.has_new_format = was_new || format != self.format;
        if self.parser.number < self.first_frame {
            self.is_due = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(from: (u32, usize), to: (u32, usize), samples: &[i16]) -> Vec<i16> {
        let format = |(rate, channels)| Some(Format { rate, channels });
        let mut track = Track::new(Stream::Memory(Default::default()), 0);
        track.kept_format = format(to);
        track.format = format(from);
        track.phase = from.0 / 2;
        track.buffer = samples.to_vec();
        track.end = samples.len();
        track.convert_buffer();
        track.buffer[track.start..track.end].to_vec()
    }

    #[test]
    fn converts_rate_and_channels() {
        let samples = [10, 20, 30, 40, 50, 60];
        assert_eq!(convert((8000, 2), (8000, 2), &samples), samples);
        assert_eq!(convert((8000, 2), (8000, 1), &samples), [15, 35, 55]);
        let twice = [10, 10, 10, 10, 20, 20, 20, 20];
        assert_eq!(convert((8000, 1), (16000, 2), &samples[..2]), twice);
        assert_eq!(convert((16000, 1), (8000, 1), &samples), [10, 30, 50]);
    }
}
