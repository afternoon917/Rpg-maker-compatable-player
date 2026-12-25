//! Files opened for reading.

use std::fmt::Debug;
use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};

/// Largest file that is unpacked from an archive. The original has no limit and
/// reserves what a damaged archive claims, up to 4 GB.
const MAX_UNPACKED: u64 = 512 << 20;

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

    /// The whole content.
    pub fn into_bytes(self) -> io::Result<Vec<u8>> {
        match self {
            Stream::File(file) => {
                let mut file = file.into_inner();
                let mut bytes = Vec::new();
                file.rewind()?;
                file.read_to_end(&mut bytes)?;
                Ok(bytes)
            }
            Stream::Memory(bytes) => Ok(bytes.into_inner()),
            Stream::Packed(mut file) => {
                let mut bytes = Vec::new();
                file.rewind()?;
                file.read_to_end(&mut bytes)?;
                Ok(bytes)
            }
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
        bytes.resize(size as usize, 0);
        Ok(bytes)
    }
}

/// Refuses sizes that cannot be right.
pub(super) fn check_size(size: u64) -> io::Result<()> {
    if size > MAX_UNPACKED {
        return Err(io::Error::other(format!(
            "{size} bytes are too much for a file in an archive"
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
