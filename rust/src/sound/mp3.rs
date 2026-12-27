//! MP3: `src/decoder_mpg123.cpp`, with what mpg123 1.34.1 does around the decoding of a frame.
//!
//! The samples of a frame come from the crate `nanomp3-core`. They differ from those of mpg123
//! by the rounding, at most by 1. Everything else is as mpg123 does it: which frames are taken,
//! the silence around the music that is cut off, positions and errors.

mod frame;
mod header;
mod parser;
mod track;

use std::io::{Read, Seek};

use self::track::{Status, Track};
use super::decoder::Source;
use super::{Broken, Format};
use crate::files::Stream;

pub struct Mp3 {
    track: Track,
    is_finished: bool,
}

impl Mp3 {
    /// `IsMp3` and `Open`. `None` if the file is none that can be played.
    pub fn open(mut file: Stream) -> Option<Self> {
        let mut start = Vec::new();
        (&mut file).take(3).read_to_end(&mut start).ok()?;
        file.rewind().ok()?;
        // Files with an ID3v2 tag are taken without a look at the rest
        if start != b"ID3" {
            file = check(file)?;
        }
        let mut track = Track::new(file, 1024);
        // `Open` asks for the format, and `GetFormat` asks again. A second time finds the first
        // frame behind more junk than one search goes through.
        track.take_format();
        track.take_format();
        Some(Self {
            track,
            is_finished: false,
        })
    }
}

/// `IsMp3`: reads the beginning and counts errors. Returns the file if there are few.
fn check(file: Stream) -> Option<Stream> {
    // Much junk in the middle is an error here, unlike when the file is played
    let mut track = Track::new(file, 64).without_sound();
    track.take_format();
    let mut buffer = [0; 512];
    let mut errors = 0;
    for _ in 0..10 {
        let (done, status) = track.read(&mut buffer);
        if status == Status::Done && done != 0 {
            return (errors == 0).then(|| track.into_file());
        }
        if status != Status::Ok {
            errors += 1;
        }
        if errors >= 3 {
            return None;
        }
    }
    Some(track.into_file())
}

impl Source for Mp3 {
    fn format(&self) -> Format {
        self.track.format()
    }

    fn keep_format(&mut self) {
        self.track.keep_format();
    }

    /// `FillBuffer`
    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        let mut decoded = 0;
        loop {
            // After an error or a new format mpg123 writes to the start of the buffer again
            let (done, status) = self.track.read(samples);
            decoded += done;
            if done == 0 || status == Status::Ok {
                if status == Status::Done {
                    self.is_finished = true;
                }
                // The original can count more than the buffer holds
                return Ok(decoded.min(samples.len()));
            }
        }
    }

    fn rewind(&mut self) {
        self.is_finished = false;
        self.track.rewind();
    }

    fn is_finished(&self) -> bool {
        self.is_finished
    }

    fn ticks(&self) -> i32 {
        self.track.tell() as i32
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::{BufReader, Cursor};

    use super::super::decoder::Decoder;
    use super::*;
    use crate::engine::testing::TestFolder;

    impl Mp3 {
        fn from_bytes(data: Vec<u8>) -> Option<Self> {
            Self::open(Stream::Memory(Cursor::new(data)))
        }
    }

    /// MPEG 1 layer III, 128 kbit/s, 44100 Hz, stereo: an empty side info gives silence.
    fn silent_frame() -> Vec<u8> {
        let mut frame = vec![0; 417];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x90, 0x00]);
        frame
    }

    /// An Info frame of LAME, and `count` frames of music
    fn file(count: u32, delay: u32, padding: u32) -> Vec<u8> {
        let mut data = silent_frame();
        data[36..40].copy_from_slice(b"Info");
        data[43] = 1;
        data[44..48].copy_from_slice(&count.to_be_bytes());
        data[48..52].copy_from_slice(b"LAME");
        let gaps = delay << 12 | padding;
        data[69..72].copy_from_slice(&gaps.to_be_bytes()[1..]);
        for _ in 0..count {
            data.extend(silent_frame());
        }
        data
    }

    fn read_all(mp3: &mut Mp3) -> usize {
        let mut buffer = [0; 1000];
        let mut total = 0;
        while !mp3.is_finished() {
            total += mp3.read(&mut buffer).unwrap();
        }
        total
    }

    #[test]
    fn cuts_the_silence_of_the_encoder_and_starts_again() {
        let mut mp3 = Mp3::from_bytes(file(10, 576, 1000)).unwrap();
        assert_eq!(mp3.format().rate, 44100);
        let samples = 10 * 1152 - 576 - 1000;
        for _ in 0..2 {
            assert_eq!(mp3.ticks(), 0);
            assert_eq!(read_all(&mut mp3), samples * 2);
            assert_eq!(mp3.ticks(), samples as i32);
            mp3.rewind();
            assert!(!mp3.is_finished());
        }
    }

    #[test]
    fn a_cut_off_file_ends() {
        let mut data = file(10, 576, 1000);
        data.truncate(data.len() - 100);
        let mut mp3 = Mp3::from_bytes(data).unwrap();
        // Nine whole frames, without the delay of encoder and decoder
        assert_eq!(read_all(&mut mp3), (9 * 1152 - 576 - 529) * 2);
    }

    /// It is read while it plays, so it can get shorter meanwhile.
    #[test]
    fn a_file_that_loses_its_end_plays_silence() {
        let folder = TestFolder::new("mp3-shorter");
        let path = folder.0.join("a.mp3");
        std::fs::write(&path, file(500, 0, 0)).unwrap();
        let open = || Stream::File(BufReader::new(File::open(&path).unwrap()));
        let mut decoder = Decoder::open(open(), |_| unreachable!("no MIDI")).unwrap();
        decoder.set_looping(true);
        let mut samples = [1; 2000];
        decoder.read(&mut samples).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_len(40_000))
            .unwrap();
        for _ in 0..1000 {
            samples.fill(1);
            decoder.read(&mut samples).unwrap();
            assert_eq!(samples, [0; 2000]);
        }
    }

    #[test]
    fn a_new_format_on_the_way_is_converted() {
        // MPEG 2 layer III, 64 kbit/s, 22050 Hz, mono
        let mut frame = vec![0; 208];
        frame[..4].copy_from_slice(&[0xff, 0xf3, 0x80, 0xc0]);
        let mut data = silent_frame().repeat(3);
        data.extend(frame.repeat(4));
        data.extend(silent_frame());
        let mut mp3 = Mp3::from_bytes(data).unwrap();
        mp3.keep_format();
        let format = mp3.format();
        assert_eq!(read_all(&mut mp3), (3 * 1152 + 4 * 576 * 2 + 1152) * 2);
        assert_eq!(mp3.format(), format);
    }

    #[test]
    fn takes_junk_in_front_but_no_text() {
        let mut data = vec![b'x'; 300];
        data.extend(file(10, 0, 0));
        assert!(Mp3::from_bytes(data).is_some());
        assert!(Mp3::from_bytes(b"some text ".repeat(20_000)).is_none());
        assert!(Mp3::from_bytes(Vec::new()).is_none());
    }
}
