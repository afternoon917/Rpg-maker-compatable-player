//! Pages and packets of OGG files, for Vorbis and Opus.
//!
//! After `framing.c` of libogg 1.3.5 and the readers of libvorbis 1.3.7 (`vorbisfile.c`) and
//! opusfile 0.12, by the Xiph.Org Foundation and contributors, BSD licence.

pub mod loops;

use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;

use crate::files::Stream;

/// Size of the header of a page without the table of its segments
const HEADER: usize = 27;
/// Bytes that are read at once
const READ_SIZE: usize = 2048;

/// A page as it is in the file
#[derive(Clone, Copy)]
pub struct Page<'a> {
    header: &'a [u8],
    body: &'a [u8],
}

impl Page<'_> {
    fn number_at<const N: usize>(&self, start: usize) -> u64 {
        let bytes: [u8; N] = std::array::from_fn(|index| self.header[start + index]);
        let digits = bytes.iter().rev();
        digits.fold(0, |number, &byte| number << 8 | u64::from(byte))
    }

    fn version(&self) -> u8 {
        self.header[4]
    }

    /// It begins with the rest of a packet.
    pub fn is_continued(&self) -> bool {
        self.header[5] & 1 != 0
    }

    /// The first of its stream: `bos`
    pub fn is_first(&self) -> bool {
        self.header[5] & 2 != 0
    }

    /// The last of its stream: `eos`
    pub fn is_last(&self) -> bool {
        self.header[5] & 4 != 0
    }

    /// Position in the sound after the last packet that ends here
    pub fn granule(&self) -> Option<i64> {
        known(self.number_at::<8>(6) as i64)
    }

    pub fn serial(&self) -> u32 {
        self.number_at::<4>(14) as u32
    }

    fn number(&self) -> i32 {
        self.number_at::<4>(18) as i32
    }

    fn segments(&self) -> &[u8] {
        &self.header[HEADER..]
    }

    /// Packets that end here
    pub fn packet_count(&self) -> usize {
        self.segments().iter().filter(|&&size| size < 255).count()
    }

    /// The last packet goes on in the next page.
    pub fn is_open(&self) -> bool {
        self.segments().last() == Some(&255)
    }
}

/// -1 stands for "no position".
pub fn known(granule: i64) -> Option<i64> {
    (granule != -1).then_some(granule)
}

/// How far to look for a page
#[derive(Clone, Copy, Debug)]
pub enum Search {
    Everywhere,
    /// Only in what has been read already
    Buffered,
    /// The page has to begin in this many bytes.
    Within(u64),
}

/// Why there is no page
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoPage {
    OutOfRange,
    EndOfFile,
    Unreadable,
}

enum Step {
    Found,
    /// Some bytes were no page.
    Skipped,
    NeedsData,
}

/// Finds the pages of a file: `ogg_sync_state`
pub struct PageReader {
    file: Stream,
    /// Never gets smaller
    buffer: Vec<u8>,
    /// What of it has been read but not looked at
    waiting: Range<usize>,
    /// Where that is in the file
    position: u64,
    /// The page found last, in the buffer: its header and the rest
    header: Range<usize>,
    body: Range<usize>,
}

impl PageReader {
    pub fn new(file: Stream) -> Self {
        Self {
            file,
            buffer: vec![0; HEADER + READ_SIZE],
            waiting: 0..0,
            position: 0,
            header: 0..HEADER,
            body: 0..0,
        }
    }

