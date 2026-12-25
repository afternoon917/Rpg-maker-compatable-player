//! OGG Vorbis: `src/decoder_oggvorbis.cpp`.
//!
//! Reads the file and moves in it like `vorbisfile.c` of libvorbis 1.3.7, by the Xiph.Org
//! Foundation, BSD licence. Its return values and its states after a failure can be heard in
//! damaged files, so they are kept.

mod bits;
mod blocks;
mod codebook;
mod floor;
mod headers;
mod links;
mod mdct;
mod residue;
mod synthesis;

use std::io;

use self::links::{CHUNK, Chain, Link, go_to_page_before};
use self::synthesis::{Block, Synthesis};
use super::decoder::Source;
use super::ogg::loops::{Looped, Track};
use super::ogg::{Gap, NoPage, Packet, PacketQueue, PageReader, Search};
use super::{Broken, Format};
use crate::files::Stream;

pub struct Vorbis {
    looped: Looped<VorbisFile>,
}

impl Vorbis {
    /// `Open`. `None` if the file is none that can be played.
    pub fn open(file: Stream) -> Option<Self> {
        let file = VorbisFile::open(file)?;
        let link = if file.is_in_link { file.link } else { 0 };
        let headers = &file.chain.links[link].headers;
        let (format, range) = (headers.format, headers.tags.range(file.chain.frames()));
        Some(Self {
            looped: Looped::new(file, format, range),
        })
    }
}

impl Source for Vorbis {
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

/// `OggVorbis_File`
struct VorbisFile {
    pages: PageReader,
    chain: Chain,
    /// Of the link that is played
    packets: PacketQueue,
    link: usize,
    /// False if the link depends on the page that comes next: `OPENED`
    is_in_link: bool,
    /// The decoder of the link
    synthesis: Option<Synthesis>,
    /// In frames, -1 if it is not known
    position: i64,
}

enum Fetched {
    Block,
    End,
}

/// A seek did not succeed.
struct Failed;

impl From<io::Error> for Failed {
    fn from(_: io::Error) -> Self {
        Self
    }
}

impl From<NoPage> for Failed {
    fn from(_: NoPage) -> Self {
        Self
    }
}

impl VorbisFile {
    /// `ov_open_callbacks`
    fn open(file: Stream) -> Option<Self> {
        let mut pages = PageReader::new(file);
        let mut packets = PacketQueue::new(0);
        let chain = Chain::read(&mut pages, &mut packets)?;
        let mut file = Self {
            pages,
            packets,
            link: 0,
            is_in_link: chain.links.len() > 1,
            synthesis: None,
            position: -1,
            chain,
        };
        file.seek_in_file(file.current().data).ok()?;
        if file.is_in_link && file.current().headers.has_good_codebooks {
            // The original waits for the first `read`, but that has less time.
            file.synthesis = Synthesis::new(&file.current().headers);
        }
        Some(file)
    }

    fn current(&self) -> &Link {
        &self.chain.links[self.link]
    }

    /// The position of a frame of the link in the whole file
    fn frame_of(&self, granule: i64) -> i64 {
        let frame = granule.wrapping_sub(self.current().first_granule).max(0);
        frame.wrapping_add(self.chain.frames_before(self.link))
    }

    /// Begins with the page read last, if it belongs to a link.
    fn enter_link_of_page(&mut self) -> bool {
        let link = self.chain.find(self.pages.page().serial());
        if let Some(link) = link {
            self.enter(link);
        }
        link.is_some()
    }

    fn enter(&mut self, link: usize) {
        if link != self.link {
            self.synthesis = None;
        }
        self.link = link;
        self.is_in_link = true;
        self.restart();
    }

    /// The next packet comes from another place of the link.
    fn restart(&mut self) {
        self.packets.restart(self.chain.links[self.link].serial);
        if let Some(synthesis) = &mut self.synthesis {
            synthesis.restart();
        }
    }

    /// `_make_decode_ready`. After damaged codebooks it can be used from the second try on, then
    /// without them and those that follow.
    fn synthesis(&mut self) -> Result<&mut Synthesis, Broken> {
        let link = &mut self.chain.links[self.link];
        if !link.headers.has_good_codebooks && !link.was_refused {
            link.was_refused = true;
            return Err(Broken);
        }
        if self.synthesis.is_none() {
            self.synthesis = Synthesis::new(&link.headers);
        }
        self.synthesis.as_mut().ok_or(Broken)
    }

    /// Frames that are decoded, but not read yet
    fn waiting(&self) -> usize {
        let synthesis = self.synthesis.as_ref().filter(|_| self.is_in_link);
        synthesis.map_or(0, Synthesis::waiting)
    }

