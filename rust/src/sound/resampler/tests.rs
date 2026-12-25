use super::*;
use crate::sound::decoder::Source;
use crate::sound::{Format, Kind};

/// The numbers 1, 2, 3 and so on
struct Numbers {
    format: Format,
    next: usize,
    count: usize,
}

impl Source for Numbers {
    fn format(&self) -> Format {
        self.format
    }

    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        let count = samples.len().min(self.count - self.next);
        for sample in &mut samples[..count] {
            self.next += 1;
            *sample = self.next as i16;
        }
        Ok(count)
    }

    fn rewind(&mut self) {
        self.next = 0;
    }

    fn is_finished(&self) -> bool {
        self.next == self.count
    }

    fn ticks(&self) -> i32 {
        0
    }
}

fn numbers(rate: u32, channels: usize, count: usize) -> Option<Resampler> {
    let format = Format { rate, channels };
    let source = Numbers {
        format,
        next: 0,
        count,
    };
    Resampler::new(Decoder::of_source(Kind::Wav, Box::new(source)))
}

#[test]
fn mono_becomes_stereo() {
    let mut resampler = numbers(44100, 1, 3).unwrap();
    resampler.set_rate(44100);
    assert_eq!(resampler.channels(), 2);
    let mut samples = [9; 10];
    assert_eq!(resampler.read(&mut samples), Ok(6));
    // The second sample of the first frame is the quirk
    assert_eq!(samples, [1, 2, 2, 2, 3, 3, 0, 0, 0, 0]);
    assert!(resampler.is_finished());
    assert_eq!(resampler.read(&mut samples), Ok(0));
    assert_eq!(samples, [0; 10]);
}

#[test]
fn a_sound_ends() {
    for (rate, channels, count) in [(8000, 1, 1000), (96000, 2, 1001), (22050, 3, 0)] {
        for pitch in [-5, 0, 10, 100, 400, i32::MAX] {
            let mut resampler = numbers(rate, channels, count).unwrap();
            resampler.set_pitch(pitch);
            resampler.set_rate(44100);
            let mut samples = vec![0; 64 * resampler.channels()];
            let calls = (0..100_000).take_while(|_| {
                let read = resampler.read(&mut samples);
                !resampler.is_finished() && read.is_ok()
            });
            assert!(calls.count() < 100_000, "{rate} {pitch}");
        }
    }
}

#[test]
fn odd_formats() {
    assert!(numbers(0, 1, 0).is_none());
    assert!(numbers(44100, 0, 0).is_none());
    for (rate, channels) in [(1, 1), (u32::MAX, 2), (44100, 300), (44100, 600)] {
        let mut resampler = numbers(rate, channels, 5000).unwrap();
        resampler.set_rate(48000);
        for size in [0, 1, 2, 3, 1000, 4096] {
            let mut samples = vec![0; size];
            if let Ok(read) = resampler.read(&mut samples) {
                assert!(read <= size);
            }
        }
    }
}
