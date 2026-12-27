//! Small modules of the four formats made here, with the samples that libxmp-lite 4.7.4 makes
//! of them when it is called as `decoder_xmp.cpp` does.

use std::io::Cursor;

use super::*;

/// A square wave and then a falling one
fn wave(len: usize) -> impl Iterator<Item = i8> {
    (0..len).map(move |i| {
        if i < len / 2 {
            90
        } else {
            (60 - i as i32 % 120) as i8
        }
    })
}

fn text(out: &mut Vec<u8>, value: &[u8], len: usize) {
    out.extend_from_slice(value);
    out.resize(out.len() + len - value.len(), 0);
}

fn words(out: &mut Vec<u8>, values: &[u16]) {
    out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
}

fn longs(out: &mut Vec<u8>, values: &[u32]) {
    out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
}

/// Effects of Protracker, one in each row of the first channel
const MOD_EFFECTS: [(u8, u8); 14] = [
    (0x0, 0x37),
    (0x1, 0x04),
    (0x2, 0x06),
    (0x3, 0x10),
    (0x4, 0x48),
    (0x5, 0x02),
    (0x6, 0x20),
    (0x7, 0x66),
    (0xa, 0x04),
    (0x9, 0x01),
    (0xe, 0x93),
    (0xe, 0x61),
    (0xc, 0x20),
    (0xf, 0x04),
];

fn mod_file() -> Vec<u8> {
    let mut out = Vec::new();
    text(&mut out, b"test", 20);
    for i in 0..31 {
        text(&mut out, b"", 22);
        // Length, finetune, volume, loop start and length in words
        let (len, finetune, volume, start, size) = match i {
            0 => (400u16, 0, 64, 100u16, 200u16),
            1 => (300, 3, 48, 0, 1),
            _ => (0, 0, 0, 0, 1),
        };
        out.extend(len.to_be_bytes());
        out.extend([finetune, volume]);
        out.extend(start.to_be_bytes());
        out.extend(size.to_be_bytes());
    }
    out.extend([1, 127]);
    out.resize(out.len() + 128, 0);
    out.extend(b"M.K.");
    for row in 0..64 {
        for channel in 0..4 {
            let (effect, param) = match channel {
                0 => MOD_EFFECTS[row / 2 % MOD_EFFECTS.len()],
                3 if row == 40 => (0xd, 0),
                _ => (0, 0),
            };
            let (period, ins): (u16, u8) = if row % 4 == 0 && channel < 3 {
                ([428, 339, 285][channel], 1 + (row % 8 / 4) as u8)
            } else {
                (0, 0)
            };
            out.extend([
                (ins & 0xf0) | (period >> 8) as u8,
                period as u8,
                (ins << 4) | effect,
                param,
            ]);
        }
    }
    out.extend(wave(800).map(|v| v as u8));
    out.extend(wave(600).map(|v| v as u8));
    out
}

fn xm_file() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(b"Extended Module: ");
    text(&mut out, b"test", 20);
    out.push(0x1a);
    text(&mut out, b"FastTracker v2.00", 20);
    words(&mut out, &[0x104]);
    longs(&mut out, &[276]);
    // Orders, restart, channels, patterns, instruments, linear periods, speed and tempo
    words(&mut out, &[1, 0, 2, 1, 1, 1, 5, 130]);
    out.resize(out.len() + 256, 0);

    let mut pattern = Vec::new();
    for row in 0..32 {
        for channel in 0..2 {
            let event = match (row, channel) {
                (0, 0) => [49, 1, 0x30, 0, 0],
                (4, 0) => [0, 0, 0, 4, 0x47],
                (8, 1) => [56, 1, 0, 8, 0x20],
                (12, 0) => [61, 0, 0xf5, 3, 8],
                (16, 1) => [0, 0, 0xc8, 0x19, 0x20],
                (20, 0) => [97, 0, 0, 0, 0],
                (24, 1) => [44, 1, 0x68, 0x1b, 0x32],
                _ => [0; 5],
            };
            pattern.extend(event);
        }
    }
    longs(&mut out, &[9]);
    out.push(0);
    words(&mut out, &[32, pattern.len() as u16]);
    out.extend(pattern);

    longs(&mut out, &[263]);
    text(&mut out, b"", 22);
    out.push(0);
    words(&mut out, &[1]);
    longs(&mut out, &[40]);
    out.resize(out.len() + 96, 0);
    for points in [
        [0u16, 16, 4, 64, 10, 32, 40, 0],
        [0, 0, 8, 64, 16, 32, 32, 32],
    ] {
        words(&mut out, &points);
        out.resize(out.len() + 32, 0);
    }
    // Points, sustain and loops of the two envelopes, their kinds, the vibrato and the fadeout
    out.extend([4, 4, 2, 0, 0, 0, 0, 3, 3, 5, 0, 8, 6, 20]);
    words(&mut out, &[1024]);
    out.resize(out.len() + 22, 0);
    // A sample of 16 bits that goes back and forth
    longs(&mut out, &[1200, 200, 800]);
    out.extend([60, 5, 0x12, 128, 2, 0]);
    text(&mut out, b"", 22);
    let mut last = 0;
    for value in wave(600).map(|v| i16::from(v) * 256) {
        words(&mut out, &[value.wrapping_sub(last) as u16]);
        last = value;
    }
    out
}