    /// Goes on until a block is decoded: `_fetch_and_process_packet`. After an error it can be
    /// called again.
    fn fetch(&mut self) -> Result<Fetched, Broken> {
        loop {
            if self.is_in_link {
                self.synthesis()?;
                while let Some(packet) = self.packets.take() {
                    if self.decode(&packet.map_err(|_| Broken)?) {
                        return Ok(Fetched::Block);
                    }
                }
            }
            if self.pages.next(Search::Everywhere).is_err() {
                return Ok(Fetched::End);
            }
            let page = self.pages.page();
            if self.is_in_link && page.is_first() && page.serial() != self.current().serial {
                self.is_in_link = false;
            }
            if self.is_in_link || self.enter_link_of_page() {
                self.packets.add(self.pages.page());
            }
        }
    }

    /// False if the packet is damaged or no block of sound at all
    fn decode(&mut self, packet: &Packet) -> bool {
        let bytes = self.packets.bytes(packet);
        let Some(size) = self.current().headers.block_size(bytes) else {
            return false;
        };
        let block = Block::new(size, packet);
        let synthesis = self.synthesis.as_mut();
        if !synthesis.is_some_and(|synthesis| synthesis.decode(block, bytes)) {
            return false;
        }
        if let Some(granule) = packet.granule
            && !packet.is_last
        {
            let frame = if self.link == 0 {
                granule.max(0)
            } else {
                self.frame_of(granule)
            };
            self.position = frame.wrapping_sub(self.waiting() as i64);
        }
        true
    }

    /// `ov_raw_seek`: goes to a page and finds out the position there.
    fn seek_in_file(&mut self, position: u64) -> Result<(), Failed> {
        self.is_in_link &= self.chain.contains(self.link, position);
        self.position = -1;
        self.restart();
        self.pages.seek(position)?;

        // Reads the packets that `self.packets` keeps for later. `None` if the original does not
        // see them any more, because another link has begun.
        let mut ahead = Some(PacketQueue::new(self.current().serial));
        let mut last_size = None;
        let mut frames = 0;
        let (mut is_first_page, mut is_last_page) = (false, false);
        loop {
            if let Some(ahead) = ahead.as_mut().filter(|_| self.is_in_link)
                && let Some(Ok(packet)) = ahead.take()
            {
                let size = self.current().headers.block_size(ahead.bytes(&packet));
                // The granule of the last page can be too small for its packets.
                if size.is_none() || is_last_page && !is_first_page {
                    self.packets.take();
                } else if let (Some(last), Some(size)) = (last_size, size) {
                    frames += i64::from(last / 4 + size / 4);
                }
                if let Some(granule) = packet.granule {
                    self.position = self.frame_of(granule).wrapping_sub(frames).max(0);
                    return Ok(());
                }
                last_size = size;
                continue;
            }
            if last_size.is_some() {
                return Ok(());
            }
            let Ok(page_position) = self.pages.next(Search::Everywhere) else {
                self.position = self.chain.frames();
                return Ok(());
            };
            let page = self.pages.page();
            if self.is_in_link && page.is_first() && page.serial() != self.current().serial {
                self.is_in_link = false;
                ahead = None;
            }
            if !self.is_in_link {
                if !self.enter_link_of_page() {
                    continue;
                }
                if let Some(ahead) = &mut ahead {
                    ahead.restart(self.current().serial);
                }
                is_first_page = page_position <= self.current().data;
            }
            let page = self.pages.page();
            self.packets.add(page);
            if let Some(ahead) = &mut ahead {
                ahead.add(page);
            }
            is_last_page = page.is_last();
        }
    }

    /// `ov_pcm_seek_page`: goes to the last page whose sound ends before the frame.
    fn seek_to_page(&mut self, frame: i64) -> Result<(), Failed> {
        let links = 0..self.chain.links.len();
        let is_before = |link: &usize| self.chain.frames_before(*link) <= frame;
        let link = links.rev().find(is_before).unwrap_or(0);
        let first_frame = self.chain.frames_before(link);
        let found = self.find_page(link, frame - first_frame)?;
        if let Some(position) = found {
            self.position = -1;
            self.pages.seek(position)?;
            self.pages.next(Search::Everywhere)?;
        } else {
            self.position = first_frame;
        }
        if link == self.link {
            self.restart();
        } else {
            self.enter(link);
        }
        self.packets.add(self.pages.page());
        if let Some(position) = found {
            // Only the last packet that ends there is of use.
            loop {
                let Some(packet) = self.packets.peek() else {
                    return self.seek_to_start_of_packet(position);
                };
                if let Some(granule) = packet.map_err(|_| Failed)?.granule {
                    self.position = self.frame_of(granule);
                    break;
                }
                self.packets.take();
            }
        }
        if self.position > frame {
            return Err(Failed);
        }
        Ok(())
    }

