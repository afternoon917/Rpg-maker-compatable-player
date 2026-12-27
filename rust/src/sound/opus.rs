//! Opus in OGG: `src/decoder_opus.cpp`.
//!
//! Reads the file and moves in it like `opusfile.c` of opusfile 0.12, by the Xiph.Org Foundation
//! and contributors, BSD licence. Its return values and its states after a failure can be heard
//! in damaged files, so they are kept. The packets are decoded by the crate `kodecs-opus`.

mod head;
mod links;
mod output;
mod packets;
mod seek;

use kodecs_opus::Decoder;

use self::head::{Granule, Head};
use self::links::Link;
use self::output::Output;
use self::packets::{PageEnd, SoundPacket, collect, stamp_last_page, stamp_page};
use super::decoder::Source;
use super::ogg::loops::{Looped, Track};
use super::ogg::{NoPage, PacketQueue, PageReader};
use super::{Broken, Format};
use crate::files::Stream;

const FORMAT: Format = Format {
    rate: 48000,
    channels: 2,
};
/// Frames that are not heard after a jump, 80 milliseconds. The decoder needs them to get into
/// the sound.
const RUN_UP: i64 = 3840;
/// Frames of the longest packet
const LONGEST_PACKET: usize = 5760;

pub struct Opus {
    looped: Looped<OpusFile>,
}

impl Opus {
    /// `Open`. `None` if the file is none that can be played.
    pub fn open(file: Stream) -> Option<Self> {
        let file = OpusFile::open(file)?;
        let range = file.links[0].tags.range(file.frames());
        Some(Self {
            looped: Looped::new(file, FORMAT, range),
        })
    }
}

impl Source for Opus {
    fn format(&self) -> Format {
        self.looped.format()
    }

    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        self.looped.read(samples)
    }

    fn rewind(&mut self) {
        self.looped.rewind();
    }

    fn is_finished(&self) -> bool {
        self.looped.is_finished()
    }

    fn ticks(&self) -> i32 {
        self.looped.ticks()
    }
}

/// `OggOpusFile`
struct OpusFile {
    pages: PageReader,
    /// Behind the last page
    end: u64,
    links: Vec<Link>,
    /// The one that is played
    link: usize,
    state: State,
    queue: PacketQueue,
    /// Those of the page read last, in `queue`
    packets: Vec<SoundPacket>,
    next_packet: usize,
    /// Where the page with them is
    page: Option<u64>,
    /// Behind the packet decoded last. `None` if that is not known.
    granule: Option<Granule>,
    /// Frames that are left out, as soon as they are decoded
    left_out: i64,
    decoder: Decoder,
    /// The head that the decoder is made for
    decoded_link: usize,
    /// The packet decoded last. What waits there is between these two frames, but the start is
    /// behind the end after some failures.
    decoded: Vec<f32>,
    waiting_start: usize,
    waiting_end: usize,
    output: Output,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum State {
    /// The link depends on the page that comes next: `OP_OPENED`
    Opened,
    /// `OP_STREAMSET`
    InLink,
    /// The decoder belongs to the link: `OP_INITSET`
    Ready,
}

#[derive(PartialEq, Eq)]
enum Fetched {
    Packets,
    End,
}

impl OpusFile {
    /// `op_open_callbacks`
    fn open(file: Stream) -> Option<Self> {
        let mut pages = PageReader::new(file);
        let mut queue = PacketQueue::new(0);
        let chain = links::read(&mut pages, &mut queue)?;
        let first = &chain.links[0];
        let most_channels = chain.links.iter().map(|link| link.head.channels()).max()?;
        let mut file = Self {
            granule: Some(first.first_granule),
            left_out: first.head.pre_skip(),
            decoder: new_decoder(&first.head)?,
            decoded_link: 0,
            decoded: vec![0.0; LONGEST_PACKET * most_channels],
            links: chain.links,
            pages,
            end: chain.end,
            link: 0,
            state: State::InLink,
            queue,
            packets: chain.packets,
            next_packet: 0,
            page: chain.page,
            waiting_start: 0,
            waiting_end: 0,
            output: Output::default(),
        };
        file.prepare_decoder().ok()?;
        Some(file)
    }