fn s3m_file() -> Vec<u8> {
    let mut out = Vec::new();
    text(&mut out, b"test", 28);
    out.extend([0x1a, 16, 0, 0]);
    // Orders, instruments, patterns, flags, version of the tracker, unsigned samples
    words(&mut out, &[2, 1, 1, 0, 0x1320, 2]);
    out.extend(b"SCRM");
    out.extend([64, 4, 125, 0xb0, 0, 0]);
    out.resize(64, 0);
    out.extend([0, 8]);
    out.resize(96, 255);
    out.extend([0, 255]);
    // Where the instrument and the pattern are, in steps of 16 bytes
    words(&mut out, &[7, 12]);
    out.resize(112, 0);

    out.push(1);
    out.resize(112 + 13, 0);
    out.push(0);
    words(&mut out, &[17]);
    longs(&mut out, &[512, 64, 448]);
    out.extend([50, 0, 0, 1]);
    longs(&mut out, &[8363]);
    out.resize(112 + 76, 0);
    out.extend(b"SCRS");

    out.resize(192, 0);
    let mut pattern = Vec::new();
    let effects = [
        (4, 0x02),
        (5, 0x10),
        (6, 0x08),
        (8, 0x46),
        (10, 0x37),
        (17, 0x23),
    ];
    for row in 0..64 {
        if row % 8 == 0 {
            // Note, instrument and volume
            pattern.extend([0x60, 0x40 + (row / 8) as u8, 1, 40]);
        }
        if let Some(&(effect, param)) = effects.get(row / 4) {
            pattern.extend([0x80, effect, param]);
        }
        if row == 30 {
            pattern.extend([0x21, 0x52, 1]);
        }
        pattern.push(0);
    }
    words(&mut out, &[pattern.len() as u16 + 2]);
    out.extend(pattern);

    out.resize(17 * 16, 0);
    out.extend(wave(512).map(|v| (v as u8) ^ 0x80));
    out
}

