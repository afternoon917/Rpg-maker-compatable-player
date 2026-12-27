//! `src/loaders/xm_load.c`: Fast Tracker II XM files.

use super::effects::fx;
use super::format::{
    ENVELOPE_ON, Envelope, Event, KEY_OFF, MAX_SAMPLE_SIZE, PeriodType, ReadEvent, SAMPLE_16BIT,
    SAMPLE_LOOP, SAMPLE_LOOP_BIDIR, SAMPLE_STEREO, Song, SubInstrument, quirk,
};
use super::hio::{Input, byte, le16, le32};
use super::sample::{self, Budget, Source, Stored};

const INSTRUMENT_HEADER: u32 = 29;
const INSTRUMENT_BODY: u32 = 212;
const DELTA: Stored = Stored {
    delta: true,
    unsigned: false,
};

pub fn load(song: &mut Song, file: &mut Input, budget: &mut Budget) -> Option<()> {
    let mut header = [0; 80];
    if !file.read_all(&mut header) {
        return None;
    }
    let version = le16(&header, 58);
    let headersz = le32(&header, 60);
    let songlen = le16(&header, 64);
    let restart = le16(&header, 66);
    let channels = le16(&header, 68);
    let patterns = le16(&header, 70);
    let instruments = le16(&header, 72);
    let flags = le16(&header, 74);
    let tempo = le16(&header, 76);
    let bpm = le16(&header, 78);
    if songlen > 256 || patterns > 256 || instruments > 255 || channels > 64 {
        return None;
    }
    if (tempo >= 32 || !(32..=1000).contains(&bpm)) && header[38..44] != *b"MED2XM" {
        return None;
    }
    let order_len = headersz.wrapping_sub(0x14) as i32;
    if !(0..=256).contains(&order_len) {
        return None;
    }
    let mut order = [0; 256];
    if !file.read_all(&mut order[..order_len as usize]) {
        return None;
    }

    song.len = i32::from(songlen);
    song.chn = usize::from(channels);
    song.rst = i32::from(if restart >= songlen { 0 } else { restart });
    song.spd = i32::from(tempo);
    song.bpm = i32::from(bpm);
    song.c4rate = 8363;
    song.period_type = if flags & 1 != 0 {
        PeriodType::Linear
    } else {
        PeriodType::Amiga
    };
    let len = usize::from(songlen);
    song.xxo[..len].copy_from_slice(&order[..len]);
    if is_ft2(&header[38..58]) {
        song.quirk |= quirk::FT2BUGS;
    }

    file.seek(i64::from(headersz) + 60);

    let (pat, ins) = (i32::from(patterns), i32::from(instruments));
    if version <= 0x103 {
        load_instruments(song, ins, version, file, budget)?;
        load_patterns(song, pat, version, file)?;
        // These versions store all samples after the patterns
        for i in 0..song.instruments.len() {
            for j in 0..song.instruments[i].sub.len() {
                let sid = song.instruments[i].sub[j].sid as usize;
                if let Some(sample) = song.samples.get_mut(sid) {
                    sample::load(Source::File(file), DELTA, sample, budget)?;
                }
            }
        }
    } else {
        load_patterns(song, pat, version, file)?;
        load_instruments(song, ins, version, file, budget)?;
    }

    for channel in song.xxc.iter_mut().take(song.chn) {
        channel.pan = 0x80;
    }
    song.quirk |= quirk::FT2ENV;
    song.read_event = ReadEvent::Ft2;
    Some(())
}

/// Whether the name of the tracker asks for the bugs of Fast Tracker 2
fn is_ft2(tracker: &[u8]) -> bool {
    let end = tracker
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(tracker.len());
    let mut name = [b' '; 20];
    name[..end].copy_from_slice(&tracker[..end]);
    // Spaces at the end do not count
    let len = name.iter().rposition(|&b| b != b' ').map_or(0, |at| at + 1);
    let name = &name[..len];
    name.starts_with(b"FastTracker v2.00")
        || name.starts_with(b"Fasttracker II clone")
        || name.starts_with(b"OpenMPT ")
}

fn load_patterns(song: &mut Song, pat: i32, version: u16, file: &mut Input) -> Option<()> {
    let tracks = song.chn as i32 * pat + 1;
    song.init_patterns(pat + 1, tracks)?;
    let mut bytes = vec![0; 65536];
    for number in 0..pat {
        load_pattern(song, number, version, &mut bytes, file)?;
    }
    // One more pattern, empty, with one track for all channels
    let track = pat as usize * song.chn;
    song.alloc_pattern(pat, 64)?;
    song.alloc_track(track, 64)?;
    song.patterns
        .get_mut(pat as usize)?
        .as_mut()?
        .index
        .fill(track);
    Some(())
}

