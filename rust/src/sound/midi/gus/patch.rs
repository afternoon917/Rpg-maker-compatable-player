//! GUS patch files (`gus_pat.c`, `sample.c`): instruments of one or more samples.

use super::config::{CLAMPED, ENVELOPE, LOOP, PatchDef, SUSTAIN};
use super::tables::ENVELOPE_TIMES;

/// Bits of the sample modes that say how the data is stored
const WIDE: u8 = 0x01;
const UNSIGNED: u8 = 0x02;
const PINGPONG: u8 = 0x08;
const REVERSE: u8 = 0x10;

const HEADER: usize = 239;
const SAMPLE_HEADER: usize = 96;

/// `struct _sample`: positions are counted in 1/1024 of a sample.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub data: Vec<i16>,
    pub data_length: u32,
    pub loop_start: u32,
    pub loop_end: u32,
    pub loop_size: u32,
    pub low: u32,
    pub high: u32,
    pub step_divisor: u32,
    pub modes: u8,
    pub rates: [i32; 7],
    pub targets: [i32; 7],
    pub scale_frequency: u16,
    pub scale_factor: u16,
}

/// How much the envelope level changes per frame to go through all of it in `seconds`
fn envelope_rate(rate: u16, seconds: f32) -> i32 {
    (4_194_303.0 / (f32::from(rate) * seconds)) as i32
}

/// `_WM_load_gus_pat`, `None` for a file that the library does not load. `units` is how many
/// values all samples may have together.
pub fn read(file: &[u8], rate: u16, units: &mut usize) -> Option<Vec<Sample>> {
    let is_patch = file.starts_with(b"GF1PATCH110\0ID#000002\0")
        || file.starts_with(b"GF1PATCH100\0ID#000002\0");
    if file.len() < HEADER || !is_patch || file[82] > 1 || file[151] > 1 {
        return None;
    }
    let mut samples = Vec::new();
    let mut start = HEADER;
    for _ in 0..file[198] {
        let mut header: [u8; SAMPLE_HEADER] = file.get(start..)?.first_chunk().copied()?;
        start += SAMPLE_HEADER;
        let long = |at: usize| u32::from_le_bytes([0, 1, 2, 3].map(|i| header[at + i]));
        let word = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
        let mut fraction = header[7];
        let (length, mut loop_start, mut loop_end) = (long(8), long(12), long(16));
        let sample_rate = u32::from(word(20));
        let root = long(30);
        let modes = header[55];
        let mut scale = (word(56), word(58));
        if scale == (0, 0) {
            scale = (60, 1024);
        }
        if loop_start > loop_end {
            std::mem::swap(&mut loop_start, &mut loop_end);
            fraction = fraction.rotate_left(4);
        }
        // The original divides by the sample rate and stops the program for 0
        if length == 0
            || length as usize > file.len() - start
            || loop_end > length
            || length > u32::MAX >> 10
            || sample_rate == 0
        {
            return None;
        }
        let mut sample = Sample {
            low: long(22),
            high: long(26),
            step_divisor: (root.wrapping_mul(512) / sample_rate).wrapping_mul(2),
            modes,
            scale_frequency: scale.0,
            scale_factor: scale.1,
            ..Sample::default()
        };

        // Sustain release and release time are often mixed up
        let whole_seconds = |index: u8| ENVELOPE_TIMES[usize::from(index)] as u8;
        if whole_seconds(header[40]) < whole_seconds(header[41]) {
            header[40] = header[41];
            header[41] = 0x3f;
            header[42] = 0x3f;
            header[46] = header[47];
            header[47] = 0;
            header[48] = 0;
        }
        let fastest = envelope_rate(rate, ENVELOPE_TIMES[63]);
        for i in 0..6 {
            (sample.targets[i], sample.rates[i]) = if modes & ENVELOPE == 0 {
                (4_194_303, fastest)
            } else {
                let time = ENVELOPE_TIMES[usize::from(header[37 + i])];
                let change = match time {
                    0.0 => 0,
                    time => envelope_rate(rate, time),
                };
                let change = if change == 0 { fastest } else { change };
                (16448 * i32::from(header[43 + i]), change)
            };
        }
        sample.targets[6] = 0;
        sample.rates[6] = fastest;

        let mut shape = Shape {
            length,
            loop_start,
            loop_end,
            fraction,
        };
        sample.data = convert(file, start, modes, &mut shape, units)?;
        start += length as usize;
        let fraction = u32::from(shape.fraction);
        sample.loop_start = shape.loop_start.wrapping_shl(10) | (((fraction & 0x0f) << 10) / 16);
        sample.loop_end = shape.loop_end.wrapping_shl(10) | (((fraction & 0xf0) << 6) / 16);
        sample.loop_size = sample.loop_end.wrapping_sub(sample.loop_start);
        sample.data_length = shape.length.wrapping_shl(10);
        samples.push(sample);
    }
    (!samples.is_empty()).then_some(samples)
}

