use std::io::Cursor;

use super::*;

fn chunk(id: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let size = content.len() as u32;
    let mut chunk = [&id[..], &size.to_le_bytes(), content].concat();
    chunk.resize(chunk.len() + content.len() % 2, 0);
    chunk
}

fn fmt(tag: u16, channels: u16, block_align: u16, bits: u16) -> Vec<u8> {
    let mut content = Vec::new();
    content.extend(tag.to_le_bytes());
    content.extend(channels.to_le_bytes());
    content.extend(8000u32.to_le_bytes());
    content.extend(0u32.to_le_bytes());
    content.extend(block_align.to_le_bytes());
    content.extend(bits.to_le_bytes());
    chunk(b"fmt ", &content)
}

fn open(chunks: &[Vec<u8>]) -> Option<Wav> {
    let bytes = [b"RIFF\0\0\0\0WAVE".to_vec(), chunks.concat()].concat();
    Wav::open(Stream::Memory(Cursor::new(bytes)))
}

fn read(wav: &mut Wav, size: usize) -> Vec<i16> {
    let mut samples = vec![0; size];
    let count = wav.read(&mut samples).unwrap();
    samples.truncate(count);
    samples
}

#[test]
fn needs_both_chunks_in_this_order() {
    let data = chunk(b"data", &[0; 4]);
    assert!(open(&[fmt(1, 1, 2, 16), data.clone()]).is_some());
    assert!(open(&[data, fmt(1, 1, 2, 16)]).is_none());
    assert!(open(&[fmt(1, 1, 2, 16)]).is_none());
}

#[test]
fn a_buffer_that_splits_a_frame_ends_the_sound() {
    let data = chunk(b"data", &[1, 0, 2, 0, 3, 0, 4, 0, 5, 0]);
    let mut wav = open(&[fmt(1, 2, 4, 16), data]).unwrap();
    // The half frame at the end of the data is not there
    assert_eq!(read(&mut wav, 3), [1, 2]);
    assert!(wav.is_finished());
    assert_eq!(wav.ticks(), 1);
    assert!(read(&mut wav, 2).is_empty());
    wav.rewind();
    assert_eq!(read(&mut wav, 4), [1, 2, 3, 4]);
    assert!(!wav.is_finished());
}

#[test]
fn converts_to_16_bits() {
    let cases: [(u16, u16, &[u8], i16); 6] = [
        (1, 8, &[0], -32768),
        (1, 24, &[0xff, 0x34, 0x12], 0x1234),
        (1, 64, &[0, 0, 0, 0, 0, 0, 0x34, 0x12], 0x1234),
        (3, 32, &1.5f32.to_le_bytes(), 32767),
        (6, 8, &[0], -5504),
        (7, 8, &[0], -32124),
    ];
    for (tag, bits, data, sample) in cases {
        let data = chunk(b"data", data);
        let mut wav = open(&[fmt(tag, 1, bits / 8, bits), data]).unwrap();
        assert_eq!(read(&mut wav, 1), [sample], "tag {tag}, {bits} bits");
    }
}

#[test]
fn a_damaged_adpcm_block_stays_until_a_frame_was_read() {
    // Predictor 9 does not exist. The two samples of the header are still heard.
    let block = [9, 16, 0, 2, 0, 1, 0, 0];
    let mut wav = open(&[fmt(2, 1, 8, 4), chunk(b"data", &block)]).unwrap();
    assert!(read(&mut wav, 4).is_empty());
    wav.rewind();
    assert_eq!(read(&mut wav, 4), [1, 2]);
    wav.rewind();
    assert!(read(&mut wav, 4).is_empty());
}
