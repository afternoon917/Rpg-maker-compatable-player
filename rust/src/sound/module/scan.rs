//! `src/scan.c`: runs through the song without playing it, to find where it ends and the
//! speed, tempo, volume and time of each order.

use super::effects::{ex, fx};
use super::flow::Flow;
use super::format::{ReadEvent, Song, quirk};

pub const NO_SEQUENCE: u8 = 0xff;
const MAX_SEQUENCES: usize = 255;
const ORDERS: usize = 256;
const MIN_BPM: i32 = 20;

/// `struct ord_data`
#[derive(Clone, Copy, Default)]
pub struct OrderInfo {
    /// Milliseconds; negative if the scan did not come by
    pub time: f64,
    pub speed: i32,
    pub bpm: i32,
    pub gvl: i32,
    pub start_row: i32,
}

/// Where the song ends: `struct scan_data`
#[derive(Clone, Copy, Default)]
pub struct End {
    pub ord: i32,
    pub row: i32,
    /// How often the row has been played by then
    pub num: i32,
}

pub struct Scan {
    pub end: End,
    pub orders: [OrderInfo; ORDERS],
    /// The part of the song that each order belongs to
    pub sequence: [u8; ORDERS],
}

impl Scan {
    /// `libxmp_get_sequence`
    pub fn sequence_of(&self, song: &Song, ord: i32) -> u8 {
        match usize::try_from(ord) {
            Ok(i) if ord <= song.len => self.sequence.get(i).copied().unwrap_or(NO_SEQUENCE),
            _ => NO_SEQUENCE,
        }
    }

    /// `libxmp_scan_sequences`: the song and the parts that it never gets to
    pub fn new(song: &Song) -> Self {
        let mut scan = Self {
            end: End::default(),
            orders: [OrderInfo {
                time: -1.0,
                ..Default::default()
            }; ORDERS],
            sequence: [NO_SEQUENCE; ORDERS],
        };
        let len = song.len.clamp(0, ORDERS as i32) as usize;
        let mut counts: Vec<Vec<u8>> = (0..len)
            .map(|i| {
                let rows = song.rows(i32::from(song.xxo[i])).max(1);
                vec![0; rows as usize]
            })
            .collect();
        scan.module(song, &mut counts, 0, 0);
        let mut sequences = 1;
        // Each try marks at least one order, so this ends
        let mut tries = 0;
        while tries <= ORDERS {
            tries += 1;
            let Some(i) = scan.sequence[..len].iter().position(|&s| s == NO_SEQUENCE) else {
                break;
            };
            if sequences >= MAX_SEQUENCES {
                break;
            }
            if scan.module(song, &mut counts, i, sequences) > 0.0 {
                sequences += 1;
            }
        }
        for i in 0..len {
            if usize::from(scan.sequence[i]) >= sequences {
                scan.sequence[i] = if i > 0 { scan.sequence[i - 1] } else { 0 };
            }
        }
        scan
    }

