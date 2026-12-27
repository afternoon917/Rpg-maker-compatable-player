//! ZIP archives as the original reads them: stored and deflated files, without a
//! check of the checksums. Not supported there either: Zip64, encryption, archives
//! with something in front of them.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom};

use flate2::{Decompress, FlushDecompress, Status};

use super::archive::{Contents, children, detect_encoding, inner_path};
use super::stream::{Stream, check_size};
use super::tree::Entry;
use super::view::View;
use crate::text::Encoding;

const END_OF_DIRECTORY: &[u8] = b"PK\x05\x06";
const DIRECTORY_ENTRY: &[u8] = b"PK\x01\x02";
const LOCAL_HEADER: &[u8] = b"PK\x03\x04";
const UTF8_FLAG: u16 = 0x800;

#[derive(Debug)]
pub struct Zip {
    stream: RefCell<Stream>,
    pub contents: Contents<Location>,
    /// Files with names that are not ASCII once more, with the names in code page
    /// 437, where 7-Zip puts Western European names.
    cp437: BTreeMap<String, Location>,
}

/// Where a file is in the archive.
#[derive(Clone, Copy, Debug)]
pub struct Location {
    offset: u32,
    compressed: u32,
    size: u32,
}

impl Zip {
    pub fn open(folder: &View, name: &str, encoding: Option<Encoding>) -> Option<Self> {
        // A ZIP archive in a TAR archive must not be taken for the whole.
        if name.ends_with(".tar") {
            return None;
        }
        Self::new(folder.open_exact(name).ok()?, encoding)
    }

    /// Reads the list of files, `None` if this is not a ZIP archive.
    pub fn new(mut stream: Stream, encoding: Option<Encoding>) -> Option<Self> {
        let offset = find_directory(&mut stream).ok()??;
        let mut zip = Zip {
            stream: RefCell::new(stream),
            contents: Contents::new(),
            cp437: BTreeMap::new(),
        };
        // The list ends at the first thing that is no entry, or at the end of the
        // file. A list that is cut off is no error.
        let _ = zip.read_directory(offset, encoding);
        Some(zip)
    }

    fn read_directory(&mut self, offset: u32, encoding: Option<Encoding>) -> io::Result<()> {
        let stream = self.stream.get_mut();
        stream.seek(SeekFrom::Start(offset.into()))?;
        let encoding = match encoding {
            Some(encoding) => Some(encoding).filter(|encoding| !encoding.is_utf8()),
            None => {
                let names = std::iter::from_fn(|| next_entry(stream).ok().flatten());
                let names =
                    names.filter(|(header, name)| !is_utf8(header) && !name.ends_with(b"/"));
                let encoding = detect_encoding(names.map(|(_, name)| {
                    let file = name.rsplit(|&byte| byte == b'/').next();
                    file.unwrap_or_default().to_owned()
                }));
                stream.seek(SeekFrom::Start(offset.into()))?;
                encoding
            }
        };
        let cp437 = Encoding::for_name("437");
        while let Some((header, name)) = next_entry(stream)? {
            let location = Location {
                offset: u32_at(&header, 42),
                compressed: u32_at(&header, 20),
                size: u32_at(&header, 24),
            };
            let encoding = encoding.filter(|_| !is_utf8(&header) && !name.is_ascii());
            let path = match encoding {
                Some(encoding) => encoding.decode(&name),
                None => String::from_utf8_lossy(&name).into_owned(),
            };
            // Some programs write back slashes.
            let path = path.replace('\\', "/");
            if let Some(folder) = path.strip_suffix('/') {
                self.contents.add_folder(folder);
                continue;
            }
            self.contents.add_file(&path, location);
            if let Some(cp437) = cp437.filter(|_| encoding.is_some()) {
                let name = cp437.decode(&name).replace('\\', "/");
                self.cp437.insert(name, location);
            }
        }
        Ok(())
    }

    fn find(&self, path: &str) -> Option<&Location> {
        let file = self.contents.file(path);
        // A folder with the name comes first, too. Then it is no file.
        file.or_else(|| {
            self.cp437
                .get(path)
                .filter(|_| !self.contents.is_folder(path))
        })
    }

    pub fn is_file(&self, path: &str) -> bool {
        self.find(path).is_some()
    }

    pub fn file_size(&self, path: &str) -> Option<u64> {
        match self.find(path) {
            Some(location) => Some(location.size.into()),
            None => self.contents.is_folder(path).then_some(0),
        }
    }

