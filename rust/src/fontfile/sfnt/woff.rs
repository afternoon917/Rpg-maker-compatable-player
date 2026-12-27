//! WOFF 1: a font for web pages with packed tables (`woff_open_font`). WOFF 2 needs Brotli, which
//! the original program is built without.

use super::read::{size_at, tag_at, u16_at};
use flate2::{Decompress, FlushDecompress, Status};

const HEADER_SIZE: usize = 44;
const ENTRY_SIZE: usize = 20;

/// The largest font that is unpacked
const MAX_SIZE: usize = 0x400_0000;

struct Entry<'a> {
    /// Tag and checksum stay as they are.
    tag: [u8; 4],
    checksum: &'a [u8],
    start: usize,
    packed: usize,
    size: usize,
    /// Where the table is in the unpacked font
    place: usize,
}

/// The font without packing. `None` if FreeType refuses it: it wants the tables without gaps.
pub fn unpack(file: &[u8]) -> Option<Vec<u8>> {
    let field = |at| size_at(file, at);
    let count = usize::from(u16_at(file, 12)?);
    let flavor = tag_at(file, 4)?;
    let total = field(16)?;
    let first = HEADER_SIZE + count * ENTRY_SIZE;
    let first_place = 12 + count * 16;
    let [meta, meta_packed, meta_size] = [field(24)?, field(28)?, field(32)?];
    let [private, private_size] = [field(36)?, field(40)?];
    if &flavor == b"wOFF" || &flavor == b"ttcf" {
        return None;
    }
    let is_wrong = field(8)? != file.len()
        || !(1..=0xfff).contains(&count)
        || first >= file.len()
        || first_place >= total
        || total % 4 != 0
        || (meta == 0 && (meta_packed != 0 || meta_size != 0))
        || (meta_packed != 0 && meta_size == 0)
        || (private == 0 && private_size != 0);
    if is_wrong {
        return None;
    }

    let mut entries = read_entries(file, count)?;
    let (mut at, end) = place(&mut entries, first, first_place, (file.len(), total))?;
    if meta != 0 {
        if meta != at || meta.saturating_add(meta_packed) > file.len() {
            return None;
        }
        at += meta_packed;
    }
    if private != 0 {
        at = at.next_multiple_of(4);
        if private != at || private.saturating_add(private_size) > file.len() {
            return None;
        }
        at += private_size;
    }
    if end > MAX_SIZE || end >> 6 > at || end != total || at != file.len() {
        return None;
    }

    let mut font = Vec::with_capacity(total);
    let steps = count.ilog2();
    let range = 16 << steps;
    font.extend_from_slice(&flavor);
    for value in [count as u32, range, steps, count as u32 * 16 - range] {
        font.extend_from_slice(&(value as u16).to_be_bytes());
    }
    entries.sort_by_key(|entry| entry.tag);
    for entry in &entries {
        font.extend_from_slice(&entry.tag);
        font.extend_from_slice(entry.checksum);
        font.extend_from_slice(&(entry.place as u32).to_be_bytes());
        font.extend_from_slice(&(entry.size as u32).to_be_bytes());
    }
    font.resize(total, 0);
    for entry in &entries {
        // Sic: an empty table must not be at the end of the file.
        file.get(entry.start)?;
        let packed = file.get(entry.start..entry.start + entry.packed)?;
        let table = font.get_mut(entry.place..entry.place + entry.size)?;
        if entry.packed == entry.size {
            table.copy_from_slice(packed);
        } else {
            inflate(packed, table)?;
        }
    }
    Some(font)
}

fn read_entries(file: &[u8], count: usize) -> Option<Vec<Entry<'_>>> {
    let list = file.get(HEADER_SIZE..HEADER_SIZE + count * ENTRY_SIZE)?;
    let mut entries = Vec::with_capacity(count);
    let mut last = [0; 4];
    for entry in list.chunks_exact(ENTRY_SIZE) {
        let tag = tag_at(entry, 0)?;
        if tag <= last {
            return None;
        }
        last = tag;
        entries.push(Entry {
            tag,
            checksum: entry.get(16..20)?,
            start: size_at(entry, 4)?,
            packed: size_at(entry, 8)?,
            size: size_at(entry, 12)?,
            place: 0,
        });
    }
    Some(entries)
}

/// Checks that the tables follow each other and gives each its place. Returns the ends in the
/// packed and in the unpacked font.
fn place(
    entries: &mut [Entry],
    mut at: usize,
    mut place: usize,
    (file_size, total): (usize, usize),
) -> Option<(usize, usize)> {
    entries.sort_by_key(|entry| entry.start);
    for entry in entries {
        let is_wrong = entry.start != at
            || entry.start.saturating_add(entry.packed) > file_size
            || place.saturating_add(entry.size) > total
            || entry.packed > entry.size;
        if is_wrong {
            return None;
        }
        entry.place = place;
        at += entry.packed.next_multiple_of(4);
        place += entry.size.next_multiple_of(4);
    }
    Some((at, place))
}

/// `FT_Gzip_Uncompress`: the result must have exactly the size of `table`.
fn inflate(packed: &[u8], table: &mut [u8]) -> Option<()> {
    let is_gzip = packed.starts_with(&[0x1f, 0x8b]);
    if is_gzip {
        return inflate_gzip(packed, table);
    }
    let mut zlib = Decompress::new(true);
    let status = zlib.decompress(packed, table, FlushDecompress::Finish);
    let is_whole = status.ok()? == Status::StreamEnd && zlib.total_out() == table.len() as u64;
    is_whole.then_some(())
}

/// zlib is asked to accept both forms (`MAX_WBITS + 32`).
fn inflate_gzip(packed: &[u8], table: &mut [u8]) -> Option<()> {
    use std::io::Read;
    let mut reader = flate2::bufread::GzDecoder::new(packed);
    reader.read_exact(table).ok()?;
    // Reads the checksum behind the data
    (reader.read(&mut [0]).ok()? == 0).then_some(())
}

/// If this is a file packed by gzip that has the size `size` when it is unpacked
pub fn is_gzip(packed: &[u8], size: u32) -> bool {
    use std::io::Read;
    let reader = flate2::bufread::GzDecoder::new(packed);
    let count = std::io::copy(&mut reader.take(u64::from(size) + 1), &mut std::io::sink());
    count.is_ok_and(|count| count == u64::from(size))
}
