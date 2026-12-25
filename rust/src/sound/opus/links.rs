//! Finds the streams of a file. Several ones behind each other make a "chain" with its links.
//!
//! After `opusfile.c` of opusfile 0.12, by the Xiph.Org Foundation and contributors, BSD licence.
//!
//! Only the guesses where the next link could begin are different from those for Vorbis, but
//! what is found in a damaged file can depend on them.

use std::collections::BTreeSet;

use super::head::{Granule, Head, NoHead, read_tags};
use super::packets::{SoundPacket, collect, stamp_last_page, stamp_page};
use crate::sound::ogg::loops::LoopTags;
use crate::sound::ogg::{NoPage, PacketQueue, PageReader, Search};

/// The size of the first step of a search, which is more than a page has
pub const CHUNK: u64 = 65536;
/// Later steps are larger, up to this size.
pub const LARGEST_CHUNK: u64 = 1 << 20;
const LARGEST_PAGE: u64 = 65307;

/// A stream of sound in the file
pub struct Link {
    /// Where its first page is
    pub start: u64,
    /// Where the first one behind the headers is
    pub data: u64,
    /// The last page with a granule
    pub last_page: u64,
    pub serial: u32,
    pub head: Head,
    pub tags: LoopTags,
    pub first_granule: Granule,
    pub last_granule: Granule,
    /// Of all links before it
    pub frames_before: i64,
}

impl Link {
    /// Frames that are heard
    pub fn frames(&self) -> i64 {
        let frames = self.last_granule.minus(self.first_granule);
        frames.map_or(0, |frames| frames - self.head.pre_skip())
    }
}

/// The file as [`read`] leaves it
pub struct Chain {
    /// At least one
    pub links: Vec<Link>,
    /// Behind the last page
    pub end: u64,
    /// The first packets of the first link
    pub packets: Vec<SoundPacket>,
    /// The page with them
    pub page: Option<u64>,
}

/// `op_open1` and `op_open_seekable2`. Afterwards `pages` and `packets` are behind the first page
/// with sound.
pub fn read(pages: &mut PageReader, queue: &mut PacketQueue) -> Option<Chain> {
    let mut start = Start::read(pages, queue)?;
    start.start = 0;
    let first = read_first_page(pages, queue, &start.head, None)?;
    let position = pages.position();

    let file_size = pages.seek_to_end().ok()?;
    if file_size < start.data {
        return None;
    }
    let last = last_page(pages, file_size, &start)?;
    let end = last.end;
    if end < start.data {
        return None;
    }
    let granules = first.granules;
    let links = read_links(pages, start, granules, last)?;
    pages.seek(position).ok()?;
    Some(Chain {
        links,
        end,
        packets: first.packets,
        page: first.position,
    })
}

/// What the headers of a link tell
struct Start {
    start: u64,
    data: u64,
    serial: u32,
    /// All streams that begin there
    serials: BTreeSet<u32>,
    head: Head,
    tags: LoopTags,
}

impl Start {
    /// `op_fetch_headers`: of the first Opus stream of those that begin here
    fn read(pages: &mut PageReader, queue: &mut PacketQueue) -> Option<Self> {
        let mut serials = BTreeSet::new();
        let mut head = None;
        let start = next_near(pages)?;
        while pages.page().is_first() {
            let serial = pages.page().serial();
            if !serials.insert(serial) {
                return None;
            }
            if head.is_none() {
                queue.restart(serial);
                queue.add(pages.page());
                if let Some(Ok(packet)) = queue.take() {
                    head = match Head::read(queue.bytes(&packet)) {
                        Ok(head) => Some(head),
                        Err(NoHead::OtherFormat) => None,
                        Err(NoHead::Damaged) => return None,
                    };
                }
            }
            next_near(pages)?;
        }
        let head = head?;
        queue.add(pages.page());
        let packet = loop {
            if let Some(packet) = queue.take() {
                break packet.ok()?;
            }
            next_near(pages)?;
            if pages.page().serial() == queue.serial() {
                queue.add(pages.page());
            } else if pages.page().is_first() {
                return None;
            }
        };
        let tags = read_tags(queue.bytes(&packet))?;
        // The sound has to begin on another page.
        if queue.take().is_some() || pages.page().is_open() {
            return None;
        }
        Some(Self {
            start,
            data: pages.position(),
            serial: queue.serial(),
            serials,
            head,
            tags,
        })
    }

