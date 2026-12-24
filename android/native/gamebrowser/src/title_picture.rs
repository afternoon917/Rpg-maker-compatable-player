//! The picture of a game in the list: its title picture.

use std::io::{Read, Write};

use easyrpg::files::{GameFiles, Stream, View};
use easyrpg::gfx::image::{array, inflate_all, pixel_count};
use easyrpg::lcf::Database;
use easyrpg::text::{Encoding, detect};
use flate2::{Compression, Crc, write::ZlibEncoder};

/// Larger files are no title pictures.
const MAX_SIZE: u64 = 32 << 20;

/// `None` if the game cannot be read, `Some(None)` if it has no picture.
///
/// The endings of the names count in any case; in the original only in small letters.
pub fn find(game: &View) -> Option<Option<Vec<u8>>> {
    let folder = game.subfolder("Title");
    let entries = folder.as_ref().and_then(|folder| folder.list(""));
    let entries = entries.iter().flat_map(|entries| entries.iter());
    let names: Vec<_> = entries.map(|(_, entry)| entry).collect();
    let open = |name: &str| folder.as_ref()?.open_exact(name).ok();

    // The only one needs no database
    if let [entry] = names[..]
        && !entry.is_folder
        && let Some(picture) = read(&entry.name, open(&entry.name)?)
    {
        return Some(Some(picture));
    }
    if let Some(name) = game.find("RPG_RT.ldb", &[]) {
        let database = game.open_exact(&name).ok()?.into_bytes().ok()?;
        let database = Database::read(&database, Encoding::BYTES).ok()?;
        let files = GameFiles::new(game.clone());
        let name = Encoding::BYTES.encode(&database.system.title_name);
        let encodings = detect::detect_database_encodings(&database).into_iter();
        let mut names = encodings.filter_map(|encoding| {
            let name = Encoding::for_name(encoding)?.decode(&name);
            files.find_image("Title", &name)
        });
        if !name.is_empty()
            && let Some(name) = names.next()
            && let Ok(file) = game.open_exact(&name)
            && let Some(picture) = read(&name, file)
        {
            return Some(Some(picture));
        }
    }
    let mut files = names.iter().filter(|entry| !entry.is_folder);
    Some(files.find_map(|entry| read(&entry.name, open(&entry.name)?)))
}

/// A picture that Android can read.
fn read(name: &str, file: Stream) -> Option<Vec<u8>> {
    let name = name.to_ascii_lowercase();
    let is = |ending: &str| name.ends_with(ending);
    if ![".png", ".bmp", ".xyz"].into_iter().any(is) {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_SIZE).read_to_end(&mut bytes).ok()?;
    if is(".xyz") {
        xyz_to_png(&bytes)
    } else {
        Some(bytes)
    }
}

fn xyz_to_png(xyz: &[u8]) -> Option<Vec<u8>> {
    const PALETTE: usize = 3 * 256;
    if !xyz.starts_with(b"XYZ1") {
        return None;
    }
    let size = |at| array(xyz, at).map(u16::from_le_bytes);
    let (width, height) = (size(4)?, size(6)?);
    let count = pixel_count(width.into(), height.into())?;
    let mut content = inflate_all(&xyz[8..], PALETTE + count)?;
    content.resize(PALETTE + count, 0);
    let (palette, pixels) = content.split_at(PALETTE);
    if pixels.is_empty() {
        return None;
    }

    let mut lines = ZlibEncoder::new(Vec::new(), Compression::default());
    for line in pixels.chunks(width.into()) {
        // The line is not filtered
        lines.write_all(&[0]).ok()?;
        lines.write_all(line).ok()?;
    }
    let mut header = [u32::from(width), u32::from(height)]
        .map(u32::to_be_bytes)
        .concat();
    // 8 bits, a palette, the usual compression and filters, not interlaced
    header.extend([8, 3, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let lines = lines.finish().ok()?;
    for (name, content) in [
        (b"IHDR", &header[..]),
        (b"PLTE", palette),
        (b"IDAT", &lines),
        (b"IEND", &[]),
    ] {
        png.extend((content.len() as u32).to_be_bytes());
        let mut checksum = Crc::new();
        for part in [name, content] {
            checksum.update(part);
            png.extend(part);
        }
        png.extend(checksum.sum().to_be_bytes());
    }
    Some(png)
}
