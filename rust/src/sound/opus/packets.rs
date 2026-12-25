//! The packets of a page and which part of the sound they are.
//!
//! After `opusfile.c` of opusfile 0.12, by the Xiph.Org Foundation and contributors, BSD licence.

use super::head::{Granule, frames_of_packet};
use crate::sound::ogg::{Gap, Packet, PacketQueue};

/// A packet that can be decoded
pub struct SoundPacket {
    pub packet: Packet,
    pub frames: i64,
    /// Position in the sound after it
    pub granule: Granule,
    /// The sound ends at its granule. What it has more is not heard.
    pub is_last: bool,
}

/// What is known of a page of which the packets have been taken
#[derive(Default)]
pub struct PageEnd {
    pub frames: i64,
    pub granule: Option<Granule>,
    pub is_last: bool,
}

/// `op_collect_audio_packets`: takes all packets. Their granules are not known yet.
pub fn collect(queue: &mut PacketQueue, packets: &mut Vec<SoundPacket>) -> Result<PageEnd, Gap> {
    packets.clear();
    let mut end = PageEnd::default();
    while let Some(packet) = queue.take() {
        let packet = packet?;
        let frames = frames_of_packet(queue.bytes(&packet)).map(i64::from);
        if frames.is_some() || !packets.is_empty() {
            end.granule = packet.granule.and_then(Granule::new);
        }
        // Packets without sound are left out.
        if let Some(frames) = frames {
            end.frames += frames;
            end.is_last = packet.is_last;
            packets.push(SoundPacket {
                frames,
                granule: Granule::ZERO,
                is_last: packet.is_last,
                packet,
            });
        }
    }
    Ok(end)
}

/// Counts the granules from `start`. The sound ends at `end`, which can be before the end of the
/// packets.
pub fn stamp_last_page(packets: &mut Vec<SoundPacket>, start: Granule, end: Granule) {
    let mut last = start;
    let mut needs = |packet: &mut SoundPacket| {
        let rest = end.minus(last).unwrap_or(i64::MAX);
        let extra = packet.frames.saturating_sub(rest);
        if extra > packet.frames {
            return false;
        }
        if extra > 0 {
            last = end;
            packet.is_last = true;
        } else {
            last = last.plus(packet.frames).unwrap_or(end);
        }
        packet.granule = last;
        true
    };
    let trimmed = packets.iter_mut().position(|packet| !needs(packet));
    packets.truncate(trimmed.unwrap_or(packets.len()));
}

/// Counts the granules back from the end of the page. None is below 0.
pub fn stamp_page(packets: &mut [SoundPacket], page: &PageEnd, end: Granule) {
    let mut rest = page.frames;
    for packet in packets {
        let start = end.plus(-rest).unwrap_or(Granule::ZERO);
        packet.granule = start.plus(packet.frames).unwrap_or(end);
        rest -= packet.frames;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::ogg::Search;
    use crate::sound::ogg::tests::{LAST, page, reader};

    /// Collects packets of 20 milliseconds with a flag for the last page.
    fn packets(count: usize, flags: u8) -> (Vec<SoundPacket>, PageEnd) {
        let page = page(1, 0, flags, 5000, &vec![&[0xf8, 0][..]; count]);
        let mut pages = reader(page);
        pages.next(Search::Everywhere).unwrap();
        let mut queue = PacketQueue::new(1);
        queue.add(pages.page());
        let mut packets = Vec::new();
        let end = collect(&mut queue, &mut packets).unwrap();
        (packets, end)
    }

    fn granules(packets: &[SoundPacket]) -> Vec<(i64, bool)> {
        let granules = packets.iter();
        let granules = granules.map(|packet| (packet.granule.as_signed().unwrap(), packet.is_last));
        granules.collect()
    }

    #[test]
    fn granules_are_counted_back() {
        let (mut packets, end) = packets(3, 0);
        assert_eq!((end.frames, end.granule), (2880, Granule::new(5000)));
        stamp_page(&mut packets, &end, Granule::new(5000).unwrap());
        let expected = [(3080, false), (4040, false), (5000, false)];
        assert_eq!(granules(&packets), expected);
        stamp_page(&mut packets, &end, Granule::new(1000).unwrap());
        assert_eq!(
            granules(&packets),
            [(960, false), (960, false), (1000, false)]
        );
    }

    #[test]
    fn last_page_ends_in_a_packet() {
        let stamped = |start, end| {
            let mut packets = packets(3, LAST).0;
            let granule = |number| Granule::new(number).unwrap();
            stamp_last_page(&mut packets, granule(start), granule(end));
            granules(&packets)
        };
        assert_eq!(
            stamped(0, 2880),
            [(960, false), (1920, false), (2880, true)]
        );
        assert_eq!(stamped(0, 1000), [(960, false), (1000, true), (1000, true)]);
        assert_eq!(stamped(500, 400), []);
    }

    #[test]
    fn packets_without_sound_are_left_out() {
        let page = page(1, 0, 0, 5000, &[&[], &[0xf8], &[0xfb, 0]]);
        let mut pages = reader(page);
        pages.next(Search::Everywhere).unwrap();
        let mut queue = PacketQueue::new(1);
        queue.add(pages.page());
        let mut packets = Vec::new();
        let end = collect(&mut queue, &mut packets).unwrap();
        assert_eq!((packets.len(), end.frames), (1, 960));
        assert_eq!(end.granule, Granule::new(5000));
    }
}
