//! LZH archives. The headers are read like in the library Lhasa 0.6, which the
//! original uses, because it changes many names; `delharc` only unpacks the data.
//!
//! The method -lk7- of the tool LHARK is missing. Lhasa also reads -lh4- and -lh5- with
//! distances over 8 KiB; no tool writes them and `delharc` refuses them.

use std::cell::RefCell;
use std::io::{self, Read, Seek, SeekFrom};

use delharc::decode::{Decoder, DecoderAny};
use delharc::header::CompressionMethod;

use super::archive::{Contents, detect_encoding};
use super::stream::{Stream, check_size};
use super::tree::Entry;
use super::view::View;
use crate::text::Encoding;

/// A program for unpacking at the start of the archive is skipped up to here.
const MAX_PROGRAM: usize = 256 * 1024;
const MAX_HEADER: usize = 1024 * 1024;

/// How much is unpacked before more memory is reserved.
const CHUNK: usize = 1 << 20;

#[derive(Debug)]
pub struct Lzh {
    stream: RefCell<Stream>,
    pub contents: Contents<Location>,
}

/// Where a file is in the archive.
#[derive(Clone, Copy, Debug)]
pub struct Location {
    offset: u64,
    size: u64,
    method: [u8; 5],
}

impl Lzh {
    /// Reads the list of files, `None` if this is not an LZH archive.
    pub fn open(folder: &View, name: &str, encoding: Option<Encoding>) -> Option<Self> {
        let mut stream = folder.open_exact(name).ok()?;
        let first = find_first_header(&mut stream).ok()??;
        stream.seek(SeekFrom::Start(first)).ok()?;
        Header::read(&mut stream)?;

        // The original then starts again at the very beginning. So an archive with
        // a program in front of it is accepted, but looks empty.
        stream.rewind().ok()?;
        let mut headers = Vec::new();
        while let Some(header) = Header::read(&mut stream) {
            let data = header.compressed;
            headers.push(header);
            if stream.skip(data).is_err() {
                break;
            }
        }
        let encoding = match encoding {
            Some(encoding) => Some(encoding).filter(|encoding| !encoding.is_utf8()),
            None => {
                let files = headers.iter().filter(|header| !header.is_folder());
                detect_encoding(files.filter_map(|header| header.name.clone()))
            }
        };

        let mut contents = Contents::new();
        let mut end = 0u64;
        for header in headers {
            let decode = |bytes: &[u8]| match encoding {
                Some(encoding) => encoding.decode(bytes),
                None => String::from_utf8_lossy(bytes).into_owned(),
            };
            let offset = end.saturating_add(header.raw.len() as u64);
            end = offset;
            let path = decode(header.path.as_deref().unwrap_or_default());
            let folder = path.strip_suffix('/').unwrap_or(&path);
            contents.add_folder(folder);
            // The original forgets to count data that belongs to a folder. Then the files
            // after it are read from the wrong place, but no tool writes such data.
            if !header.is_folder() {
                end = end.saturating_add(header.compressed);
                let name = decode(header.name.as_deref().unwrap_or_default());
                let path = match header.path {
                    Some(_) => format!("{folder}/{name}"),
                    None => name,
                };
                let location = Location {
                    offset,
                    size: header.size,
                    method: header.method,
                };
                contents.add_file(&path, location);
            }
        }
        Some(Lzh {
            stream: RefCell::new(stream),
            contents,
        })
    }

    pub fn is_file(&self, path: &str) -> bool {
        self.contents.file(path).is_some()
    }

    pub fn file_size(&self, path: &str) -> Option<u64> {
        match self.contents.file(path) {
            Some(location) => Some(location.size),
            None => self.contents.is_folder(path).then_some(0),
        }
    }

    pub fn read_folder(&self, path: &str) -> Option<Vec<Entry>> {
        self.contents.list(path)
    }

    /// Unpacks a file. Its checksum is not compared. Unlike in the original, a file with
    /// a damaged code cannot be opened at all; it would get what was unpacked until then.
    /// The texts of the errors are for the player.
    pub fn read(&self, path: &str) -> io::Result<Stream> {
        let file = self.contents.file(path).ok_or(io::ErrorKind::NotFound)?;
        check_size(file.size)?;
        let mut stream = self.stream.borrow_mut();
        stream.seek(SeekFrom::Start(file.offset))?;
        let error = |text: String| io::Error::other(format!("LzhFS: {text}"));
        let method = CompressionMethod::try_from(&file.method).map_err(|_| {
            let method = String::from_utf8_lossy(&file.method);
            error(format!(
                "Unsupported compression method {method} for {path}"
            ))
        })?;
        let mut decoder = DecoderAny::new_from_compression(method, &mut *stream);
        let size = file.size as usize;
        let mut bytes = Vec::new();
        while bytes.len() < size {
            let filled = bytes.len();
            bytes.resize(size.min(filled + CHUNK), 0);
            decoder
                .fill_buffer(&mut bytes[filled..])
                .map_err(|_| error(format!("Less data compressed than expected ({path})")))?;
        }
        Ok(Stream::Memory(io::Cursor::new(bytes)))
    }
}