    /// The page found last. When the next one was looked for in vain, there can be something else
    /// in its place, as in the original.
    pub fn page(&self) -> Page<'_> {
        Page {
            header: &self.buffer[self.header.clone()],
            body: &self.buffer[self.body.clone()],
        }
    }

    /// Where the next page is looked for
    pub fn position(&self) -> u64 {
        self.position
    }

    /// `_seek_helper`: what has been read is only given up if the position is another one.
    pub fn seek(&mut self, position: u64) -> io::Result<()> {
        if position != self.position {
            self.file.seek(SeekFrom::Start(position))?;
            self.position = position;
            self.waiting = 0..0;
        }
        Ok(())
    }

    /// Goes to the end and returns the size of the file.
    pub fn seek_to_end(&mut self) -> io::Result<u64> {
        self.position = self.file.seek(SeekFrom::End(0))?;
        self.waiting = 0..0;
        Ok(self.position)
    }

    /// Goes to the next page and returns its position: `_get_next_page` of vorbisfile
    pub fn next(&mut self, search: Search) -> Result<u64, NoPage> {
        let end = match search {
            Search::Within(size) => Some(self.position + size),
            _ => None,
        };
        loop {
            if end.is_some_and(|end| self.position >= end) {
                return Err(NoPage::OutOfRange);
            }
            match self.step() {
                Step::Found => return Ok(self.position - self.size()),
                Step::Skipped => {}
                Step::NeedsData if matches!(search, Search::Buffered) => {
                    return Err(NoPage::OutOfRange);
                }
                Step::NeedsData => self.read_more(READ_SIZE)?,
            }
        }
    }

    /// The same for a page that lies completely before `end`: `op_get_next_page` of opusfile.
    /// Nothing is read from behind the end.
    pub fn next_before(&mut self, end: u64) -> Result<u64, NoPage> {
        while self.position < end {
            match self.step() {
                Step::Found => return Ok(self.position - self.size()),
                Step::Skipped => {}
                Step::NeedsData => {
                    let rest = end.saturating_sub(self.position + self.waiting.len() as u64);
                    if rest == 0 {
                        return Err(NoPage::OutOfRange);
                    }
                    self.read_more(rest.min(READ_SIZE as u64) as usize)?;
                }
            }
        }
        Err(NoPage::OutOfRange)
    }

    fn size(&self) -> u64 {
        (self.header.len() + self.body.len()) as u64
    }

    /// `ogg_sync_pageseek`
    fn step(&mut self) -> Step {
        let bytes = &self.buffer[self.waiting.clone()];
        if bytes.len() < HEADER {
            return Step::NeedsData;
        }
        if bytes.starts_with(b"OggS") {
            let header = HEADER + usize::from(bytes[HEADER - 1]);
            let Some(segments) = bytes.get(HEADER..header) else {
                return Step::NeedsData;
            };
            let size = header
                + segments
                    .iter()
                    .map(|&size| usize::from(size))
                    .sum::<usize>();
            let Some(page) = bytes.get(..size) else {
                return Step::NeedsData;
            };
            if is_intact(page) {
                let start = self.waiting.start;
                self.header = start..start + header;
                self.body = start + header..start + size;
                self.skip(size);
                return Step::Found;
            }
        }
        let next = bytes[1..].iter().position(|&byte| byte == b'O');
        self.skip(next.map_or(bytes.len(), |next| next + 1));
        Step::Skipped
    }

    fn skip(&mut self, count: usize) {
        self.waiting.start += count;
        self.position += count as u64;
    }

    fn read_more(&mut self, count: usize) -> Result<(), NoPage> {
        self.buffer.copy_within(self.waiting.clone(), 0);
        self.waiting = 0..self.waiting.len();
        let start = self.waiting.end;
        if start + count > self.buffer.len() {
            self.buffer.resize(start + count + 4096, 0);
        }
        while self.waiting.end < start + count {
            let rest = &mut self.buffer[self.waiting.end..start + count];
            match self.file.read(rest) {
                Ok(0) => break,
                Ok(count) => self.waiting.end += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(NoPage::Unreadable),
            }
        }
        if self.waiting.end == start {
            return Err(NoPage::EndOfFile);
        }
        Ok(())
    }
}

/// Checks the checksum, which counts as 0 for itself.
fn is_intact(page: &[u8]) -> bool {
    let checksum = &page[22..26];
    let crc = update_crc(0, &page[..22]);
    let crc = update_crc(crc, &[0; 4]);
    checksum == update_crc(crc, &page[26..]).to_le_bytes()
}