    fn finish(self, first: Granule, last: LinkEnd, frames_before: i64) -> Link {
        Link {
            start: self.start,
            data: self.data,
            last_page: last.position,
            serial: self.serial,
            head: self.head,
            tags: self.tags,
            first_granule: first,
            last_granule: last.granule,
            frames_before,
        }
    }
}

fn next_near(pages: &mut PageReader) -> Option<u64> {
    pages.next_before(pages.position() + CHUNK).ok()
}

/// The next page before `end`, or before the end of the file. A failure only for files that
/// cannot be read or that are shorter than they were.
fn next_page(pages: &mut PageReader, end: Option<u64>) -> Option<Option<u64>> {
    let result = match end {
        Some(end) => pages.next_before(end),
        None => pages.next(Search::Everywhere),
    };
    match result {
        Ok(position) => Some(Some(position)),
        Err(NoPage::OutOfRange) => Some(None),
        Err(NoPage::EndOfFile) if end.is_none() => Some(None),
        Err(_) => None,
    }
}

/// The first page of a link with packets that end there
struct FirstPage {
    /// Granule before its packets. `None` if the link has no such page.
    granules: Option<Granule>,
    packets: Vec<SoundPacket>,
    position: Option<u64>,
}

/// `op_find_initial_pcm_offset`
fn read_first_page(
    pages: &mut PageReader,
    queue: &mut PacketQueue,
    head: &Head,
    end: Option<u64>,
) -> Option<FirstPage> {
    let mut packets = Vec::new();
    let (position, page) = loop {
        let position = next_page(pages, end)?.filter(|_| !pages.page().is_first());
        let Some(position) = position else {
            // There is nothing that could be left out at the start.
            return (head.pre_skip == 0).then_some(FirstPage {
                granules: None,
                packets,
                position: None,
            });
        };
        if pages.page().serial() != queue.serial() {
            continue;
        }
        queue.add(pages.page());
        let page = loop {
            if let Ok(page) = collect(queue, &mut packets) {
                break page;
            }
        };
        if !packets.is_empty() {
            break (position, page);
        }
    };
    let end = page.granule?;
    let start = match end.plus(-page.frames) {
        Some(start) => start,
        // The sound can end within its only page.
        None if page.is_last && Granule::ZERO.plus(head.pre_skip()) <= Some(end) => Granule::ZERO,
        None => return None,
    };
    if page.is_last {
        stamp_last_page(&mut packets, start, end);
    } else {
        stamp_page(&mut packets, &page, end);
    }
    Some(FirstPage {
        granules: Some(start),
        packets,
        position: Some(position),
    })
}

/// A page that was found when the end of a link was looked for: `OpusSeekRecord`
#[derive(Clone, Copy)]
struct Record {
    /// Who reads from there on finds the page as the next one.
    search_start: u64,
    position: u64,
    end: u64,
    serial: u32,
    granule: Option<Granule>,
}

impl Record {
    /// Of the page read last
    fn new(pages: &PageReader, search_start: u64, position: u64) -> Self {
        Self {
            search_start,
            position,
            end: pages.position(),
            serial: pages.page().serial(),
            granule: pages.page().granule().and_then(Granule::new),
        }
    }
}

/// Goes back through the file in larger and larger steps until `search` finds something in one
/// of them. It gets the end of the step and tells also whether it is of use to go on.
fn search_back<T>(
    pages: &mut PageReader,
    end: u64,
    mut search: impl FnMut(&mut PageReader, u64) -> Option<(Option<T>, bool)>,
) -> Option<T> {
    let (mut start, mut step_end, mut chunk) = (end, end, CHUNK);
    loop {
        start = start.saturating_sub(chunk);
        pages.seek(start).ok()?;
        let (found, is_over) = search(pages, step_end)?;
        if found.is_some() {
            return found;
        }
        if is_over || start == 0 {
            return None;
        }
        chunk = (2 * chunk).min(LARGEST_CHUNK);
        // A page can begin in this step and end in the last one.
        step_end = (start + LARGEST_PAGE - 1).min(end);
    }
}

/// `op_get_prev_page_serial`: the last page before `end`, in the last part of the file with a
/// page. Those of the link are better, but not if another link begins behind them.
fn last_page(pages: &mut PageReader, end: u64, link: &Start) -> Option<Record> {
    search_back(pages, end, |pages, end| {
        let mut search_start = pages.position();
        let (mut last, mut better) = (None, None);
        while pages.position() < end {
            let Some(position) = next_page(pages, Some(end))? else {
                break;
            };
            let record = Record::new(pages, search_start, position);
            last = Some(record);
            if record.serial == link.serial {
                better = Some(record);
            }
            if !link.serials.contains(&record.serial) {
                better = None;
            }
            search_start = position + 1;
        }
        Some((better.or(last), false))
    })
}

