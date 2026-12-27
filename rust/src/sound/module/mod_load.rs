//! `src/loaders/mod_load.c`: Protracker and Fasttracker MOD files.

use super::format::{Event, PeriodType, ReadEvent, SAMPLE_LOOP, Song, SubInstrument, quirk};
use super::hio::{Input, be16};
use super::period;
use super::sample::{self, Budget, Source, Stored};

/// The four letters at byte 1080 that name a format of 1 to 32 channels
pub fn is_magic(magic: &[u8]) -> bool {
    channels(magic).is_some_and(|channels| channels > 0 && channels <= 32)
}

fn channels(magic: &[u8]) -> Option<usize> {
    let digit = |b: u8| b.is_ascii_digit().then(|| usize::from(b - b'0'));
    match *magic {
        [b'M', b'.', b'K', b'.'] => Some(4),
        [a, b, b'C', b'H'] => Some(digit(a)? * 10 + digit(b)?),
        [a, b'C', b'H', b'N'] => digit(a),
        _ => None,
    }
}

pub fn load(song: &mut Song, file: &mut Input, budget: &mut Budget) -> Option<()> {
    song.quirk |= quirk::PROTRACK;
    song.period_type = PeriodType::ModRange;

    let mut header = [0; 1084];
    if file.read(&mut header) < header.len() {
        return None;
    }
    song.chn = channels(&header[1080..])?;
    song.len = i32::from(header[950]);
    song.xxo[..128].copy_from_slice(&header[952..1080]);
    let restart = header[951];
    if restart < 0x7f && restart != 0x78 && i32::from(restart) < song.len {
        song.rst = i32::from(restart);
    }
    let highest = header[952..1080]
        .iter()
        .take_while(|&&order| order <= 0x7f)
        .max();
    let pat = i32::from(highest.copied().unwrap_or(0)) + 1;

    song.init_instruments(31, 31)?;
    for i in 0..31 {
        let at = 20 + i * 30;
        let sample = &mut song.samples[i];
        sample.len = 2 * i32::from(be16(&header, at + 22));
        sample.lps = 2 * i32::from(be16(&header, at + 26));
        let loop_size = i32::from(be16(&header, at + 28));
        sample.lpe = (sample.lps + 2 * loop_size).min(sample.len);
        sample.flg = if loop_size > 1 && sample.lpe >= 4 {
            SAMPLE_LOOP
        } else {
            0
        };
        let instrument = &mut song.instruments[i];
        instrument.nsm = i32::from(sample.len > 0);
        instrument.sub = vec![SubInstrument {
            fin: i32::from((header[at + 24] << 4) as i8),
            // A signed byte in the original: more than 127 sets no volume
            vol: i32::from(header[at + 25] as i8),
            pan: -1,
            sid: i as i32,
            ..Default::default()
        }];
    }
    if song.chn >= 64 {
        return None;
    }

    song.init_patterns(pat, song.chn as i32 * pat)?;
    let mut bytes = vec![0; 64 * 4 * song.chn];
    for i in 0..pat {
        song.alloc_pattern_tracks(i, 64)?;
        if file.read(&mut bytes) < bytes.len() {
            return None;
        }
        for (at, event) in bytes.chunks_exact(4).enumerate() {
            let (row, channel) = (at / song.chn, at % song.chn);
            *song.event_mut(i, channel, row as i32)? = decode_protracker_event(event);
        }
    }

    for sample in &mut song.samples {
        if sample.len != 0 {
            sample::load(Source::File(file), Stored::default(), sample, budget)?;
        }
    }

    if song.chn > 4 {
        song.quirk &= !quirk::PROTRACK;
        song.read_event = ReadEvent::Ft2;
        song.period_type = PeriodType::Amiga;
    }
    Some(())
}

/// `libxmp_decode_protracker_event` with `libxmp_disable_continue_fx`
fn decode_protracker_event(bytes: &[u8]) -> Event {
    let fxt = bytes[2] & 0x0f;
    let mut event = Event {
        note: period::period_to_note((i32::from(bytes[0] & 0x0f) << 8) + i32::from(bytes[1])) as u8,
        ins: (bytes[0] & 0xf0) | (bytes[2] >> 4),
        ..Default::default()
    };
    if fxt != 0x08 {
        event.fxt = fxt;
        event.fxp = bytes[3];
    }
    if event.fxp == 0 {
        match event.fxt {
            0x05 => event.fxt = 0x03,
            0x06 => event.fxt = 0x04,
            0x01 | 0x02 | 0x0a => event.fxt = 0,
            _ => {}
        }
    } else if event.fxt == 0x0e && (event.fxp == 0xa0 || event.fxp == 0xb0) {
        event.fxt = 0;
        event.fxp = 0;
    }
    event
}
