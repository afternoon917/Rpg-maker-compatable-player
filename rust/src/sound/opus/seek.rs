//! Goes to a frame of an Opus file.
//!
//! After `opusfile.c` of opusfile 0.12, by the Xiph.Org Foundation and contributors, BSD licence.

use super::head::Granule;
use super::links::{CHUNK, LARGEST_CHUNK, scale};
use super::{Fetched, OpusFile, RUN_UP, State};
use crate::sound::Broken;
use crate::sound::ogg::NoPage;

/// The part of a link in which a page is looked for
struct Range {
    start: u64,
    end: u64,
    start_granule: Granule,
    end_granule: Granule,
}

impl Range {
    fn size(&self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// Where the granule could be. Rather too early, since pages are only found forwards.
    fn guess(&self, target: Granule) -> u64 {
        let frames = |granule: Granule| granule.minus(self.start_granule).unwrap_or(0);
        let size = self.size() as i64;
        let ahead = scale(frames(target), frames(self.end_granule), size);
        (ahead as u64).saturating_sub(CHUNK)
    }
}

/// The last page that ends before the target
struct Best {
    granule: Granule,
    /// Where one has to read from to get the packets behind it. This is its start if a packet
    /// goes on there.
    start: u64,
    end: u64,
}

impl OpusFile {
    /// `op_pcm_seek`. If there is no such frame, nothing happens.
    pub(super) fn go_to_frame(&mut self, frame: i64) -> Result<(), Broken> {
        /// 90 milliseconds. A jump leaves out hardly less.
        const NEAR: i64 = 4320;
        if frame < 0 {
            return Err(Broken);
        }
        let index = self
            .links
            .partition_point(|link| link.frames_before <= frame);
        let index = index.saturating_sub(1);
        let link = &self.links[index];
        let frame = frame - link.frames_before;
        if frame >= link.frames() {
            return Err(Broken);
        }
        let (first, pre_skip) = (link.first_granule, link.head.pre_skip());
        let frame = frame + pre_skip;
        let target = first.plus(frame).ok_or(Broken)?;
        if index == self.link
            && self.state == State::Ready
            && let Some(granule) = self.granule
            && let Some(position) = granule.plus(-self.waiting())
            && let Some(left_out @ 0..NEAR) = target.minus(position)
        {
            self.left_out = left_out;
            return Ok(());
        }
        self.go_to_page_before(target, index)?;

        let skipped = if frame <= pre_skip {
            0
        } else {
            (frame - RUN_UP).max(0)
        };
        loop {
            while let Some(packet) = self.packets.get(self.next_packet) {
                if packet.granule.minus(first).is_some_and(|end| end > skipped) {
                    break;
                }
                self.granule = Some(packet.granule);
                self.next_packet += 1;
            }
            if self.next_packet < self.packets.len() {
                break;
            }
            if self.fetch(None, true)? == Fetched::End {
                return Err(Broken);
            }
        }
        let start = self.granule.and_then(|granule| granule.minus(first));
        let start = start.filter(|&start| start <= skipped).ok_or(Broken)?;
        let left_out = frame.checked_sub(start).ok_or(Broken)?;
        if left_out >= i64::from(i32::MAX) {
            return Err(Broken);
        }
        self.left_out = left_out;
        Ok(())
    }

    /// `op_pcm_seek_page`: goes to the last page of the link that ends 80 milliseconds before
    /// the target, and takes the packets of the next one.
    fn go_to_page_before(&mut self, target: Granule, index: usize) -> Result<(), Broken> {
        let link = &self.links[index];
        let first = link.first_granule;
        let target = target
            .plus(-RUN_UP)
            .map_or(first, |target| target.max(first));
        let last_page = link.last_page;
        let mut range = Range {
            start: link.data,
            end: last_page,
            start_granule: first,
            end_granule: link.last_granule,
        };
        let mut best = Best {
            granule: first,
            start: link.data,
            end: link.data,
        };
        // Whether `queue` has the start of a packet that goes on behind the page read last
        let mut has_start = false;
        if first
            .plus(link.head.pre_skip())
            .is_some_and(|heard| target < heard)
        {
            range.end = range.start;
        } else if index == self.link && self.state == State::Ready {
            if self.has_packet_after(target, &range) {
                self.next_packet = 0;
                self.waiting_end = 0;
                self.granule = self.start_of_page();
                self.state = State::InLink;
                return self.prepare_decoder();
            }
            if let Some(current) = self.narrow(&mut range, target) {
                best = current;
                has_start = true;
            }
        }
        self.leave_link();
        if has_start {
            self.link = index;
            self.state = State::InLink;
        } else {
            self.enter(index);
        }
        let page = self.find_page(target, range, &mut best, &mut has_start)?;
        let page = if has_start {
            page
        } else {
            self.go_to_best(&best, last_page, page)?
        };
        self.granule = Some(best.granule);
        self.page = Some(best.start);
        let is_found = self.fetch(page, true)? == Fetched::Packets && self.granule <= Some(target);
        is_found.then_some(()).ok_or(Broken)
    }

    /// The granule before the first packet that was taken from the current page
    fn start_of_page(&self) -> Option<Granule> {
        let packet = self.packets.first()?;
        packet.granule.plus(-packet.frames)
    }

    /// The granule behind the current page, if it can be of use for a search in the range
    fn end_of_page(&self, range: &Range) -> Option<Granule> {
        let granule = self.packets.last()?.granule;
        let is_fine = self.pages.position() <= range.end
            && (range.start_granule < granule && granule < range.end_granule);
        is_fine.then_some(granule)
    }