/// The last page with a granule of a link
#[derive(Clone, Copy)]
struct LinkEnd {
    position: u64,
    granule: Granule,
}

/// `op_get_last_page`: goes back from `end` not further than to another link.
fn last_page_with_granule(pages: &mut PageReader, end: u64, link: &Start) -> Option<LinkEnd> {
    search_back(pages, end, |pages, end| {
        let (mut last, mut is_other_link) = (None, false);
        while pages.position() < end {
            let Some(position) = next_page(pages, Some(end))? else {
                break;
            };
            let page = pages.page();
            if page.serial() == link.serial {
                if let Some(granule) = page.granule().and_then(Granule::new) {
                    last = Some(LinkEnd { position, granule });
                }
            } else if !link.serials.contains(&page.serial()) {
                is_other_link = true;
            }
        }
        Some((last, is_other_link))
    })
}

/// `op_bisect_forward_serialno`. `first_granule` is that of the first link, `last_page` the last
/// one of the file.
fn read_links(
    pages: &mut PageReader,
    start: Start,
    first_granule: Option<Granule>,
    last_page: Record,
) -> Option<Vec<Link>> {
    const MOST_RECORDS: usize = 64;
    let mut links = Vec::<Link>::new();
    let mut queue = PacketQueue::new(0);
    let (mut link, mut first_granule) = (start, first_granule);
    let mut frames_before = 0;
    let mut searched = link.data;
    // Pages behind the current link, the nearest one at the end
    let mut records = vec![last_page];
    loop {
        let is_own = |record: &Record| link.serials.contains(&record.serial);
        let count = records.iter().position(is_own).unwrap_or(records.len());
        if count == 0 {
            break;
        }
        let nearest = records[count - 1];
        let (mut end_searched, mut next) = (nearest.search_start, nearest.position);
        let mut link_end = None;
        if let Some(own) = records.get(count) {
            searched = own.end;
            if own.serial == link.serial {
                link_end = known_end(own);
            }
        }
        records.truncate(count);
        let mut guess = guess_by_size(&links, &link, searched, end_searched);
        while searched < end_searched {
            let mut middle = guess.unwrap_or(searched.midpoint(end_searched));
            if middle < searched + CHUNK {
                middle = searched;
            } else {
                // There can be a later page in what is left out.
                link_end = None;
            }
            pages.seek(middle).ok()?;
            let limit = records.last()?.position;
            let mut bias = 0;
            match next_page(pages, Some(limit))? {
                None => end_searched = middle,
                Some(position) => {
                    let record = Record::new(pages, middle, position);
                    if link.serials.contains(&record.serial) {
                        searched = pages.position();
                        bias = CHUNK;
                        if record.serial == link.serial {
                            link_end = known_end(&record);
                        }
                    } else {
                        end_searched = middle;
                        next = position;
                        if records.len() < MOST_RECORDS {
                            records.push(record);
                        }
                    }
                }
            }
            guess = guess_by_granules(&records, searched, end_searched, bias);
        }
        let end = end_of_link(pages, &link, first_granule, link_end, next)?;
        let link_before = link.finish(first_granule.unwrap_or(Granule::ZERO), end, frames_before);
        frames_before = frames_before.checked_add(link_before.frames())?;
        links.push(link_before);

        pages.seek(next).ok()?;
        link = Start::read(pages, &mut queue)?;
        let first = read_first_page(pages, &mut queue, &link.head, Some(last_page.end))?;
        first_granule = first.granules;
        searched = pages.position();
    }
    let last_end = known_end(&last_page).filter(|_| last_page.serial == link.serial);
    let end = end_of_link(pages, &link, first_granule, last_end, last_page.position)?;
    let link = link.finish(first_granule.unwrap_or(Granule::ZERO), end, frames_before);
    frames_before.checked_add(link.frames())?;
    links.push(link);
    Some(links)
}

fn known_end(record: &Record) -> Option<LinkEnd> {
    let position = record.position;
    let granule = record.granule?;
    Some(LinkEnd { position, granule })
}