    /// `op_pcm_total`
    fn frames(&self) -> i64 {
        self.links
            .last()
            .map_or(0, |link| link.frames_before + link.frames())
    }

    /// Frames that are decoded, but not read yet
    fn waiting(&self) -> i64 {
        self.waiting_end.saturating_sub(self.waiting_start) as i64
    }

    /// `op_make_decode_ready`
    fn prepare_decoder(&mut self) -> Result<(), Broken> {
        let link = &self.links[self.link];
        let decoded_head = &self.links[self.decoded_link].head;
        if link.head.mapping == decoded_head.mapping {
            self.decoder.reset().map_err(|_| Broken)?;
            self.decoder.set_gain(link.head.gain).map_err(|_| Broken)?;
        } else {
            self.decoder = new_decoder(&link.head).ok_or(Broken)?;
            self.decoded_link = self.link;
        }
        self.output.restart(link.serial);
        self.state = State::Ready;
        Ok(())
    }

    /// `op_decode_clear`
    fn leave_link(&mut self) {
        self.packets.clear();
        self.waiting_end = 0;
        self.granule = None;
        self.page = None;
        self.state = State::Opened;
    }

    /// The link of the page read last
    fn find_link(&self, position: u64) -> Option<usize> {
        let serial = self.pages.page().serial();
        let is_it = |link: &usize| {
            let link = self.links.get(*link);
            link.is_some_and(|link| link.serial == serial)
        };
        let by_position = self.links.partition_point(|link| link.start <= position);
        let links = [self.link, self.link + 1, by_position.saturating_sub(1)];
        links.into_iter().find(is_it)
    }

    /// Goes on to a page with packets: `op_fetch_and_process_page`. It begins with the page read
    /// last if `given` is its position. While it looks for a frame, it does not leave the link
    /// and does not care about gaps.
    fn fetch(&mut self, mut given: Option<u64>, is_seeking: bool) -> Result<Fetched, Broken> {
        let mut ignores_gaps = is_seeking;
        loop {
            let position = match given.take() {
                Some(position) => position,
                None => match self.pages.next_before(self.end) {
                    Ok(position) => position,
                    Err(NoPage::OutOfRange) => return Ok(Fetched::End),
                    Err(_) => return Err(Broken),
                },
            };
            let page = self.pages.page();
            if self.state >= State::InLink && page.serial() != self.links[self.link].serial {
                if !page.is_first() {
                    continue;
                }
                if is_seeking {
                    return Ok(Fetched::End);
                }
                if self.state == State::Ready {
                    self.leave_link();
                }
            }
            if self.state == State::Opened {
                let Some(link) = self.find_link(position) else {
                    continue;
                };
                self.enter(link);
                let link = &self.links[link];
                if position <= link.data {
                    self.granule = Some(link.first_granule);
                    self.page = None;
                    self.left_out = link.head.pre_skip();
                    ignores_gaps = true;
                }
            }
            if self.state == State::InLink {
                self.prepare_decoder()?;
            }
            let has_gap = self.take_packets(position, ignores_gaps);
            if has_gap {
                return Err(Broken);
            }
            if !self.packets.is_empty() {
                return Ok(Fetched::Packets);
            }
        }
    }

    fn enter(&mut self, link: usize) {
        self.link = link;
        self.queue.restart(self.links[link].serial);
        self.state = State::InLink;
    }

    /// Takes the packets of the page read last. Tells if something is missing before it.
    fn take_packets(&mut self, position: u64, ignores_gaps: bool) -> bool {
        self.queue.add(self.pages.page());
        self.next_packet = 0;
        let mut has_gap = false;
        let page = loop {
            match collect(&mut self.queue, &mut self.packets) {
                Ok(page) => break page,
                Err(_) => has_gap = !ignores_gaps,
            }
        };
        if has_gap {
            self.granule = None;
        }
        if !self.packets.is_empty() {
            self.stamp(position, &page);
        }
        has_gap
    }