    /// The target is on the current page. Short music is repeated like this without any search.
    fn has_packet_after(&self, target: Granule, range: &Range) -> bool {
        self.end_of_page(range).is_some_and(|end| end >= target)
            && self.start_of_page().is_some_and(|start| start <= target)
    }

    /// Uses the current page to make the range smaller. If it is before the target, it is the
    /// best one until now.
    fn narrow(&self, range: &mut Range, target: Granule) -> Option<Best> {
        /// Two minutes
        const NEAR: i64 = 5_760_000;
        let granule = self.end_of_page(range)?;
        let position = self.pages.position();
        let frames = granule.minus(target)?;
        let before = position.saturating_sub(range.start);
        if frames >= 0 {
            if before <= range.size() / 2 || frames < NEAR {
                range.end = position;
                range.end_granule = granule;
            }
            return None;
        }
        if before < range.size() / 2 && frames <= -NEAR {
            return None;
        }
        range.start = position;
        range.start_granule = granule;
        let page = self.page.filter(|_| self.queue.has_rest());
        Some(Best {
            granule,
            start: page.unwrap_or(position),
            end: position,
        })
    }

    /// The search of `op_pcm_seek_page`. Returns the position of the page that comes next, if it
    /// has already been read.
    fn find_page(
        &mut self,
        target: Granule,
        mut range: Range,
        best: &mut Best,
        has_start: &mut bool,
    ) -> Result<Option<u64>, Broken> {
        /// Pages are read one after another if the target is as near as this.
        const NEAR: i64 = 48000;
        let serial = self.links[self.link].serial;
        let mut page_read = None;
        let mut limit = range.end;
        // If the range does not get small fast enough, the guesses are bad.
        let mut last_sizes = [range.size(); 3];
        let mut is_guess_bad = false;
        while range.start < range.end {
            let mut middle = range.start;
            if range.size() >= CHUNK {
                last_sizes = [last_sizes[1] / 2, last_sizes[2] / 2, range.size() / 2];
                let ahead = if is_guess_bad {
                    range.size() / 2
                } else {
                    range.guess(target)
                };
                if ahead >= CHUNK {
                    middle += ahead;
                }
                is_guess_bad = false;
            }
            if middle != self.pages.position() {
                self.forget_start(has_start);
                page_read = None;
                self.pages.seek(middle).map_err(|_| Broken)?;
            }
            let mut chunk = CHUNK;
            let mut next_limit = limit;
            while range.start < range.end {
                let position = match self.pages.next_before(limit) {
                    Ok(position) => position,
                    Err(NoPage::OutOfRange) => {
                        page_read = None;
                        if middle <= range.start + 1 {
                            range.end = range.start;
                        } else {
                            self.forget_start(has_start);
                            middle = middle.saturating_sub(chunk).max(range.start);
                            self.pages.seek(middle).map_err(|_| Broken)?;
                            chunk = (2 * chunk).min(LARGEST_CHUNK);
                            limit = next_limit;
                        }
                        continue;
                    }
                    Err(_) => return Err(Broken),
                };
                page_read = Some(position);
                next_limit = next_limit.min(position);
                let page = self.pages.page();
                if page.serial() != serial {
                    continue;
                }
                let has_packets = page.packet_count() > 0;
                let granule = page.granule().filter(|_| has_packets);
                let Some(granule) = granule.and_then(Granule::new) else {
                    if *has_start && !has_packets {
                        self.queue.add(page);
                    } else {
                        self.forget_start(has_start);
                    }
                    continue;
                };
                if granule < target {
                    range.start = self.pages.position();
                    if granule < range.start_granule || range.end_granule < granule {
                        break;
                    }
                    range.start_granule = granule;
                    let goes_on = page.is_open();
                    *best = Best {
                        granule,
                        start: if goes_on { position } else { range.start },
                        end: range.start,
                    };
                    self.forget_start(has_start);
                    if goes_on {
                        self.add_start_of_packet();
                    }
                    *has_start = true;
                    if target.minus(granule).is_none_or(|frames| frames > NEAR) {
                        break;
                    }
                    middle = range.start;
                } else if middle <= range.start + 1 {
                    range.end = range.start;
                } else {
                    range.end = middle;
                    limit = next_limit;
                    is_guess_bad = range.size() > last_sizes[0] * 2;
                    if range.start_granule <= granule && granule < range.end_granule {
                        range.end_granule = granule;
                    }
                    break;
                }
            }
        }
        Ok(page_read)
    }

    fn forget_start(&mut self, has_start: &mut bool) {
        if std::mem::take(has_start) {
            self.queue.restart(self.queue.serial());
        }
    }

    /// `op_buffer_continued_data`: only the packet that goes on behind the page read last is kept.
    fn add_start_of_packet(&mut self) {
        self.queue.add(self.pages.page());
        while self.queue.take().is_some() {}
    }

    /// Goes back to where the sound goes on behind the best page. `page` is the position of the
    /// page read last and is returned if the sound goes on there.
    fn go_to_best(
        &mut self,
        best: &Best,
        last_page: u64,
        page: Option<u64>,
    ) -> Result<Option<u64>, Broken> {
        let is_read = page == Some(best.start);
        if !is_read {
            self.pages.seek(best.start).map_err(|_| Broken)?;
        }
        if best.start == best.end {
            return Ok(page.filter(|_| is_read));
        }
        if !is_read && self.pages.next_before(last_page).ok() != Some(best.start) {
            return Err(Broken);
        }
        self.add_start_of_packet();
        Ok(None)
    }
}