/// `load_xm_pattern`
fn load_pattern(
    song: &mut Song,
    number: i32,
    version: u16,
    bytes: &mut [u8],
    file: &mut Input,
) -> Option<()> {
    let headsize: u32 = if version > 0x102 { 9 } else { 8 };
    let length = file.read32l();
    let _packing = file.read8();
    let rows = if version > 0x102 {
        i32::from(file.read16l())
    } else {
        i32::from(file.read8()) + 1
    };
    if rows > 256 {
        return None;
    }
    let datasize = usize::from(file.read16l());
    file.skip(i64::from(length.wrapping_sub(headsize)));
    if file.take_error() {
        return None;
    }
    let rows = if rows == 0 { 256 } else { rows };
    song.alloc_pattern_tracks(number, rows)?;
    if datasize == 0 {
        return Some(());
    }
    let data = &mut bytes[..datasize];
    let read = file.read(data);
    data[read..].fill(0);

    let mut at = 0;
    for row in 0..rows {
        for channel in 0..song.chn {
            // Some files have patterns that are cut off cleanly
            if at == datasize {
                return Some(());
            }
            let mut next = || {
                let byte = data.get(at).copied()?;
                at += 1;
                Some(byte)
            };
            let event = song.event_mut(number, channel, row)?;
            let first = next()?;
            if first & 0x80 != 0 {
                let fields = [
                    &mut event.note,
                    &mut event.ins,
                    &mut event.vol,
                    &mut event.fxt,
                    &mut event.fxp,
                ];
                for (bit, field) in fields.into_iter().enumerate() {
                    if first & (1 << bit) != 0 {
                        *field = next()?;
                    }
                }
            } else {
                event.note = first;
                event.ins = next()?;
                event.vol = next()?;
                event.fxt = next()?;
                event.fxp = next()?;
            }
            translate(event);
        }
    }
    Some(())
}

/// From what the file has to the effects of the player
fn translate(event: &mut Event) {
    if matches!(event.fxt, 18 | 19 | 22 | 23 | 24 | 26 | 28 | 30 | 31 | 32) || event.fxt > 34 {
        event.fxt = 0;
    }
    if event.note == 0x61 {
        event.note = KEY_OFF;
    } else if event.note > 0 {
        event.note = event.note.wrapping_add(12);
    }
    if event.fxt == fx::EXTENDED {
        // `EX_FINETUNE`
        if event.fxp >> 4 == 5 {
            event.fxp = 0x50 | (event.fxp.wrapping_sub(8) & 0x0f);
        }
        if event.fxp == 0x43 || event.fxp == 0x73 {
            event.fxp -= 1;
        }
    }
    // Hacks of ModPlug Tracker
    if event.fxt == fx::XF_PORTA && event.fxp >> 4 == 9 {
        match event.fxp & 0x0f {
            low @ (0 | 1) => {
                event.fxt = fx::SURROUND;
                event.fxp = low;
            }
            low @ (0xe | 0xf) => {
                event.fxt = fx::REVERSE;
                event.fxp = low - 0xe;
            }
            _ => {}
        }
    }

    // The volume column
    let vol = event.vol;
    if vol == 0 {
        return;
    }
    if (0x10..=0x50).contains(&vol) {
        event.vol = vol - 0x0f;
        return;
    }
    let low = vol & 0x0f;
    let column = match vol >> 4 {
        0x6 => Some((fx::VOLSLIDE_2, low)),
        0x7 => Some((fx::VOLSLIDE_2, low << 4)),
        0x8 => Some((fx::EXTENDED, 0xb0 | low)),
        0x9 => Some((fx::EXTENDED, 0xa0 | low)),
        0xa => Some((fx::VIBRATO, low << 4)),
        0xb => Some((fx::VIBRATO, low)),
        0xc => Some((fx::SETPAN, low << 4)),
        0xd => Some((fx::PANSL_NOMEM, low << 4)),
        0xe => Some((fx::PANSL_NOMEM, low)),
        0xf => Some((fx::TONEPORTA, low << 4)),
        _ => None,
    };
    if let Some((f2t, f2p)) = column {
        event.f2t = f2t;
        event.f2p = f2p;
    }
    event.vol = 0;
}

/// What an instrument says about all its samples
#[derive(Default)]
struct Vibrato {
    wave: u8,
    sweep: u8,
    depth: u8,
    rate: u8,
}