/// Lengths of a sample, first in bytes, after `convert` in values
struct Shape {
    length: u32,
    loop_start: u32,
    loop_end: u32,
    fraction: u8,
}

/// The 16 `convert_*` functions: the data as signed 16 bit, forwards, without ping-pong loop.
/// Their mistakes are kept. Where they write outside of their memory nothing is written, and
/// where they would read on until the program crashes there is no sample.
fn convert(
    file: &[u8],
    start: usize,
    modes: u8,
    shape: &mut Shape,
    units: &mut usize,
) -> Option<Vec<i16>> {
    let wide = modes & WIDE != 0;
    let flip = if modes & UNSIGNED != 0 { 0x80 } else { 0 };
    let step = if wide { 2 } else { 1 };
    let (length, loop_start, loop_end) = (
        shape.length as i64,
        shape.loop_start as i64,
        shape.loop_end as i64,
    );
    let pingpong = modes & PINGPONG != 0;
    let backwards = modes & REVERSE != 0;
    let turned = if pingpong {
        2 * (loop_end - loop_start)
    } else {
        0
    };
    let count = ((length + turned) / step + 2) as usize;
    *units = units.checked_sub(count)?;

    let byte = |at: i64| {
        let at = usize::try_from(start as i64 + at).ok();
        at.and_then(|at| file.get(at)).copied().unwrap_or(0)
    };
    // A value that begins at `at`, the low byte first
    let forward = |at: i64| {
        if wide {
            i16::from_le_bytes([byte(at), byte(at + 1) ^ flip])
        } else {
            i16::from_le_bytes([0, byte(at) ^ flip])
        }
    };
    // A value that ends at `at`, the high byte first
    let backward = |at: i64| {
        if wide {
            i16::from_le_bytes([byte(at - 1), byte(at) ^ flip])
        } else {
            forward(at)
        }
    };
    let mut data = vec![0i16; count];
    let mut put = |at: i64, value: i16| {
        if let Some(slot) = usize::try_from(at).ok().and_then(|at| data.get_mut(at)) {
            *slot = value;
        }
    };

    if !pingpong {
        let values = (length + step - 1) / step;
        for i in 0..values {
            let at = if backwards { length / step - 1 - i } else { i };
            put(at, forward(i * step));
        }
        if backwards {
            shape.loop_end = (length - loop_start) as u32;
            shape.loop_start = (length - loop_end) as u32;
            shape.fraction = shape.fraction.rotate_left(4);
        }
    } else {
        let possible = match (backwards, wide) {
            (false, false) => loop_end >= loop_start + 2,
            (false, true) => true,
            (true, false) => {
                loop_end <= length - 2 && loop_end >= loop_start + 2 && loop_start >= 1
            }
            (true, true) => loop_end <= length - 3 && loop_start <= length - 7 && length >= 10,
        };
        if !possible {
            return None;
        }
        let direction = if backwards { -step } else { step };
        let value = |at: i64| if backwards { backward(at) } else { forward(at) };
        let mut read = if backwards { length - 1 } else { 0 };
        let mut next = || {
            let at = read;
            read += direction;
            (value(at), read)
        };
        // Where the first part and the loop end, in the direction of reading
        let (first_end, loop_stop) = if backwards {
            (loop_end, loop_start)
        } else {
            (loop_start, loop_end)
        };
        let goes_on = |read: i64, end: i64| match (backwards, wide) {
            (false, _) => read < end,
            (true, false) => read != end,
            // The original compares the wrong way round, so this is one value
            (true, true) => false,
        };
        let mirror = turned / step;
        let mut write = 0;
        let begin = if backwards { length - 1 } else { 0 };
        if wide || goes_on(begin, first_end) {
            loop {
                let (word, read) = next();
                put(write, word);
                write += 1;
                if !goes_on(read, first_end) {
                    break;
                }
            }
        }
        let (word, _) = next();
        put(write, word);
        let mut falling = write + mirror;
        put(falling, word);
        falling -= 1;
        write += 1;
        let mut rising = write + mirror;
        loop {
            let (word, read) = next();
            put(write, word);
            put(falling, word);
            put(rising, word);
            (write, falling, rising) = (write + 1, falling - 1, rising + 1);
            if !goes_on(read, loop_stop) {
                break;
            }
        }
        let (word, mut read) = next();
        put(write, word);
        put(rising, word);
        rising += 1;
        // The signed 8 bit kind leaves a gap after each value of this part
        let gap = if backwards && !wide && flip == 0 {
            2
        } else {
            1
        };
        let tail_goes_on = |read: i64| match (backwards, wide) {
            (false, _) => read < length,
            (true, false) => read != -1,
            (true, true) => false,
        };
        let has_tail = match (backwards, wide) {
            (false, false) => read < length,
            (false, true) => read != length,
            (true, _) => true,
        };
        if has_tail {
            loop {
                let (word, after) = next();
                put(rising, word);
                rising += gap;
                read = after;
                if !tail_goes_on(read) {
                    break;
                }
            }
        }
        shape.loop_start = (loop_start + turned / 2) as u32;
        shape.loop_end = (loop_end + turned) as u32;
        shape.length = (length + turned) as u32;
    }
    // For 16 bit ping-pong loops played backwards the original leaves the positions in bytes:
    // it then reads past the data, which is silence here
    if wide && !(pingpong && backwards) {
        shape.length >>= 1;
        shape.loop_start >>= 1;
        shape.loop_end >>= 1;
    }
    Some(data)
}

