//! Files opened for reading.

use std::fmt::Debug;
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};

/// Largest file that is unpacked from an archive or read into memory. The original has no limit:
/// it reserves what a damaged archive claims, up to 4 GB, and reads files of any size.
const MAX_SIZE: u64 = 512 << 20;

/// An open file: on the disk, unpacked from an archive into memory, or in the app.
#[derive(Debug)]
pub enum Stream {
    File(BufReader<File>),
    Memory(Cursor<Vec<u8>>),
    Packed(BufReader<Box<dyn Packed>>),
}

/// A file in the app. The thread of the sound can read it.
pub trait Packed: Read + Seek + Debug + Send {}

impl Stream {
    pub fn from_app(file: impl Packed + 'static) -> Self {
        Self::Packed(BufReader::new(Box::new(file)))
    }

    /// The whole content. A file that is too large is refused.
    pub fn into_bytes(self) -> io::Result<Vec<u8>> {
        match self {
            Stream::File(file) => read_whole(file.into_inner()),
            Stream::Memory(bytes) => Ok(bytes.into_inner()),
            Stream::Packed(file) => read_whole(file),
        }
    }

    /// Moves forward. A position behind the end is fine: nothing can be read there.
    pub(super) fn skip(&mut self, count: u64) -> io::Result<()> {
        let count = i64::try_from(count).map_err(io::Error::other)?;
        match self {
            Stream::File(file) => file.seek_relative(count),
            Stream::Memory(bytes) => bytes.seek_relative(count),
            Stream::Packed(file) => file.seek_relative(count),
        }
    }

    /// `size` bytes from the current position. What is missing at the end of the
    /// stream is filled with zeros, like in the original.
    pub(super) fn read_padded(&mut self, size: u64) -> io::Result<Vec<u8>> {
        check_size(size)?;
        let mut bytes = Vec::new();
        self.take(size).read_to_end(&mut bytes)?;
        bytes.try_reserve_exact(size as usize - bytes.len())?;
        bytes.resize(size as usize, 0);
        Ok(bytes)
    }
}

fn read_whole(mut file: impl Read + Seek) -> io::Result<Vec<u8>> {
    let size = file.seek(SeekFrom::End(0))?;
    check_size(size)?;
    file.rewind()?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size as usize)?;
    // Not more if it grows, or has no size
    file.take(MAX_SIZE).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Refuses sizes that cannot be right.
pub(super) fn check_size(size: u64) -> io::Result<()> {
    if size > MAX_SIZE {
        return Err(io::Error::other(format!(
            "{size} bytes are too much for a file"
        )));
    }
    Ok(())
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::File(file) => file.read(buffer),
            Stream::Memory(bytes) => bytes.read(buffer),
            Stream::Packed(file) => file.read(buffer),
        }
    }
}

impl Seek for Stream {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        match self {
            Stream::File(file) => file.seek(position),
            Stream::Memory(bytes) => bytes.seek(position),
            Stream::Packed(file) => file.seek(position),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_large_files_are_not_read() {
        let path = std::env::temp_dir().join(format!("easyrpg-large-{}", std::process::id()));
        let read = |size| {
            // Without data it needs no space on the disk
            File::create(&path).unwrap().set_len(size).unwrap();
            let file = BufReader::new(File::open(&path).unwrap());
            Stream::File(file).into_bytes().map(|bytes| bytes.len())
        };
        assert_eq!(read(3).unwrap(), 3);
        assert_eq!(read(0).unwrap(), 0);
        assert!(read(MAX_SIZE + 1).is_err() && read(1 << 40).is_err());
        std::fs::remove_file(&path).unwrap();
    }
}