    /// Finds out the granules of the packets of a page.
    fn stamp(&mut self, position: u64, page: &PageEnd) {
        let link = &self.links[self.link];
        let start = match self.granule {
            Some(start) => start,
            None if page.is_last => {
                // It is not known where the sound ends in these packets.
                self.packets.clear();
                return;
            }
            None => {
                let start = page.granule.and_then(|end| end.plus(-page.frames));
                let start = start.unwrap_or(link.first_granule);
                let pre_skip = link.head.pre_skip();
                let frame = start.minus(link.first_granule);
                let frame = frame.filter(|frame| (0..=(pre_skip - RUN_UP).max(0)).contains(frame));
                self.left_out = frame.map_or(RUN_UP, |frame| pre_skip - frame);
                start
            }
        };
        let counted = || start.plus(page.frames).unwrap_or(link.last_granule);
        let end = page.granule.unwrap_or_else(counted);
        let is_shorter = |frames| frames < page.frames;
        if page.is_last && end.minus(start).is_some_and(is_shorter) {
            stamp_last_page(&mut self.packets, start, end);
            self.granule = Some(start);
        } else {
            stamp_page(&mut self.packets, page, end);
            self.granule = Some(end.plus(-page.frames).unwrap_or(Granule::ZERO));
        }
        self.page = Some(position);
    }

    /// `op_read_native`: goes on until frames wait or the end is reached.
    fn wait_for_frames(&mut self) -> Result<(), Broken> {
        loop {
            if self.state == State::Ready {
                if self.waiting() > 0 {
                    return Ok(());
                }
                if self.next_packet < self.packets.len() {
                    self.decode()?;
                    continue;
                }
            }
            if self.fetch(None, false)? == Fetched::End {
                return Ok(());
            }
        }
    }

    /// Decodes the next packet.
    fn decode(&mut self) -> Result<(), Broken> {
        let packet = &self.packets[self.next_packet];
        self.next_packet += 1;
        let mut frames = packet.frames;
        if packet.is_last
            && let Some(start) = self.granule
        {
            let rest = packet.granule.minus(start).unwrap_or(i64::MAX);
            frames = if packet.granule > start {
                frames.min(rest)
            } else {
                0
            };
        }
        self.granule = Some(packet.granule);
        let bytes = self.queue.bytes(&packet.packet);
        let decoded = self.decoder.decode_float(bytes, &mut self.decoded);
        decoded.map_err(|_| Broken)?;
        let left_out = frames.min(self.left_out);
        self.left_out -= left_out;
        self.waiting_start = left_out as usize;
        self.waiting_end = frames as usize;
        Ok(())
    }
}

fn new_decoder(head: &Head) -> Option<Decoder> {
    let mut decoder = Decoder::new(FORMAT.rate, &head.mapping).ok()?;
    decoder.set_gain(head.gain).ok()?;
    Some(decoder)
}

impl Track for OpusFile {
    /// `op_read_stereo`: gives not more than one packet.
    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        self.wait_for_frames()?;
        if self.state != State::Ready {
            return Ok(0);
        }
        if self.waiting_start > self.waiting_end {
            return Err(Broken);
        }
        let channels = self.links[self.link].head.channels();
        let frames = (samples.len() / 2).min(self.waiting_end - self.waiting_start);
        let start = self.waiting_start * channels;
        let decoded = &mut self.decoded[start..start + frames * channels];
        self.output
            .write(decoded, channels, &mut samples[..2 * frames]);
        self.waiting_start += frames;
        Ok(2 * frames)
    }

    /// `op_pcm_seek`
    fn seek(&mut self, frame: i64) {
        // The original does not look at failures either.
        let _ = self.go_to_frame(frame);
    }