    pub fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
        let mut entries = self.contents.list(path)?;
        entries.extend(
            children(&self.cp437, &inner_path(path)).map(|(name, _)| Entry {
                name: name.to_owned(),
                is_folder: false,
            }),
        );
        Some(entries)
    }

    /// Unpacks a file. The texts of the errors are for the player.
    pub fn read(&self, path: &str) -> io::Result<Stream> {
        let central = self.find(path).ok_or(io::ErrorKind::NotFound)?;
        let mut stream = self.stream.borrow_mut();
        stream.seek(SeekFrom::Start(central.offset.into()))?;
        let mut header = [0; 30];
        stream.read_exact(&mut header)?;
        if !header.starts_with(LOCAL_HEADER) {
            // Not an error in the original
            return Err(io::ErrorKind::NotFound.into());
        }
        let error = |text: String| Err(io::Error::other(format!("ZipFS: {text}")));
        let (compressed, size) = (central.compressed, central.size);
        // The sizes in front of the file can be missing.
        for (what, central, local) in [
            ("Compressed", compressed, u32_at(&header, 18)),
            ("Uncompressed", size, u32_at(&header, 22)),
        ] {
            if local != 0 && local != central {
                return error(format!("{what} size mismatch {path}: {central} != {local}"));
            }
        }
        if compressed == u32::MAX || size == u32::MAX {
            return error(format!("Zip64 is not supported {path}"));
        }
        let extra = 30 + u32::from(u16_at(&header, 26)) + u32::from(u16_at(&header, 28));
        // The sum is a 32 bit number in the original, too.
        stream.seek(SeekFrom::Start(central.offset.wrapping_add(extra).into()))?;
        let bytes = match u16_at(&header, 8) {
            0 => stream.read_padded(size.into())?,
            8 => match inflate(&stream.read_padded(compressed.into())?, size) {
                Ok(bytes) => bytes,
                Err(text) => return error(format!("zlib failed for {path}: {text}")),
            },
            _ => {
                return error(format!(
                    "{path} has unsupported compression format. Only Deflate is supported"
                ));
            }
        };
        Ok(Stream::Memory(io::Cursor::new(bytes)))
    }
}

/// Header and name of the next entry in the list of files
fn next_entry(stream: &mut Stream) -> io::Result<Option<([u8; 46], Vec<u8>)>> {
    let mut header = [0; 46];
    stream.read_exact(&mut header)?;
    if !header.starts_with(DIRECTORY_ENTRY) {
        return Ok(None);
    }
    let mut name = vec![0; u16_at(&header, 28).into()];
    stream.read_exact(&mut name)?;
    stream.skip(u64::from(u16_at(&header, 30)) + u64::from(u16_at(&header, 32)))?;
    Ok(Some((header, name)))
}

fn is_utf8(header: &[u8; 46]) -> bool {
    u16_at(header, 8) & UTF8_FLAG != 0
}

/// Unpacks deflated data. Less than `size` bytes are filled up with zeros, more are
/// an error.
fn inflate(compressed: &[u8], size: u32) -> Result<Vec<u8>, String> {
    // zlib refuses a file without content, which nobody compresses.
    if size == 0 {
        return Err("-2 (No error message)".into());
    }
    check_size(size.into()).map_err(|error| error.to_string())?;
    // One byte more shows that there is more data.
    let mut bytes = Vec::new();
    let reserved = bytes.try_reserve_exact(size as usize + 1);
    reserved.map_err(|error| error.to_string())?;
    bytes.resize(size as usize + 1, 0);
    let mut decoder = Decompress::new(false);
    let status = decoder.decompress(compressed, &mut bytes, FlushDecompress::Finish);
    // zlib tells more about the damage.
    let status = status.map_err(|_| "-3 (invalid data)")?;
    if status != Status::StreamEnd || decoder.total_out() > size.into() {
        return Err("More data available (Archive corrupted?)".into());
    }
    bytes.truncate(size as usize);
    Ok(bytes)
}

/// Finds the offset of the list of files in the record at the end of the archive.
fn find_directory(stream: &mut Stream) -> io::Result<Option<u32>> {
    // Behind the signature are 18 bytes and a comment of up to 65535 bytes.
    let length = stream.seek(SeekFrom::End(0))?;
    stream.seek(SeekFrom::Start(length.saturating_sub(65535 + 18)))?;
    let mut tail = Vec::new();
    stream.read_to_end(&mut tail)?;
    let searched = &tail[..tail.len().min(65535)];
    let signature = searched
        .windows(4)
        .rposition(|bytes| bytes == END_OF_DIRECTORY);
    Ok(signature.map(|at| {
        // Bytes missing at the end of the file count as zero.
        let mut offset = [0; 4];
        let there = tail.get(at + 16..).unwrap_or_default();
        for (to, from) in offset.iter_mut().zip(there) {
            *to = *from;
        }
        u32::from_le_bytes(offset)
    }))
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inflate_checks_the_size() {
        // "aaaaaaaaaa" with fixed codes.
        let packed = [0x4b, 0x84, 0x03, 0x00];
        assert_eq!(inflate(&packed, 10).unwrap(), b"aaaaaaaaaa");
        assert_eq!(inflate(&packed, 12).unwrap(), b"aaaaaaaaaa\0\0");
        assert!(inflate(&packed, 9).is_err());
        assert!(inflate(&packed, 0).is_err());
        assert!(inflate(&packed[..2], 10).is_err());
    }
}