/// Finds the first header, which follows a program in archives that unpack
/// themselves.
fn find_first_header(stream: &mut Stream) -> io::Result<Option<u64>> {
    // Lhasa searches in steps of 12 bytes, so it looks a bit behind the maximum.
    let searched = MAX_PROGRAM.next_multiple_of(12);
    let mut start = Vec::new();
    let length = (searched + 12) as u64;
    stream.take(length).read_to_end(&mut start)?;
    // Some of these programs contain a text that looks like a header.
    let mut is_program = false;
    for (at, bytes) in start.windows(13).enumerate() {
        if is_header(bytes) {
            if !is_program {
                return Ok(Some(at as u64));
            }
            is_program = false;
        }
        if bytes.starts_with(b"LHA-SFX") || bytes.starts_with(b"LhASFX V1.2,") {
            is_program = true;
        }
    }
    Ok(None)
}

fn is_header(bytes: &[u8]) -> bool {
    match bytes[2..7] {
        [b'-', b'l', b'h', _, b'-'] | [b'-', b'l', b'z', b'4' | b'5' | b's', b'-'] => true,
        [b'-', b'p', b'm', kind, b'-'] => kind != b's',
        _ => false,
    }
}

/// What a header tells about a file or a folder.
#[derive(Debug, Default)]
struct Header {
    /// The whole header as it is in the archive.
    raw: Vec<u8>,
    method: [u8; 5],
    compressed: u64,
    size: u64,
    /// Folder with a slash at the end.
    path: Option<Vec<u8>>,
    name: Option<Vec<u8>>,
    system: u8,
    permissions: Option<u16>,
    checksum: Option<u16>,
}

impl Header {
    fn is_folder(&self) -> bool {
        &self.method == b"-lhd-"
    }

    /// Reads the next header, `None` at the end of the archive or if it is damaged.
    fn read(stream: &mut Stream) -> Option<Self> {
        let mut header = Header::default();
        header.extend(stream, 22)?;
        let level = header.raw[20];
        match level {
            0 | 1 => header.read_level_0_or_1(stream, level)?,
            2 => {
                let length: usize = u16_at(&header.raw, 0).into();
                if length < 26 {
                    return None;
                }
                header.extend(stream, length - 22)?;
                header.read_common();
                header.system = header.raw[23];
                // LHA for OS-9/68k gives a length that is too small.
                if header.system == b'K' {
                    header.extend(stream, 2)?;
                }
                header.read_extensions(24, 2)?;
            }
            3 => {
                if u16_at(&header.raw, 0) != 4 {
                    return None;
                }
                header.extend(stream, 32 - 22)?;
                let length = u32_at(&header.raw, 24) as usize;
                if !(32..=MAX_HEADER).contains(&length) {
                    return None;
                }
                header.extend(stream, length - 32)?;
                header.read_common();
                header.system = header.raw[23];
                header.read_extensions(28, 4)?;
            }
            _ => return None,
        }
        header.finish(level)?;
        Some(header)
    }

    fn extend(&mut self, stream: &mut Stream, count: usize) -> Option<()> {
        let filled = self.raw.len();
        self.raw.resize(filled + count, 0);
        stream.read_exact(&mut self.raw[filled..]).ok()
    }

    fn read_common(&mut self) {
        self.method.copy_from_slice(&self.raw[2..7]);
        self.compressed = u32_at(&self.raw, 7).into();
        self.size = u32_at(&self.raw, 11).into();
    }