fn it_file() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(b"IMPM");
    text(&mut out, b"test", 26);
    words(&mut out, &[0x1004]);
    // Orders, instruments, samples, patterns, versions, flags, special
    words(&mut out, &[2, 1, 1, 1, 0x214, 0x214, 0x0d, 0]);
    out.extend([128, 48, 6, 125, 128, 0]);
    out.resize(64, 0);
    out.resize(128, 32);
    out.resize(192, 64);
    out.extend([0, 255]);
    let instrument = 192 + 2 + 12;
    let sample = instrument + 554;
    let pattern = sample + 80;
    longs(&mut out, &[instrument, sample, pattern]);

    out.extend(b"IMPI");
    out.resize(instrument as usize + 17, 0);
    // The new note action fades; no check for duplicates
    out.extend([3, 0, 0]);
    words(&mut out, &[32]);
    out.extend([0, 60, 128, 32 | 128, 0, 0]);
    out.resize(instrument as usize + 58, 0);
    // A filter with a high resonance
    out.extend([0x80 | 60, 0x80 | 100]);
    out.resize(instrument as usize + 64, 0);
    for key in 0..120 {
        out.extend([key, 1]);
    }
    for _ in 0..3 {
        out.resize(out.len() + 82, 0);
    }
    out.resize(sample as usize, 0);

    let mut rows = Vec::new();
    for row in 0..48u8 {
        if row % 6 == 0 {
            rows.extend([0x81, 0x03, 48 + row / 3, 1]);
        }
        match row {
            // S77 to S7C switch envelopes, Zxx sets the filter, then a slide of the tempo
            8 => rows.extend([0x81, 0x08, 19, 0x74]),
            16 => rows.extend([0x81, 0x08, 26, 0x50]),
            24 => rows.extend([0x81, 0x08, 20, 0x12]),
            32 => rows.extend([0x82, 0x09, 60, 8, 0x48]),
            40 => rows.extend([0x81, 0x01, 254]),
            _ => {}
        }
        rows.push(0);
    }
    let body = pattern + 8 + rows.len() as u32;

    out.extend(b"IMPS");
    out.resize(sample as usize + 17, 0);
    // Volumes, then a compressed sample of 16 bits with a loop
    out.extend([64, 0x01 | 0x02 | 0x08 | 0x10, 48]);
    out.resize(sample as usize + 46, 0);
    out.extend([1, 0]);
    longs(&mut out, &[2000, 100, 1900, 16000, 0, 0, body]);
    out.resize(pattern as usize, 0);

    words(&mut out, &[rows.len() as u16, 48]);
    longs(&mut out, &[0]);
    out.extend(rows);

    // A block of compressed bits; any bits are samples
    words(&mut out, &[4200]);
    out.extend((0..4200u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
    out
}

fn open(data: &[u8]) -> Option<Module> {
    let mut module = Module::open(Stream::Memory(Cursor::new(data.to_vec())))?;
    module.seed(1234);
    Some(module)
}

/// All samples of the song, played once, as their number and their FNV-1a hash
fn play(module: &mut Module) -> (usize, u64) {
    let (mut count, mut hash) = (0, 0xcbf2_9ce4_8422_2325u64);
    let mut samples = [0; 1000];
    while !module.is_finished() && count < 4_000_000 {
        let read = module.read(&mut samples).unwrap();
        count += read;
        for byte in samples[..read].iter().flat_map(|s| s.to_le_bytes()) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }
    (count, hash)
}

fn files() -> [(&'static str, Vec<u8>); 4] {
    [
        ("mod", mod_file()),
        ("xm", xm_file()),
        ("s3m", s3m_file()),
        ("it", it_file()),
    ]
}

#[test]
fn samples_are_those_of_the_library() {
    let expected = EXPECTED;
    for ((name, data), expected) in files().into_iter().zip(expected) {
        let mut module = open(&data).unwrap_or_else(|| panic!("{name} does not load"));
        assert_eq!(play(&mut module), expected, "{name}");
        // The same again from the start
        module.rewind();
        assert!(!module.is_finished());
        assert!(play(&mut module).0 > 0, "{name}");
    }
}

#[test]
fn a_loop_goes_on_and_is_counted() {
    let mut module = open(&mod_file()).unwrap();
    let (once, _) = play(&mut open(&mod_file()).unwrap());
    module.set_looping(true);
    let mut samples = vec![0; once * 2 + 8];
    assert_eq!(module.read(&mut samples).unwrap(), samples.len());
    // A pass after the first can be shorter
    assert!(module.loop_count().unwrap() >= 2);
    assert!(!module.is_finished());
    assert!(module.ticks() > 0);
}

#[test]
fn only_modules_are_recognized() {
    for (name, data) in files() {
        assert!(
            is_module(&mut Stream::Memory(Cursor::new(data))),
            "{name} is refused"
        );
    }
    for data in [&b""[..], b"ID3\x04\0\0\0\0\0\0", &[0; 4000], &[0xff; 4000]] {
        let mut stream = Stream::Memory(Cursor::new(data.to_vec()));
        assert!(!is_module(&mut stream));
        assert!(open(data).is_none());
    }
}

#[test]
fn damaged_files_end() {
    let mut samples = [0; 4096];
    for (_, data) in files() {
        let mut random = Rng::from_seed(7);
        for round in 0..300 {
            let mut data = data.clone();
            if round % 3 == 0 {
                data.truncate(random.random(data.len() as u32 + 1) as usize);
            }
            for _ in 0..1 + round % 8 {
                let end = data
                    .len()
                    .min(if round % 2 == 0 { 700 } else { usize::MAX });
                if end > 0 {
                    let at = random.random(end as u32) as usize;
                    data[at] = random.random(256) as u8;
                }
            }
            let _ = is_module(&mut Stream::Memory(Cursor::new(data.clone())));
            let Some(mut module) = open(&data) else {
                continue;
            };
            for _ in 0..20 {
                module.read(&mut samples).unwrap();
            }
        }
    }
}

/// From the library, for the four files above
const EXPECTED: [(usize, u64); 4] = [
    (740_880, 0xb2a8_1458_d3b7_729d),
    (271_360, 0x80bb_ec16_017d_dd1d),
    (451_584, 0xae7d_47a0_6ad3_50d6),
    (489_410, 0x1f4a_3741_1ec3_d309),
];
