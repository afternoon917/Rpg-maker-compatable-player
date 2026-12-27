//! `libxmp_load_sample` of `src/loaders/sample.c`.

use super::format::{
    GUARD, MAX_SAMPLE_SIZE, Pcm, SAMPLE_16BIT, SAMPLE_LOOP, SAMPLE_LOOP_BIDIR, SAMPLE_SLOOP,
    SAMPLE_SLOOP_BIDIR, SAMPLE_STEREO, Sample,
};
use super::hio::Input;

/// The bytes of all samples of a file together. Offsets in a file can name the same bytes
/// again and again.
pub const MOST_SAMPLE_BYTES: usize = 256 << 20;

/// What is left of `MOST_SAMPLE_BYTES`
pub struct Budget(pub usize);

/// How the bytes of a sample are stored
#[derive(Clone, Copy, Default)]
pub struct Stored {
    /// `SAMPLE_FLAG_DIFF`
    pub delta: bool,
    /// `SAMPLE_FLAG_UNS`
    pub unsigned: bool,
}

pub enum Source<'a, 'b> {
    File(&'a mut Input<'b>),
    /// `SAMPLE_FLAG_NOLOAD`: they are here already
    Buffer(&'a [u8]),
}

/// `None` if there is no memory for it
pub fn load(
    mut source: Source<'_, '_>,
    stored: Stored,
    sample: &mut Sample,
    budget: &mut Budget,
) -> Option<()> {
    if sample.len <= 0 {
        return Some(());
    }
    if sample.len > MAX_SAMPLE_SIZE {
        if let Source::File(file) = &mut source {
            file.skip(i64::from(sample.len));
        }
        return Some(());
    }
    let wide = sample.flg & SAMPLE_16BIT != 0;
    let stereo = sample.flg & SAMPLE_STEREO != 0;
    let channels = if stereo { 2 } else { 1 };
    let framelen = (if wide { 2 } else { 1 }) * channels;
    let extralen = 4 * framelen;
    let mut bytelen = sample.len as i64 * framelen as i64;

    if let Source::File(file) = &mut source {
        let position = file.tell();
        if position >= file.size() {
            return Some(());
        }
        let remaining = file.size() - position;
        if bytelen > remaining {
            bytelen = remaining;
            bytelen -= bytelen & (framelen as i64 - 1);
            sample.len = (bytelen / framelen as i64) as i32;
        }
    }

    sample.lps = sample.lps.max(0);
    sample.lpe = sample.lpe.min(sample.len);
    if sample.lps >= sample.len || sample.lps >= sample.lpe {
        sample.lps = 0;
        sample.lpe = 0;
        sample.flg &= !(SAMPLE_LOOP | SAMPLE_LOOP_BIDIR);
    }
    if sample.flg & SAMPLE_LOOP == 0 {
        sample.flg &= !SAMPLE_LOOP_BIDIR;
    }
    if sample.flg & SAMPLE_SLOOP == 0 {
        sample.flg &= !SAMPLE_SLOOP_BIDIR;
    }

    let bytelen = usize::try_from(bytelen).ok()?;
    budget.0 = budget.0.checked_sub(bytelen + extralen)?;
    let mut body = Vec::new();
    body.try_reserve_exact(bytelen).ok()?;
    body.resize(bytelen, 0);
    match source {
        Source::File(file) => {
            file.read(&mut body);
        }
        Source::Buffer(buffer) => {
            let len = buffer.len().min(body.len());
            body[..len].copy_from_slice(&buffer[..len]);
        }
    }
    let values = (sample.len.max(0) as usize).min(bytelen);
    if stored.delta {
        convert_delta(&mut body, values, wide, channels);
    }
    if stored.unsigned {
        convert_signal(&mut body, wide);
    }
    if stereo {
        interleave(&mut body, wide)?;
    }

    sample.data = if wide {
        let values = body
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]));
        Pcm::Wide(padded(values, bytelen / 2, channels)?)
    } else {
        let values = body.iter().map(|&b| b as i8);
        Pcm::Narrow(padded(values, bytelen, channels)?)
    };
    Some(())
}

/// The values with the last frame again behind the end and the first one before the start
fn padded<T: Copy + Default>(
    values: impl Iterator<Item = T>,
    len: usize,
    frame: usize,
) -> Option<Vec<T>> {
    let mut data = Vec::new();
    data.try_reserve_exact(GUARD + len + 4 * frame).ok()?;
    data.resize(GUARD, T::default());
    data.extend(values);
    for _ in 0..4 * frame {
        data.push(data[data.len() - frame]);
    }
    for i in 1..=GUARD {
        data[GUARD - i] = (GUARD + frame)
            .checked_sub(i)
            .and_then(|from| data.get(from).copied())
            .unwrap_or_default();
    }
    Some(data)
}

/// The channels follow each other; each starts its sum at 0
fn convert_delta(body: &mut [u8], len: usize, wide: bool, channels: usize) {
    for channel in 0..channels {
        if wide {
            let mut sum = 0u16;
            let part = body.get_mut(channel * len * 2..).unwrap_or(&mut []);
            for bytes in part.chunks_exact_mut(2).take(len) {
                sum = sum.wrapping_add(u16::from_le_bytes([bytes[0], bytes[1]]));
                bytes.copy_from_slice(&sum.to_le_bytes());
            }
        } else {
            let mut sum = 0u8;
            for byte in body.iter_mut().skip(channel * len).take(len) {
                sum = sum.wrapping_add(*byte);
                *byte = sum;
            }
        }
    }
}

fn convert_signal(body: &mut [u8], wide: bool) {
    let step = if wide { 2 } else { 1 };
    for byte in body.iter_mut().skip(step - 1).step_by(step) {
        *byte = byte.wrapping_add(0x80);
    }
}

/// From all left then all right to left and right in turn
fn interleave(body: &mut [u8], wide: bool) -> Option<()> {
    let mut separate = Vec::new();
    separate.try_reserve_exact(body.len()).ok()?;
    separate.extend_from_slice(body);
    let width = if wide { 2 } else { 1 };
    let (left, right) = separate.split_at(body.len() / 2);
    let frames = body.chunks_exact_mut(width * 2);
    for ((frame, l), r) in frames
        .zip(left.chunks_exact(width))
        .zip(right.chunks_exact(width))
    {
        frame[..width].copy_from_slice(l);
        frame[width..].copy_from_slice(r);
    }
    Some(())
}