/// For eight bytes at once: table `n` is for a byte with `n` more behind it.
static CRC_TABLES: [[u32; 256]; 8] = {
    const POLYNOMIAL: u32 = 0x04c1_1db7;
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut crc = (byte as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            crc = crc << 1 ^ if crc >> 31 != 0 { POLYNOMIAL } else { 0 };
            bit += 1;
        }
        tables[0][byte] = crc;
        byte += 1;
    }
    let mut table = 1;
    while table < 8 {
        let mut byte = 0;
        while byte < 256 {
            let crc: u32 = tables[table - 1][byte];
            tables[table][byte] = crc << 8 ^ tables[0][(crc >> 24) as usize];
            byte += 1;
        }
        table += 1;
    }
    tables
};

fn update_crc(mut crc: u32, bytes: &[u8]) -> u32 {
    let (chunks, rest) = bytes.as_chunks::<8>();
    for &[a, b, c, d, e, f, g, h] in chunks {
        let [a, b, c, d] = (crc ^ u32::from_be_bytes([a, b, c, d])).to_be_bytes();
        let look_up = |table: usize, byte: u8| CRC_TABLES[table][usize::from(byte)];
        crc = look_up(7, a) ^ look_up(6, b) ^ look_up(5, c) ^ look_up(4, d);
        crc ^= look_up(3, e) ^ look_up(2, f) ^ look_up(1, g) ^ look_up(0, h);
    }
    for &byte in rest {
        crc = crc << 8 ^ CRC_TABLES[0][usize::from((crc >> 24) as u8 ^ byte)];
    }
    crc
}

/// Some data of the stream is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap;

/// A packet that lies in its [`PacketQueue`] until the next page comes
#[derive(Clone, Debug)]
pub struct Packet {
    bytes: Range<usize>,
    /// Position in the sound after it, if it is the last one that ends on its page
    pub granule: Option<i64>,
    /// Gaps count too.
    pub number: i64,
    pub is_first: bool,
    pub is_last: bool,
}

#[derive(Clone, Copy)]
struct Segment {
    size: u8,
    granule: Option<i64>,
    is_first: bool,
    is_last: bool,
    is_gap: bool,
}

/// Puts the packets of a stream together: `ogg_stream_state`
pub struct PacketQueue {
    serial: u32,
    bytes: Vec<u8>,
    segments: Vec<Segment>,
    /// How much of both has been taken
    bytes_taken: usize,
    segments_taken: usize,
    /// Segments up to the end of the last complete packet
    complete: usize,
    /// Number of the page that has to come next, -1 at the start
    next_page: i64,
    next_packet: i64,
}

impl PacketQueue {
    pub fn new(serial: u32) -> Self {
        Self {
            serial,
            bytes: Vec::new(),
            segments: Vec::new(),
            bytes_taken: 0,
            segments_taken: 0,
            complete: 0,
            next_page: -1,
            next_packet: 0,
        }
    }

    pub fn serial(&self) -> u32 {
        self.serial
    }

    /// Forgets everything, for a stream or for another place in it.
    pub fn restart(&mut self, serial: u32) {
        self.serial = serial;
        self.bytes.clear();
        self.segments.clear();
        self.bytes_taken = 0;
        self.segments_taken = 0;
        self.complete = 0;
        self.next_page = -1;
        self.next_packet = 0;
    }