/// The rest of `_WM_load_sample`: what the instrument line changes. `patch` is its number.
pub fn adjust(samples: &mut [Sample], patch: u16, definition: &PatchDef, rate: u16) {
    for sample in samples {
        // Drums play once, unless the line says otherwise
        if patch & 0x80 != 0 {
            if definition.keep & LOOP == 0 {
                sample.modes &= !LOOP;
            }
            if definition.keep & ENVELOPE == 0 {
                sample.modes &= !ENVELOPE;
            }
        }
        // Timpani
        if patch == 47 && sample.modes & LOOP == 0 {
            for i in 3..6 {
                sample.targets[i] = sample.targets[2];
                sample.rates[i] = sample.rates[2];
            }
        }
        sample.modes &= !(definition.remove & (SUSTAIN | CLAMPED));
        sample.modes |= definition.keep & ENVELOPE;
        for i in 0..6 {
            if sample.modes & ENVELOPE == 0 {
                sample.targets[i] = 4_194_303;
                sample.rates[i] = envelope_rate(rate, ENVELOPE_TIMES[63]);
                continue;
            }
            if let Some(level) = definition.levels[i] {
                sample.targets[i] = 16448 * (255.0 * level) as i32;
            }
            if let Some(time) = definition.times[i] {
                sample.rates[i] = envelope_rate(rate, time / 1000.0);
            }
        }
    }
}