    /// For a page with the end of a packet that began on another one
    fn seek_to_start_of_packet(&mut self, mut page_position: u64) -> Result<(), Failed> {
        while page_position > self.current().data {
            page_position = go_to_page_before(&mut self.pages, page_position).ok_or(Failed)?;
            let page = self.pages.page();
            if page.serial() == self.current().serial
                && (page.granule().is_some_and(|granule| granule >= 0) || !page.is_continued())
            {
                return self.seek_in_file(page_position);
            }
        }
        // The original goes on with a position that was never set.
        Err(Failed)
    }

    /// The search of `ov_pcm_seek_page` in a link, `frame` counts from its start. `None` stands
    /// for the first page, which has been read last then.
    fn find_page(&mut self, link: usize, frame: i64) -> Result<Option<u64>, Failed> {
        /// Pages are read one after another if the frame is as near as this.
        const NEAR: i64 = 44100;
        let mut end = self.chain.end(link);
        let link = &self.chain.links[link];
        let pages = &mut self.pages;
        let target = frame.wrapping_add(link.first_granule);
        let mut start = link.data;
        let mut start_granule = link.first_granule;
        let mut end_granule = start_granule.wrapping_add(link.length);
        let mut best = None;
        let mut has_page = false;
        if start == end {
            pages.seek(start)?;
            pages.next(Search::Within(1))?;
            has_page = true;
        }
        while start < end {
            let mut middle = start;
            if end - start >= CHUNK {
                let part = target.wrapping_sub(start_granule) as f64 * (end - start) as f64;
                let guess = part / end_granule.wrapping_sub(start_granule) as f64;
                let guess = guess as u64;
                if guess >= 2 * CHUNK {
                    middle = start.saturating_add(guess - CHUNK);
                }
            }
            pages.seek(middle)?;
            while start < end {
                // What lies before the last place, but not before `start`
                let go_back = |middle: u64| middle.saturating_sub(CHUNK).max(start + 1);
                let search = match end.checked_sub(pages.position()) {
                    None => Search::Everywhere,
                    Some(0) => Search::Buffered,
                    Some(size) => Search::Within(size),
                };
                let position = match pages.next(search) {
                    Ok(position) => position,
                    Err(NoPage::Unreadable) => return Err(Failed),
                    Err(_) if middle <= start + 1 => {
                        end = start;
                        continue;
                    }
                    Err(_) => {
                        middle = go_back(middle);
                        pages.seek(middle)?;
                        continue;
                    }
                };
                has_page = true;
                let Some(granule) = pages.page().granule() else {
                    continue;
                };
                if pages.page().serial() != link.serial {
                    continue;
                }
                if granule < target {
                    best = Some(position);
                    start = pages.position();
                    start_granule = granule;
                    if target.wrapping_sub(granule) > NEAR {
                        break;
                    }
                    middle = start;
                } else if middle <= start + 1 {
                    end = start;
                } else if end == pages.position() {
                    end = position;
                    middle = go_back(middle);
                    pages.seek(middle)?;
                } else {
                    end = middle;
                    end_granule = granule;
                    break;
                }
            }
        }
        let is_first = has_page && start == link.data && pages.page().serial() == link.serial;
        if best.is_none() && !is_first {
            return Err(Failed);
        }
        Ok(best)
    }

    /// Leaves out the packets that are not needed for the frame. False if there is nothing that
    /// can be decoded.
    fn skip_packets(&mut self, frame: i64) -> bool {
        // The original takes that of the first link for all.
        let long_block = self.chain.links[0].headers.block_sizes[1];
        let mut last_size: Option<u16> = None;
        loop {
            match self.packets.peek() {
                Some(Ok(packet)) => {
                    let bytes = self.packets.bytes(&packet);
                    let Some(size) = self.current().headers.block_size(bytes) else {
                        self.packets.take();
                        continue;
                    };
                    let frames = last_size.map_or(0, |last| last / 4 + size / 4);
                    self.position = self.position.wrapping_add(frames.into());
                    let reach = i64::from(size / 4 + long_block / 4);
                    if self.position.wrapping_add(reach) >= frame {
                        return true;
                    }
                    self.packets.take();
                    if let Some(synthesis) = &mut self.synthesis {
                        synthesis.skip(Block::new(size, &packet));
                    }
                    if let Some(granule @ 0..) = packet.granule {
                        self.position = self.frame_of(granule);
                    }
                    last_size = Some(size);
                }
                Some(Err(Gap)) => return true,
                None => {
                    if self.pages.next(Search::Everywhere).is_err() {
                        return true;
                    }
                    self.is_in_link &= !self.pages.page().is_first();
                    if !self.is_in_link {
                        if !self.enter_link_of_page() {
                            continue;
                        }
                        if self.synthesis().is_err() {
                            return false;
                        }
                        last_size = None;
                    }
                    self.packets.add(self.pages.page());
                }
            }
        }
    }
}

impl Track for VorbisFile {
    /// `ov_read`: gives not more than one block.
    fn read(&mut self, samples: &mut [i16]) -> Result<usize, Broken> {
        while self.waiting() == 0 {
            if let Fetched::End = self.fetch()? {
                return Ok(0);
            }
        }
        let channels = self.current().headers.format.channels;
        let frames = self.waiting().min(samples.len() / channels);
        if frames == 0 {
            return Err(Broken);
        }
        let samples = &mut samples[..frames * channels];
        if let Some(synthesis) = &mut self.synthesis {
            synthesis.read(samples);
        }
        self.position = self.position.wrapping_add(frames as i64);
        Ok(samples.len())
    }