    /// `ogg_stream_pagein`. Pages of other streams are ignored, and what is no page any more.
    pub fn add(&mut self, page: Page) {
        self.bytes.drain(..self.bytes_taken);
        self.segments.drain(..self.segments_taken);
        self.complete -= self.segments_taken;
        self.bytes_taken = 0;
        self.segments_taken = 0;
        let size: usize = page.segments().iter().map(|&size| usize::from(size)).sum();
        if page.serial() != self.serial || page.version() > 0 || page.body.len() != size {
            return;
        }

        if self.next_page != page.number().into() {
            // The rest of the packet that was begun does not come any more.
            let begun = self.segments.drain(self.complete..);
            let size: usize = begun.map(|segment| usize::from(segment.size)).sum();
            self.bytes.truncate(self.bytes.len() - size);
            if self.next_page != -1 {
                self.segments.push(Segment {
                    size: 0,
                    granule: None,
                    is_first: false,
                    is_last: false,
                    is_gap: true,
                });
                self.complete += 1;
            }
        }
        self.next_page = i64::from(page.number()) + 1;

        let (mut sizes, mut body) = (page.segments(), page.body);
        let mut is_first = page.is_first();
        if page.is_continued() && self.segments.last().is_none_or(|last| last.size < 255) {
            // The start of the packet is missing.
            let end = sizes.iter().position(|&size| size < 255);
            let (rest, others) = sizes.split_at(end.map_or(sizes.len(), |end| end + 1));
            let size: usize = rest.iter().map(|&size| usize::from(size)).sum();
            sizes = others;
            body = &body[size..];
            is_first = false;
        }
        self.bytes.extend_from_slice(body);
        self.segments.extend(sizes.iter().map(|&size| Segment {
            size,
            granule: None,
            is_first: std::mem::take(&mut is_first),
            is_last: false,
            is_gap: false,
        }));
        if let Some(end) = sizes.iter().rposition(|&size| size < 255) {
            self.complete = self.segments.len() - sizes.len() + end + 1;
            self.segments[self.complete - 1].granule = page.granule();
        }
        if page.is_last()
            && let Some(last) = self.segments.last_mut()
        {
            last.is_last = true;
        }
    }

    /// The bytes of a packet that came from here after the last page
    pub fn bytes(&self, packet: &Packet) -> &[u8] {
        &self.bytes[packet.bytes.clone()]
    }

    /// Takes the next packet, `None` if another page has to come first: `ogg_stream_packetout`
    pub fn take(&mut self) -> Option<Result<Packet, Gap>> {
        let packet = self.peek()?;
        if let Ok(packet) = &packet {
            self.bytes_taken = packet.bytes.end;
            let segments = &self.segments[self.segments_taken..];
            let last = segments.iter().position(|segment| segment.size < 255);
            self.segments_taken += last.map_or(0, |last| last + 1);
            self.next_packet += 1;
        }
        Some(packet)
    }

    /// The next packet, which stays. A gap is told only once: `ogg_stream_packetpeek`
    pub fn peek(&mut self) -> Option<Result<Packet, Gap>> {
        let segments = &self.segments[self.segments_taken..self.complete];
        let first = *segments.first()?;
        if first.is_gap {
            self.segments_taken += 1;
            self.next_packet += 1;
            return Some(Err(Gap));
        }
        let count = segments.iter().position(|segment| segment.size < 255)? + 1;
        let segments = &segments[..count];
        let size: usize = segments.iter().map(|part| usize::from(part.size)).sum();
        Some(Ok(Packet {
            bytes: self.bytes_taken..self.bytes_taken + size,
            granule: segments[count - 1].granule,
            number: self.next_packet,
            is_first: first.is_first,
            is_last: segments.iter().any(|segment| segment.is_last),
        }))
    }