    fn read_level_0_or_1(&mut self, stream: &mut Stream, level: u8) -> Option<()> {
        let length: usize = self.raw[0].into();
        let shortest = if level == 0 { 22 } else { 25 };
        if length < shortest {
            return None;
        }
        self.extend(stream, length + 2 - 22)?;
        let sum = self.raw[2..]
            .iter()
            .fold(0u8, |sum, b| sum.wrapping_add(*b));
        if sum != self.raw[1] {
            return None;
        }
        self.read_common();
        let name_length: usize = self.raw[21].into();
        if shortest + name_length > length {
            return None;
        }
        if name_length > 0 {
            // This also breaks Japanese characters that have a back slash as their
            // second byte.
            let mut name = self.raw[22..22 + name_length].to_vec();
            for byte in &mut name {
                if *byte == b'\\' {
                    *byte = b'/';
                }
            }
            self.set_path_and_name(until_zero(name));
        }
        if level == 0 {
            self.read_level_0_extra(24 + name_length);
            return Some(());
        }

        self.system = self.raw[24 + name_length];
        let extensions = self.raw.len() - 2;
        loop {
            let next = u16_at(&self.raw, self.raw.len() - 2);
            if next == 0 {
                break;
            }
            self.extend(stream, next.into())?;
            // The size of the data includes the extensions here.
            self.compressed = self.compressed.checked_sub(next.into())?;
            if next < 3 {
                return None;
            }
        }
        self.read_extensions(extensions, 2)
    }

    /// Some programs put their own data behind a header of level 0.
    fn read_level_0_extra(&mut self, at: usize) {
        let extra = self.raw.get(at..).unwrap_or_default();
        if self.method.starts_with(b"-pm") {
            return;
        }
        match extra {
            [system @ (b'U' | b'K'), 0, ..] if extra.len() >= 12 => {
                self.system = *system;
                self.permissions = Some(u16_at(extra, extra.len() - 6));
            }
            [b'9', ..]
                if extra.len() >= 22
                    && extra[9] == 0xcc
                    && extra[1] == extra[17]
                    && extra[2] == extra[18] =>
            {
                self.system = b'9';
            }
            _ => {}
        }
    }

    /// Reads the extensions, a list where each one starts with its size.
    fn read_extensions(&mut self, mut at: usize, size_bytes: usize) -> Option<()> {
        loop {
            let size = match size_bytes {
                2 => u16_at(&self.raw, at).into(),
                _ => u32_at(&self.raw, at) as usize,
            };
            if size == 0 {
                return Some(());
            }
            // Behind the extension must be room for the size of the next one.
            if size <= size_bytes || size > self.raw.len() - at - size_bytes {
                return None;
            }
            let kind = self.raw[at + size_bytes];
            self.read_extension(kind, at + size_bytes + 1..at + size);
            at += size;
        }
    }

    fn read_extension(&mut self, kind: u8, range: std::ops::Range<usize>) {
        let data = &mut self.raw[range];
        match kind {
            0x00 if data.len() >= 2 => {
                self.checksum = Some(u16_at(data, 0));
                // The checksum is made with zeros in this place.
                data[..2].fill(0);
            }
            0x01 if !data.is_empty() => {
                let mut name = until_zero(data.to_vec());
                for byte in &mut name {
                    if *byte == b'/' {
                        *byte = b'_';
                    }
                }
                self.name = Some(name);
            }
            0x02 if !data.is_empty() => {
                let mut path = data.to_vec();
                if !path.ends_with(&[0xff]) {
                    path.push(0xff);
                }
                for byte in &mut path {
                    if *byte == 0xff {
                        *byte = b'/';
                    }
                }
                self.path = Some(until_zero(path));
            }
            0x42 if data.len() >= 16 => {
                let number =
                    |at| u64::from(u32_at(data, at + 4)) << 32 | u64::from(u32_at(data, at));
                self.compressed = number(0);
                self.size = number(8);
            }
            0x50 if data.len() >= 2 => self.permissions = Some(u16_at(data, 0)),
            _ => {}
        }
    }

    fn set_path_and_name(&mut self, mut path: Vec<u8>) {
        if let Some(slash) = path.iter().rposition(|&byte| byte == b'/') {
            self.name = Some(path.split_off(slash + 1));
            self.path = Some(path);
        } else {
            self.name = Some(path);
        }
    }

