//! Finds the streams of a file. Several ones behind each other make a "chain" with its links.
//!
//! After `vorbisfile.c` of libvorbis 1.3.7, by the Xiph.Org Foundation, BSD licence.

use std::collections::BTreeSet;

use super::headers::{Headers, Identification, read_comments};
use crate::sound::ogg::{NoPage, Packet, PacketQueue, PageReader, Search};

/// Files are searched in steps of this size, which is more than a page has.
pub const CHUNK: u64 = 65536;

/// A stream of sound in the file
pub struct Link {
    /// Where its first page is
    start: u64,
    /// Where the first one behind the headers is
    pub data: u64,
    pub serial: u32,
    pub headers: Headers,
    /// There was a try to play it, though its codebooks are damaged.
    pub was_refused: bool,
    /// Position in the sound where it begins, 0 if the start was not cut off
    pub first_granule: i64,
    /// In frames
    pub length: i64,
}

pub struct Chain {
    /// At least one
    pub links: Vec<Link>,
    /// Where the last page of the file begins
    last_page: u64,
}

impl Chain {
    /// `_open_seekable2`. The queue is only used for the search.
    pub fn read(pages: &mut PageReader, packets: &mut PacketQueue) -> Option<Self> {
        let mut link = Start::read(pages, packets)?;
        link.searched = link.data;
        let file_size = pages.seek_to_end().ok()?;
        let last = last_page(pages, file_size, &link.serials, link.serial)?;
        let mut links = Vec::new();
        // `_bisect_forward_serialno`
        while !link.serials.contains(&last.serial) {
            let next = find_next_link(pages, &link, last.position)?;
            let granule = last_granule(pages, &link, next)?;
            pages.seek(next).ok()?;
            links.push(link.finish(granule));
            link = Start::read(pages, packets)?;
        }
        let granule = if last.serial == link.serial {
            last.granule
        } else {
            last_granule(pages, &link, last.position)?
        };
        links.push(link.finish(granule.max(0)));
        Some(Self {
            links,
            last_page: last.position,
        })
    }

    pub fn find(&self, serial: u32) -> Option<usize> {
        self.links.iter().position(|link| link.serial == serial)
    }

    /// Whether a position in the file belongs to a link
    pub fn contains(&self, link: usize, position: u64) -> bool {
        (self.links[link].start..self.end(link)).contains(&position)
    }

    /// Where the next link begins, or the last page
    pub fn end(&self, link: usize) -> u64 {
        let next = self.links.get(link + 1);
        next.map_or(self.last_page, |next| next.start)
    }

    pub fn frames_before(&self, link: usize) -> i64 {
        let lengths = self.links[..link].iter().map(|link| link.length);
        lengths.fold(0, i64::saturating_add)
    }

    /// `ov_pcm_total`
    pub fn frames(&self) -> i64 {
        self.frames_before(self.links.len())
    }
}

/// What the start of a link tells about it
struct Start {
    start: u64,
    data: u64,
    /// No other link begins before that.
    searched: u64,
    serial: u32,
    /// All streams that begin there
    serials: BTreeSet<u32>,
    headers: Headers,
    first_granule: i64,
}

impl Start {
    fn read(pages: &mut PageReader, packets: &mut PacketQueue) -> Option<Self> {
        let start = pages.position();
        let (serials, headers) = read_headers(pages, packets)?;
        let data = pages.position();
        let first_granule = read_first_granule(pages, packets, &headers);
        Some(Self {
            start,
            data,
            searched: pages.position(),
            serial: packets.serial(),
            serials,
            headers,
            first_granule,
        })
    }

    fn finish(self, last_granule: i64) -> Link {
        Link {
            start: self.start,
            data: self.data,
            serial: self.serial,
            headers: self.headers,
            was_refused: false,
            first_granule: self.first_granule,
            length: last_granule.saturating_sub(self.first_granule).max(0),
        }
    }
}

/// `_fetch_headers`: of the first Vorbis stream of those that begin here
fn read_headers(
    pages: &mut PageReader,
    packets: &mut PacketQueue,
) -> Option<(BTreeSet<u32>, Headers)> {
    let mut serials = BTreeSet::new();
    let mut first = None;
    pages.next(Search::Within(CHUNK)).ok()?;
    while pages.page().is_first() {
        let serial = pages.page().serial();
        if !serials.insert(serial) {
            return None;
        }
        if first.is_none() {
            packets.restart(serial);
            packets.add(pages.page());
            if let Some(Ok(packet)) = packets.take()
                && packet.is_first
                && Identification::is_start(packets.bytes(&packet))
            {
                first = Some(Identification::read(packets.bytes(&packet))?);
            }
        }
        pages.next(Search::Within(CHUNK)).ok()?;
        if first.is_some() && pages.page().serial() == packets.serial() {
            packets.add(pages.page());
            break;
        }
    }
    let first = first?;
    let mut has_other_start = false;
    let comments = next_header(pages, packets, &mut has_other_start)?;
    let tags = read_comments(packets.bytes(&comments))?;
    let setup = next_header(pages, packets, &mut has_other_start)?;
    let headers = Headers::new(&first, tags, packets.bytes(&setup))?;
    Some((serials, headers))
}