    /// There is something of a packet that is not complete, or of one that was not taken.
    pub fn has_rest(&self) -> bool {
        self.bytes_taken < self.bytes.len()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const FIRST: u8 = 2;
    pub const LAST: u8 = 4;

    /// A page with these packets. The last one goes on if its size is a multiple of 255.
    pub fn page(serial: u32, number: u32, flags: u8, granule: i64, packets: &[&[u8]]) -> Vec<u8> {
        let mut sizes = Vec::new();
        for (index, packet) in packets.iter().enumerate() {
            sizes.resize(sizes.len() + packet.len() / 255, 255);
            if packet.len() % 255 != 0 || index + 1 < packets.len() {
                sizes.push((packet.len() % 255) as u8);
            }
        }
        let mut page = b"OggS\0".to_vec();
        page.push(flags);
        page.extend(granule.to_le_bytes());
        page.extend(serial.to_le_bytes());
        page.extend(number.to_le_bytes());
        page.extend([0; 4]);
        page.push(sizes.len() as u8);
        page.extend(sizes);
        page.extend(packets.concat());
        let crc = update_crc(0, &page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        page
    }

    pub fn reader(bytes: Vec<u8>) -> PageReader {
        PageReader::new(Stream::Memory(io::Cursor::new(bytes)))
    }

    #[test]
    fn checksum_does_not_depend_on_the_chunks() {
        let bytes: Vec<u8> = (0..100).map(|byte: u8| byte.wrapping_mul(7)).collect();
        let slow = bytes.iter().fold(0, |crc, &byte| update_crc(crc, &[byte]));
        assert_eq!(update_crc(0, &bytes), slow);
    }

    #[test]
    fn finds_pages_between_other_data() {
        let first = page(1, 0, FIRST, 0, &[b"one"]);
        let mut damaged = page(1, 1, 0, 0, &[b"two"]);
        *damaged.last_mut().unwrap() ^= 1;
        let last = page(1, 2, LAST, 9, &[&[7; 5000]]);
        let file = [b"OOgg", &first[..], &damaged, b"OggSO", &last].concat();
        let mut pages = reader(file.clone());
        assert_eq!(pages.next(Search::Everywhere), Ok(4));
        assert!(pages.page().is_first());
        let start = (file.len() - last.len()) as u64;
        assert_eq!(pages.next(Search::Within(10)), Err(NoPage::OutOfRange));
        assert_eq!(pages.next(Search::Everywhere), Ok(start));
        assert_eq!(pages.page().granule(), Some(9));
        assert_eq!(pages.next(Search::Everywhere), Err(NoPage::EndOfFile));

        pages.seek(4).unwrap();
        assert_eq!(pages.next_before(file.len() as u64), Ok(4));
        let end = file.len() as u64 - 1;
        assert_eq!(pages.next_before(end), Err(NoPage::OutOfRange));
    }

    /// A page that claims to be larger than the rest of the file
    #[test]
    fn incomplete_page_ends_the_file() {
        let mut file = page(1, 0, 0, 0, &[&[0; 100]]);
        file.truncate(90);
        file.extend(page(1, 0, 0, 0, &[b""]));
        let mut pages = reader(file);
        assert_eq!(pages.next(Search::Everywhere), Err(NoPage::EndOfFile));
    }

    /// Its size, its granule and its number
    type Told = (usize, Option<i64>, i64);

    fn packets(pages: &[Vec<u8>]) -> Vec<Result<Told, Gap>> {
        let mut pages = reader(pages.concat());
        let mut queue = PacketQueue::new(1);
        let mut found = Vec::new();
        while pages.next(Search::Everywhere).is_ok() {
            queue.add(pages.page());
            while let Some(packet) = queue.take() {
                found.push(packet.map(|packet| {
                    let bytes = queue.bytes(&packet);
                    (bytes.len(), packet.granule, packet.number)
                }));
            }
        }
        found
    }

    #[test]
    fn packets_go_over_pages() {
        let first = page(1, 5, 0, 10, &[b"abc", &[1; 510]]);
        let other = page(2, 6, 0, 10, &[b"other stream"]);
        let second = page(1, 6, 1, 20, &[b"rest", b"next"]);
        let whole = packets(&[first.clone(), other, second]);
        assert_eq!(
            whole,
            [
                Ok((3, Some(10), 0)),
                Ok((514, None, 1)),
                Ok((4, Some(20), 2))
            ]
        );
        // With a page missing between them
        let second = page(1, 7, 1, 20, &[b"rest", b"next"]);
        let gap = packets(&[first, second]);
        assert_eq!(gap, [Ok((3, Some(10), 0)), Err(Gap), Ok((4, Some(20), 2))]);
    }

    #[test]
    fn peek_leaves_the_packet() {
        let mut pages = reader(page(1, 0, LAST, 3, &[b"ab", b"c"]));
        pages.next(Search::Everywhere).unwrap();
        let mut queue = PacketQueue::new(1);
        queue.add(pages.page());
        let packet = queue.peek().unwrap().unwrap();
        assert_eq!(queue.bytes(&packet), b"ab");
        let packet = queue.take().unwrap().unwrap();
        assert_eq!((queue.bytes(&packet), packet.is_last), (&b"ab"[..], false));
        assert!(queue.take().unwrap().unwrap().is_last);
        assert!(queue.take().is_none());
    }
}