    /// `scan_module`: the part that starts at order `ep`, with the number `chain`. Returns how
    /// long it takes.
    fn module(&mut self, song: &Song, counts: &mut [Vec<u8>], ep: usize, chain: usize) -> f64 {
        let len = counts.len();
        if len == 0 {
            return 0.0;
        }
        for count in counts.iter_mut() {
            count.fill(0);
        }
        let pats = song.pat();
        let order = |ord: usize| song.xxo.get(ord).map_or(0, |&pat| i32::from(pat));
        let mut flow = Flow::new();
        let mut gvl = song.gvl;
        let mut bpm = song.bpm;
        let mut speed = song.spd;
        let base_time = song.rrate as i32;
        let marker = song.has_quirk(quirk::MARKER);
        let mut ord = ep as i32 - 1;
        let mut gvol_memory = 0;
        let mut row_count: i32 = 0;
        let mut row_count_total: i32 = 0;
        let mut frame_count: i32 = 0;
        let mut orders_since_last_valid = 0;
        let mut any_valid = false;
        let mut start_time = 0.0;
        let mut time = 0.0;
        let mut inside_loop = false;
        let mut pdelay: i32 = 0;
        // What the frames since the last change of the tempo took
        let span = |frames: i32, base: i32, bpm: i32| {
            song.time_factor * f64::from(frames) * f64::from(base) / f64::from(bpm)
        };

        let mut row = 'orders: loop {
            if orders_since_last_valid > 512 {
                break flow.jumpline;
            }
            orders_since_last_valid += 1;
            ord += 1;
            if ord as u32 >= len as u32 {
                let rst = usize::try_from(song.rst).unwrap_or(usize::MAX);
                if song.rst > song.len
                    || order(rst) >= pats
                    || usize::from(self.sequence_of(song, song.rst)) != chain
                {
                    ord = ep as i32;
                } else {
                    ord = song.rst;
                }
                if marker && order(ord as usize) == 0xff {
                    break flow.jumpline;
                }
            }
            let at = ord as usize;
            let pat = order(at);
            let Some(&sequence) = self.sequence.get(at) else {
                break flow.jumpline;
            };
            if ep != 0 && sequence != NO_SEQUENCE {
                if pat >= pats {
                    if marker && pat == 0xff {
                        ord = len as i32;
                    }
                    continue;
                }
                break flow.jumpline;
            }
            self.sequence[at] = chain as u8;
            if pat >= pats {
                if marker && pat == 0xff {
                    ord = len as i32;
                }
                continue;
            }
            let rows = song.rows(pat);
            if flow.jumpline >= rows {
                flow.jumpline = 0;
            }
            if song.has_flow_mode(super::format::flow_mode::PATTERN_RESET) {
                flow.reset_loops();
            }
            let count_of = |counts: &[Vec<u8>], row: i32| {
                usize::try_from(row)
                    .ok()
                    .and_then(|row| counts.get(at)?.get(row))
                    .copied()
                    .unwrap_or(0)
            };
            if count_of(counts, flow.jumpline) != 0 && !inside_loop {
                break flow.jumpline;
            }
            let info = &mut self.orders[at];
            if info.time < 0.0 {
                info.gvl = gvl;
                info.bpm = bpm;
                info.speed = speed;
                info.time = time + span(frame_count, base_time, bpm);
                info.start_row = flow.jumpline;
            }
            if info.start_row == 0 && ord != 0 && at == ep {
                start_time = time + span(frame_count, base_time, bpm);
            }

            let mut last_row = rows;
            let mut row = flow.jumpline;
            flow.jumpline = 0;
            while row < last_row {
                bpm = bpm.max(MIN_BPM);
                if row_count_total > 1024 {
                    break 'orders row;
                }
                if flow.loop_active_num == 0 && count_of(counts, row) != 0 {
                    row_count -= 1;
                    break 'orders row;
                }
                let Some(count) = usize::try_from(row)
                    .ok()
                    .and_then(|row| counts.get_mut(at)?.get_mut(row))
                else {
                    break;
                };
                *count = count.wrapping_add(1);
                orders_since_last_valid = 0;
                any_valid = true;
                // It has come round: this ends a loop that would never end
                if *count == 0 {
                    break 'orders row;
                }

                pdelay = 0;
                for chn in 0..song.chn {
                    let event = song.event(pat, chn, row);
                    let (f1, p1) = (event.fxt, i32::from(event.fxp));
                    let (f2, p2) = (event.f2t, i32::from(event.f2p));
                    if f1 == 0 && f2 == 0 {
                        continue;
                    }
                    // The parameter of the effect in the first column that has it
                    let param = |effect: u8| {
                        if f1 == effect {
                            Some(p1)
                        } else if f2 == effect {
                            Some(p2)
                        } else {
                            None
                        }
                    };
                    let nonzero = |effect: u8| {
                        if (f1 == effect && p1 != 0) || (f2 == effect && p2 != 0) {
                            param(effect)
                        } else {
                            None
                        }
                    };
                    if let Some(parm) = param(fx::GLOBALVOL) {
                        gvl = parm.min(song.gvolbase).max(0);
                    }
                    if let Some(mut parm) = param(fx::GVOL_SLIDE) {
                        if parm == 0 {
                            parm = gvol_memory;
                        }
                        if parm != 0 {
                            gvol_memory = parm;
                            let (h, l) = (parm >> 4, parm & 0x0f);
                            let fine = song.has_quirk(quirk::FINEFX);
                            if fine && l == 0xf && h != 0 {
                                gvl = gvl.wrapping_add(h);
                            } else if fine && h == 0xf && l != 0 {
                                gvl = gvl.wrapping_sub(l);
                            } else {
                                let times = if song.has_quirk(quirk::VSALL) {
                                    speed
                                } else {
                                    speed - 1
                                };
                                gvl = gvl.wrapping_add((h - l).wrapping_mul(times));
                            }
                        }
                    }
                    for (effect, parm) in [(f2, p2), (f1, p1)] {
                        if effect != fx::SPEED || parm == 0 {
                            continue;
                        }
                        frame_count = frame_count.wrapping_add(row_count.wrapping_mul(speed));
                        row_count = 0;
                        if parm < 0x20 {
                            speed = parm;
                        } else {
                            time += span(frame_count, base_time, bpm);
                            frame_count = 0;
                            bpm = parm;
                        }
                    }
                    if let Some(parm) = nonzero(fx::S3M_SPEED)
                        && parm > 0
                    {
                        frame_count = frame_count.wrapping_add(row_count.wrapping_mul(speed));
                        row_count = 0;
                        speed = parm;
                    }
                    if let Some(parm) = nonzero(fx::S3M_BPM)
                        && parm >= MIN_BPM
                    {
                        frame_count = frame_count.wrapping_add(row_count.wrapping_mul(speed));
                        row_count = 0;
                        time += span(frame_count, base_time, bpm);
                        frame_count = 0;
                        bpm = parm;
                    }
                    if let Some(parm) = nonzero(fx::IT_BPM) {
                        frame_count = frame_count.wrapping_add(row_count.wrapping_mul(speed));
                        row_count = 0;
                        time += span(frame_count, base_time, bpm);
                        frame_count = 0;
                        if parm >> 4 <= 1 {
                            // A tempo slide: each frame of the row has its own length
                            time += span(1, base_time, bpm);
                            for _ in 1..speed {
                                bpm = if parm >> 4 == 0 {
                                    (bpm - (parm & 0x0f)).max(0x20)
                                } else {
                                    (bpm + (parm & 0x0f)).min(0xff)
                                };
                                time += span(1, base_time, bpm);
                            }
                            time -= span(speed, base_time, bpm);
                        } else {
                            bpm = parm;
                        }
                    }
                    if f1 == fx::IT_ROWDELAY {
                        if let Some(count) = usize::try_from(row)
                            .ok()
                            .and_then(|row| counts.get_mut(at)?.get_mut(row))
                        {
                            *count = (i32::from(*count) + (p1 & 0x0f)).min(255) as u8;
                        }
                        frame_count = frame_count.wrapping_add((p1 & 0x0f).wrapping_mul(speed));
                    }
                    if let Some(parm) = param(fx::IT_BREAK) {
                        flow.pattern_break(song, parm);
                    }
                    if let Some(parm) = param(fx::JUMP) {
                        flow.pattern_jump(song, parm);
                        if flow.pbreak {
                            inside_loop = false;
                        }
                    }
                    if let Some(parm) = param(fx::BREAK) {
                        flow.pattern_break(song, 10 * (parm >> 4) + (parm & 0x0f));
                    }
                    if let Some(parm) = param(fx::EXTENDED) {
                        if parm >> 4 == i32::from(ex::PATT_DELAY)
                            && (song.read_event != ReadEvent::St3 || pdelay == 0)
                        {
                            pdelay = parm & 0x0f;
                        }
                        if parm >> 4 == i32::from(ex::PATTERN_LOOP) {
                            flow.pattern_loop(song, chn, row, parm & 0x0f);
                            if parm & 0x0f > 0 && flow.loop_dest < 0 {
                                inside_loop = false;
                            } else if parm & 0x0f == 0 {
                                inside_loop = true;
                            }
                        }
                    }
                }
                if pdelay > 0 {
                    frame_count = frame_count.wrapping_add(pdelay.wrapping_mul(speed));
                }
                flow.loop_param = -1;
                if flow.loop_dest >= 0 {
                    row = flow.loop_dest - 1;
                    flow.loop_dest = -1;
                }
                if flow.pbreak {
                    flow.pbreak = false;
                    last_row = 0;
                }
                row += 1;
                row_count = row_count.wrapping_add(1);
                row_count_total += 1;
            }

            if flow.jumpline != 0 && pdelay != 0 {
                flow.jumpline += 1;
            }
            if flow.jump >= 0 {
                ord = flow.jump - 1;
                flow.jump = -1;
            }
            frame_count = frame_count.wrapping_add(row_count.wrapping_mul(speed));
            row_count_total = 0;
            row_count = 0;
        };

        if !any_valid {
            return -1.0;
        }
        let at = usize::try_from(ord).unwrap_or(0);
        let pat = order(at);
        if pat >= pats || row >= song.rows(pat) {
            row = 0;
        }
        if chain == 0 {
            let num = usize::try_from(row)
                .ok()
                .and_then(|row| counts.get(at)?.get(row))
                .copied()
                .unwrap_or(0);
            self.end = End {
                ord,
                row,
                num: i32::from(num),
            };
        }
        frame_count = frame_count.wrapping_add(row_count.wrapping_mul(speed));
        time - start_time + span(frame_count, base_time, bpm)
    }
}