/// One other stream may begin between the headers.
fn next_header(
    pages: &mut PageReader,
    packets: &mut PacketQueue,
    has_other_start: &mut bool,
) -> Option<Packet> {
    loop {
        if let Some(packet) = packets.take() {
            return packet.ok();
        }
        pages.next(Search::Within(CHUNK)).ok()?;
        while pages.page().serial() != packets.serial() {
            if pages.page().is_first() && std::mem::replace(has_other_start, true) {
                return None;
            }
            pages.next(Search::Within(CHUNK)).ok()?;
        }
        packets.add(pages.page());
    }
}

/// `_initial_pcmoffset`: what the first page with a position has more than the blocks up to there
fn read_first_granule(pages: &mut PageReader, packets: &mut PacketQueue, headers: &Headers) -> i64 {
    let mut frames = 0;
    let mut last_size = None;
    while pages.next(Search::Everywhere).is_ok() && !pages.page().is_first() {
        if pages.page().serial() != packets.serial() {
            continue;
        }
        packets.add(pages.page());
        while let Some(packet) = packets.take() {
            let Ok(packet) = packet else { continue };
            if let Some(size) = headers.block_size(packets.bytes(&packet)) {
                frames += last_size.map_or(0, |last| i64::from(last / 4 + size / 4));
                last_size = Some(size);
            }
        }
        if let Some(granule) = pages.page().granule() {
            return granule.saturating_sub(frames).max(0);
        }
    }
    // The original takes this number, though nothing was cut off.
    frames
}

/// Where the first page is that does not belong to the link
fn find_next_link(pages: &mut PageReader, link: &Start, last_page: u64) -> Option<u64> {
    let (mut searched, mut end, mut next) = (link.searched, last_page, last_page);
    while searched < end {
        let middle = if end - searched < CHUNK {
            searched
        } else {
            searched.midpoint(end)
        };
        pages.seek(middle).ok()?;
        match pages.next(Search::Everywhere) {
            Ok(_) if link.serials.contains(&pages.page().serial()) => searched = pages.position(),
            Ok(position) => {
                end = middle;
                next = position;
            }
            Err(NoPage::Unreadable) => return None,
            Err(_) => end = middle,
        }
    }
    Some(next)
}

/// The granule of the last page of the stream before `end`, -1 if it has none
fn last_granule(pages: &mut PageReader, link: &Start, mut end: u64) -> Option<i64> {
    loop {
        let page = last_page(pages, end, &link.serials, link.serial)?;
        if page.serial == link.serial {
            return Some(page.granule);
        }
        end = page.position;
    }
}

struct LastPage {
    position: u64,
    serial: u32,
    granule: i64,
}

/// `_get_prev_page_serial`: the last page before `end`, in the last part of the file with a page.
/// Those of `serial` are better, but not if another link begins behind them.
///
/// The original searches for ever if there is none at all.
fn last_page(
    pages: &mut PageReader,
    end: u64,
    serials: &BTreeSet<u32>,
    serial: u32,
) -> Option<LastPage> {
    let mut start = end;
    while start > 0 {
        start = start.saturating_sub(CHUNK);
        pages.seek(start).ok()?;
        let (mut last, mut better) = (None, None);
        while pages.position() < end {
            let position = match pages.next(Search::Within(end - pages.position())) {
                Ok(position) => position,
                Err(NoPage::Unreadable) => return None,
                Err(_) => break,
            };
            let page = pages.page();
            let found = || LastPage {
                position,
                serial: page.serial(),
                granule: page.granule().unwrap_or(-1),
            };
            last = Some(found());
            if page.serial() == serial {
                better = Some(found());
            } else if !serials.contains(&page.serial()) {
                better = None;
            }
        }
        if let Some(page) = better.or(last) {
            return Some(page);
        }
    }
    None
}

/// `_get_prev_page`: goes to the last page that begins before `end`. Returns its position.
pub fn go_to_page_before(pages: &mut PageReader, end: u64) -> Option<u64> {
    let mut start = end;
    while start > 0 {
        start = start.saturating_sub(CHUNK);
        pages.seek(start).ok()?;
        let mut last = None;
        while pages.position() < end {
            match pages.next(Search::Within(end - pages.position())) {
                Ok(position) => last = Some(position),
                Err(NoPage::Unreadable) => return None,
                Err(_) => break,
            }
        }
        if let Some(position) = last {
            pages.seek(position).ok()?;
            return pages.next(Search::Within(CHUNK)).ok();
        }
    }
    None
}