/// `op_find_final_pcm_offset`. If `known` is not known, it is searched back from `next`.
fn end_of_link(
    pages: &mut PageReader,
    link: &Start,
    first_granule: Option<Granule>,
    known: Option<LinkEnd>,
    next: u64,
) -> Option<LinkEnd> {
    let Some(first_granule) = first_granule else {
        return Some(LinkEnd {
            position: link.data,
            granule: Granule::ZERO,
        });
    };
    let end = match known {
        Some(end) => end,
        None => last_page_with_granule(pages, next, link)?,
    };
    let frames = end.granule.minus(first_granule)?;
    (end.position >= link.data && frames >= link.head.pre_skip()).then_some(end)
}

/// If there are links already, the next one is perhaps as long as they are on average. This is
/// tried first, with twice the length.
fn guess_by_size(links: &[Link], link: &Start, searched: u64, end_searched: u64) -> Option<u64> {
    let size = link.start.checked_div(links.len() as u64)?;
    let guess = link.start + size;
    let is_in_range = guess > searched && guess + CHUNK < end_searched;
    let has_more_room = guess + size + CHUNK < end_searched;
    is_in_range.then_some(if has_more_room { guess + size } else { guess })
}

/// `op_predict_link_start`: from two pages of a later link, as if its granules begin with 0
fn guess_by_granules(
    records: &[Record],
    searched: u64,
    end_searched: u64,
    bias: u64,
) -> Option<u64> {
    const LEAST_DISTANCE: i64 = 48000;
    let [searched, end_searched, bias] = [searched, end_searched, bias].map(u64::cast_signed);
    let end = end_searched - CHUNK as i64;
    if searched >= end {
        return None;
    }
    let mut best = end;
    for (index, first) in records.iter().enumerate() {
        let Some(first_granule) = first.granule.and_then(Granule::as_signed) else {
            continue;
        };
        for second in records[..index].iter().rev() {
            let Some(granule) = second.granule.and_then(Granule::as_signed) else {
                continue;
            };
            let frames = granule - first_granule;
            if frames < LEAST_DISTANCE || second.serial != first.serial {
                continue;
            }
            let position = second.position as i64;
            let size = position - first.position as i64;
            let count = granule / frames;
            if count > 0 && (position - searched) / count < size {
                continue;
            }
            let rest = scale(granule - count * frames, frames, size);
            let guess = position - count * size - rest + bias;
            if guess >= searched {
                best = best.min(guess);
                break;
            }
        }
    }
    (best < end).then_some(best as u64)
}

/// `op_rescale64`: about `value * to / from`. Some of its results are far off, which is why they
/// are not calculated in another way.
pub fn scale(mut value: i64, from: i64, to: i64) -> i64 {
    if value >= from {
        return to;
    }
    if value <= 0 {
        return 0;
    }
    let mut result = 0;
    let mut digits = 0u64;
    for _ in 0..63 {
        let is_set = value >= from >> 1;
        value = if is_set {
            value - (from - value)
        } else {
            2 * value
        };
        digits = digits << 1 | u64::from(is_set);
    }
    for digit in 0..63 {
        result = if digits >> digit & 1 == 1 {
            (result & to & 1) + (result >> 1) + (to >> 1)
        } else {
            result >> 1
        };
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_scaled() {
        assert_eq!(
            [-5, 0, 100, 101].map(|value| scale(value, 100, 7)),
            [0, 0, 7, 7]
        );
        assert_eq!([25, 50].map(|value| scale(value, 100, 1000)), [250, 500]);
        // One would expect 990 and 495.
        assert_eq!((scale(99, 100, 1000), scale(50, 101, 1000)), (989, 500));
        assert_eq!(scale(i64::MAX / 2, i64::MAX, i64::MAX), i64::MAX / 2);
    }

    fn record(position: u64, serial: u32, granule: i64) -> Record {
        Record {
            search_start: position,
            position,
            end: position + 4000,
            serial,
            granule: Granule::new(granule),
        }
    }

    #[test]
    fn next_link_is_guessed_from_two_pages() {
        let records = [
            record(9_000_000, 5, 960_000),
            record(8_000_000, 5, 480_000),
            record(6_000_000, 6, 480_000),
        ];
        let guess = |records| guess_by_granules(records, 1_000_000, 8_000_000, 0);
        assert_eq!(guess(&records), Some(7_000_000));
        assert_eq!(guess(&records[1..]), None);
        assert_eq!(guess_by_granules(&records, 7_100_000, 8_000_000, 0), None);
    }
}