    /// Corrects the names and checks the header.
    fn finish(&mut self, level: u8) -> Option<()> {
        // Some programs for the Amiga write folders as empty files without a name.
        if self.system == b'A' && &self.method == b"-lh0-" && self.size == 0 && self.name.is_none()
        {
            self.method = *b"-lhd-";
        }
        if !self.is_folder() {
            self.name.get_or_insert_with(|| b"__unknown".to_vec());
        } else if self.permissions.is_some_and(|p| p & 0o170000 == 0o120000)
            && (self.path.is_some() || self.name.is_some())
        {
            // A symbolic link is written as "name|target".
            let mut path = self.path.take().unwrap_or_default();
            path.extend(self.name.take().unwrap_or_default());
            path.truncate(path.iter().position(|&byte| byte == b'|')?);
            self.set_path_and_name(path);
        } else if self.path.is_none() {
            return None;
        }

        // These systems only know upper case.
        if matches!(self.system, 0 | b'M' | b'a' | b' ' | b'2') {
            let names = [&mut self.path, &mut self.name];
            let mut bytes = names.iter().flat_map(|name| name.iter().flatten());
            if !bytes.any(u8::is_ascii_lowercase) {
                for name in names.into_iter().flatten() {
                    name.make_ascii_lowercase();
                }
            }
        }
        if let Some(path) = &mut self.path {
            *path = collapse(path);
        }
        if self.checksum.is_some_and(|sum| sum != crc16(&self.raw)) {
            return None;
        }
        // The tool LHARK has its own method with this name.
        if level == 1 && self.system == b' ' && &self.method == b"-lh7-" {
            self.method = *b"-lk7-";
        }
        Some(())
    }
}

/// Removes "." and ".." from the folder of a file.
fn collapse(path: &[u8]) -> Vec<u8> {
    let (root, path) = path.split_at(usize::from(path.starts_with(b"/")));
    let mut result: Vec<&[u8]> = Vec::new();
    for part in path.split_inclusive(|&byte| byte == b'/') {
        match part {
            b"/" | b"./" => {}
            b"../" => {
                result.pop();
            }
            _ => result.push(part),
        }
    }
    [root, &result.concat()].concat()
}

/// Names end at a zero byte like in C.
fn until_zero(mut name: Vec<u8>) -> Vec<u8> {
    if let Some(end) = name.iter().position(|&byte| byte == 0) {
        name.truncate(end);
    }
    name
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte), |crc, _| {
            (crc >> 1) ^ if crc & 1 == 1 { 0xa001 } else { 0 }
        })
    })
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

    /// A header of level 0 with the data behind it.
    fn level_0(method: &[u8; 5], name: &[u8], data: &[u8]) -> Vec<u8> {
        let mut body = method.to_vec();
        body.extend((data.len() as u32).to_le_bytes());
        body.extend((data.len() as u32).to_le_bytes());
        body.extend([0, 0, 0, 0, b' ', 0, name.len() as u8]);
        body.extend(name);
        body.extend([0, 0]);
        let sum = body.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
        [&[body.len() as u8, sum], &body[..], data].concat()
    }

    fn stream(bytes: Vec<u8>) -> Stream {
        Stream::Memory(io::Cursor::new(bytes))
    }

    #[test]
    fn capital_names_become_small() {
        let mut archive = stream(level_0(b"-lh0-", b"DIR\\..\\SUB\\FILE.TXT", b"text"));
        let header = Header::read(&mut archive).unwrap();
        assert_eq!(header.path.as_deref(), Some(&b"sub/"[..]));
        assert_eq!(header.name.as_deref(), Some(&b"file.txt"[..]));
        assert_eq!((header.compressed, header.size), (4, 4));
        assert!(!header.is_folder());
    }

    #[test]
    fn damaged_headers_are_refused() {
        let whole = level_0(b"-lh0-", b"a.txt", b"");
        assert!(Header::read(&mut stream(whole.clone())).is_some());
        for at in 0..whole.len() {
            let mut damaged = whole.clone();
            damaged[at] ^= 0x55;
            assert!(Header::read(&mut stream(damaged)).is_none(), "byte {at}");
            assert!(Header::read(&mut stream(whole[..at].to_vec())).is_none());
        }
    }

    #[test]
    fn first_header_behind_a_program() {
        let archive = level_0(b"-lh5-", b"a", b"");
        let find = |start: &[u8]| {
            let bytes = [start, b"0123456789", &archive].concat();
            find_first_header(&mut stream(bytes)).unwrap()
        };
        assert_eq!(find(b""), Some(10));
        assert_eq!(find(&[0; 5000]), Some(5010));
        assert_eq!(find(b"LHA-SFX -lh5- "), Some(24));
        assert_eq!(find(&vec![0; MAX_PROGRAM + 100]), None);
    }

    #[test]
    fn collapse_removes_dots() {
        assert_eq!(collapse(b"a/./b/../c//"), b"a/c/");
        assert_eq!(collapse(b"../../a/"), b"a/");
        assert_eq!(collapse(b"/../a/"), b"/a/");
    }

    #[test]
    fn crc16_matches_the_published_value() {
        assert_eq!(crc16(b"123456789"), 0xbb3d);
    }
}