    /// `op_pcm_tell`
    fn position(&self) -> i64 {
        let Some(granule) = self.granule else {
            return 0;
        };
        let link = &self.links[self.link];
        let granule = granule
            .plus(-self.waiting())
            .and_then(|start| start.plus(self.left_out));
        let granule = granule.map_or(link.last_granule, |granule| granule.min(link.last_granule));
        let frame = granule.minus(link.first_granule).unwrap_or(0);
        link.frames_before + (frame - link.head.pre_skip()).max(0)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::head::tests::head;
    use super::*;
    use crate::sound::ogg::loops::tests::list;
    use crate::sound::ogg::tests::{FIRST, LAST, page};
    use crate::sound::{Kind, decoder::Decoder};

    const PRE_SKIP: i64 = 312;

    /// A link with pages of 50 packets, which is a second. Its last 100 frames are cut off.
    fn link(serial: u32, tags: &[&str], page_count: u32) -> Vec<u8> {
        const PACKET: &[u8] = &[0xf8, 0xff, 0xfe];
        let mut file = page(serial, 0, FIRST, 0, &[&head(2, PRE_SKIP as u16)]);
        let tags = [b"OpusTags", &list(tags)[..]].concat();
        file.extend(page(serial, 1, 0, 0, &[&tags]));
        for index in 1..=page_count {
            let granule = i64::from(index) * 48000;
            file.extend(if index == page_count {
                page(serial, index + 1, LAST, granule - 100, &[PACKET; 50])
            } else {
                page(serial, index + 1, 0, granule, &[PACKET; 50])
            });
        }
        file
    }

    fn open(file: &[u8]) -> Option<Opus> {
        Opus::open(Stream::Memory(Cursor::new(file.to_vec())))
    }

    #[test]
    fn found_by_its_first_bytes() {
        let file = Stream::Memory(Cursor::new(link(1, &[], 1)));
        let decoder = Decoder::open(file, |_| unreachable!("no MIDI")).unwrap();
        assert_eq!(decoder.kind(), Kind::Opus);
        assert_eq!(decoder.format(), FORMAT);
    }

    /// Reads up to the end and returns how many samples there were.
    fn rest(opus: &mut Opus) -> i64 {
        let mut count = 0;
        while !opus.is_finished() {
            count += opus.read(&mut [0; 1000]).unwrap();
        }
        count as i64
    }

    #[test]
    fn links_are_played_one_after_another() {
        let file = [link(1, &[], 5), link(2, &[], 1)].concat();
        let mut opus = open(&file).unwrap();
        assert_eq!(opus.format(), FORMAT);
        let frames = 6 * 48000 - 2 * (PRE_SKIP + 100);
        for _ in 0..2 {
            assert_eq!(rest(&mut opus), 2 * frames);
            assert_eq!(i64::from(opus.ticks()), frames);
            opus.rewind();
            assert_eq!(opus.ticks(), 0);
        }
    }

    #[test]
    fn loop_starts_at_its_frame() {
        let file = link(1, &["LOOPSTART=100001", "LOOPLENGTH=59999"], 5);
        let mut opus = open(&file).unwrap();
        for start in [0, 100_001] {
            assert_eq!(opus.ticks(), start);
            rest(&mut opus);
            assert!((160_000..160_960).contains(&opus.ticks()));
            opus.rewind();
        }
    }

    #[test]
    fn missing_page_is_told_and_left_out() {
        let file = link(1, &[], 5);
        let first = link(1, &[], 1).len();
        let page_size = (file.len() - first) / 4;
        let mut opus = open(&[&file[..first], &file[first + page_size..]].concat()).unwrap();
        let mut samples = [0; 4800];
        let mut reads = std::iter::from_fn(|| Some(opus.read(&mut samples)));
        assert_eq!(reads.position(|read| read == Err(Broken)), Some(19));
        assert!(reads.next().unwrap().is_ok());
        // The page after the missing one ends at 144000, where 80 milliseconds are left out.
        assert_eq!(i64::from(opus.ticks()), 96000 - PRE_SKIP + RUN_UP + 2400);
    }

    #[test]
    fn damaged_files_end() {
        let file = [link(1, &["LOOPSTART=90000"], 3), link(2, &[], 1)].concat();
        for size in (0..file.len()).step_by(7) {
            for byte in [0x00, 0xff] {
                let mut file = file.clone();
                file[size] = byte;
                for file in [&file[..], &file[..size]] {
                    let Some(mut opus) = open(file) else {
                        continue;
                    };
                    for _ in 0..2 {
                        opus.rewind();
                        // After some failures it never finishes.
                        let reads = (0..400).map(|_| opus.read(&mut [0; 1000]));
                        reads.take_while(|read| *read != Ok(0)).count();
                    }
                }
            }
        }
    }
}