    /// `ov_pcm_seek`
    fn seek(&mut self, frame: i64) {
        if !(0..=self.chain.frames()).contains(&frame) {
            return;
        }
        if self.seek_to_page(frame).is_err() {
            self.position = -1;
            self.is_in_link = false;
        }
        if !self.is_in_link || self.synthesis().is_err() || !self.skip_packets(frame) {
            return;
        }
        while self.position < frame {
            let rest = frame.wrapping_sub(self.position) as u64;
            let waiting = self.waiting();
            let frames = rest.min(waiting as u64) as usize;
            if let Some(synthesis) = &mut self.synthesis {
                synthesis.leave_out(frames);
            }
            self.position += frames as i64;
            if self.position < frame && !matches!(self.fetch(), Ok(Fetched::Block)) {
                self.position = self.chain.frames();
            }
        }
    }

    /// `ov_pcm_tell`
    fn position(&self) -> i64 {
        self.position
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::headers::tests::{comments, identification, setup};
    use super::*;
    use crate::sound::ogg::tests::{FIRST, LAST, page};

    const FRAMES: i64 = 128;

    /// A link with pages of ten long blocks without any sound. The first of the blocks gives no
    /// frames.
    fn link(serial: u32, tags: &[&str], page_count: u32) -> Vec<u8> {
        const BLOCK: &[u8] = &[0b1110];
        let mut file = page(serial, 0, FIRST, 0, &[&identification(2, 44100)]);
        file.extend(page(serial, 1, 0, 0, &[&comments(tags), &setup()]));
        for index in 0..page_count {
            let flags = if index + 1 == page_count { LAST } else { 0 };
            let granule = (i64::from(index + 1) * 10 - 1) * FRAMES;
            file.extend(page(serial, index + 2, flags, granule, &[BLOCK; 10]));
        }
        file
    }

    fn open(file: &[u8]) -> Option<Vorbis> {
        Vorbis::open(Stream::Memory(Cursor::new(file.to_vec())))
    }

    /// Reads up to the end and returns how many samples there were.
    fn rest(vorbis: &mut Vorbis) -> usize {
        let mut count = 0;
        while !vorbis.is_finished() {
            let mut samples = [1; 100];
            let read = vorbis.read(&mut samples).unwrap();
            assert_eq!(samples[..read], [0; 100][..read]);
            count += read;
        }
        count
    }

    #[test]
    fn links_are_played_one_after_another() {
        let file = [link(1, &[], 30), link(2, &[], 5)].concat();
        let mut vorbis = open(&file).unwrap();
        assert_eq!(vorbis.format().rate, 44100);
        for _ in 0..2 {
            assert_eq!(rest(&mut vorbis), 2 * (299 + 49) * 128);
            assert_eq!(vorbis.ticks(), (299 + 49) * 128);
            vorbis.rewind();
            assert_eq!(vorbis.ticks(), 0);
        }
    }

    #[test]
    fn loop_starts_at_its_frame() {
        let file = link(1, &["LOOPSTART=20001", "LOOPLENGTH=9999"], 30);
        let mut vorbis = open(&file).unwrap();
        // The end is in the block from 29952 on, of which the first 48 frames are heard.
        for start in [0, 20001] {
            assert_eq!(vorbis.ticks(), start);
            rest(&mut vorbis);
            assert!((30000..30050).contains(&vorbis.ticks()));
            vorbis.rewind();
        }
    }

    #[test]
    fn damaged_files_end() {
        let file = [link(1, &["LOOPSTART=9000"], 9), link(2, &[], 2)].concat();
        for size in (0..file.len()).step_by(7) {
            for byte in [0x00, 0xff] {
                let mut file = file.clone();
                file[size] = byte;
                for file in [&file[..], &file[..size]] {
                    let Some(mut vorbis) = open(file) else {
                        continue;
                    };
                    for _ in 0..2 {
                        vorbis.rewind();
                        // After some failures it never finishes.
                        let reads = (0..1000).map(|_| vorbis.read(&mut [0; 100]));
                        reads.take_while(|read| *read != Ok(0)).count();
                    }
                }
            }
        }
    }
}