fn load_instruments(
    song: &mut Song,
    instruments: i32,
    version: u16,
    file: &mut Input,
    budget: &mut Budget,
) -> Option<()> {
    // The number of samples is not known before the end
    song.init_instruments(instruments, 1024)?;
    let mut sample_num = 0usize;
    let mut bytes = [0; 208];
    for i in 0..song.instruments.len() {
        let instr_pos = file.tell();
        if !file.read_all(&mut bytes[..33]) {
            break;
        }
        let size = le32(&bytes, 0);
        let samples = le16(&bytes, 27);
        let sample_header = le32(&bytes, 29);
        if (size as i32) < INSTRUMENT_HEADER as i32 {
            return None;
        }
        if samples > 32 || (samples > 0 && sample_header > 0x100) {
            return None;
        }
        song.instruments[i].nsm = i32::from(samples);
        if samples == 0 {
            file.skip(i64::from(size as i32) - 33);
            continue;
        }
        song.instruments[i].sub = vec![SubInstrument::default(); usize::from(samples)];

        let mut vibrato = Vibrato::default();
        if size < INSTRUMENT_HEADER + INSTRUMENT_BODY {
            file.skip(i64::from(size.wrapping_sub(33)));
        } else {
            if !file.read_all(&mut bytes) {
                return None;
            }
            file.skip(i64::from(size as i32) - i64::from(INSTRUMENT_HEADER + INSTRUMENT_BODY));
            let instrument = &mut song.instruments[i];
            vibrato = Vibrato {
                wave: bytes[202],
                sweep: bytes[203],
                depth: bytes[204],
                rate: bytes[205],
            };
            instrument.rls = i32::from(le16(&bytes, 206)) << 1;
            instrument.aei = envelope(&bytes, 96, 192, 194, 200);
            instrument.pei = envelope(&bytes, 144, 193, 197, 201);
            for j in 12..108 {
                let mut ins = byte(&bytes, j - 12);
                if i32::from(ins) >= instrument.nsm {
                    ins = 0xff;
                }
                instrument.map[j].ins = ins;
            }
        }

        // The headers of the samples
        let mut lengths = [0u32; 32];
        for (j, kept_length) in lengths.iter_mut().enumerate().take(usize::from(samples)) {
            if sample_num >= song.samples.len() {
                song.resize_samples(song.samples.len() * 3 / 2);
            }
            let mut head = [0; 40];
            if !file.read_all(&mut head) {
                return None;
            }
            let length = le32(&head, 0);
            if length > MAX_SAMPLE_SIZE as u32 {
                return None;
            }
            *kept_length = length;
            let loop_start = le32(&head, 4);
            let loop_length = le32(&head, 8);
            let kind = head[14];
            *song.instruments[i].sub.get_mut(j)? = SubInstrument {
                vol: i32::from(head[12]),
                fin: i32::from(head[13] as i8),
                pan: i32::from(head[15]),
                xpo: i32::from(head[16] as i8),
                vwf: i32::from(vibrato.wave),
                vde: i32::from(vibrato.depth) << 2,
                vra: i32::from(vibrato.rate),
                vsw: i32::from(vibrato.sweep),
                sid: sample_num as i32,
                ..Default::default()
            };
            let sample = song.samples.get_mut(sample_num)?;
            sample.len = length as i32;
            sample.lps = loop_start as i32;
            sample.lpe = loop_start.wrapping_add(loop_length) as i32;
            sample.flg = 0;
            for (bit, flag) in [(0x10, SAMPLE_16BIT), (0x20, SAMPLE_STEREO)] {
                if kind & bit != 0 {
                    sample.flg |= flag;
                    sample.len >>= 1;
                    sample.lps >>= 1;
                    sample.lpe >>= 1;
                }
            }
            if kind & 1 != 0 {
                sample.flg |= SAMPLE_LOOP;
            }
            if kind & 2 != 0 {
                sample.flg |= SAMPLE_LOOP | SAMPLE_LOOP_BIDIR;
            }
            sample_num += 1;
        }

        let mut total = 0i64;
        if version > 0x103 {
            for (j, &length) in lengths.iter().enumerate().take(usize::from(samples)) {
                let sid = song.instruments[i].sub[j].sid as usize;
                sample::load(
                    Source::File(file),
                    DELTA,
                    song.samples.get_mut(sid)?,
                    budget,
                )?;
                total += i64::from(length);
            }
        }
        // A 16 bit sample can have an odd number of bytes
        file.seek(instr_pos + i64::from(size) + 40 * i64::from(samples) + total);
    }
    song.resize_samples(sample_num);
    Some(())
}

/// An envelope from the body of an instrument
fn envelope(bytes: &[u8], points: usize, npt: usize, sus: usize, flg: usize) -> Envelope {
    // The loop follows the sustain point
    let mut envelope = Envelope {
        npt: i32::from(byte(bytes, npt)),
        sus: i32::from(byte(bytes, sus)),
        lps: i32::from(byte(bytes, sus + 1)),
        lpe: i32::from(byte(bytes, sus + 2)),
        flg: i32::from(byte(bytes, flg)),
        ..Envelope::empty()
    };
    if envelope.npt <= 0 || envelope.npt > 12 {
        envelope.flg &= !ENVELOPE_ON;
    } else {
        for k in 0..envelope.npt as usize * 2 {
            envelope.data[k] = le16(bytes, points + k * 2) as i16;
        }
    }
    envelope
}
