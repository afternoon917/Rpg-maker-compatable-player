//! Reading a file like `src/hio.c` over the callbacks of `decoder_xmp.cpp`, which read a
//! `std::istream`. What a failed read leaves behind is part of the result in damaged files.

const SHORT: u32 = u32::MAX;

pub struct Input<'a> {
    data: &'a [u8],
    /// A file inside an archive is read from memory: a seek stops at its ends
    clamps: bool,
    position: i64,
    /// `eofbit` and `failbit` of the stream
    at_end: bool,
    failed: bool,
    /// `hio_eof`: the last read was short
    short: bool,
    /// `h->error`
    error: bool,
}

impl<'a> Input<'a> {
    pub fn new(data: &'a [u8], clamps: bool) -> Self {
        Self {
            data,
            clamps,
            position: 0,
            at_end: false,
            failed: false,
            short: false,
            error: false,
        }
    }

    /// `hio_size`
    pub fn size(&self) -> i64 {
        self.data.len() as i64
    }

    /// The bytes that the next `len` could be read from
    fn take(&mut self, len: usize) -> &'a [u8] {
        if self.failed {
            return &[];
        }
        let rest: &'a [u8] = usize::try_from(self.position)
            .ok()
            .and_then(|start| self.data.get(start..))
            .unwrap_or(&[]);
        let read = &rest[..len.min(rest.len())];
        self.position += read.len() as i64;
        if read.len() < len {
            self.at_end = true;
            self.failed = true;
        }
        read
    }

    fn mark(&mut self, is_short: bool) {
        self.short = is_short;
        if is_short {
            self.error = true;
        }
    }

    /// `hio_read(buffer, 1, len)`: how many bytes there were. The rest of `buffer` stays.
    pub fn read(&mut self, buffer: &mut [u8]) -> usize {
        let read = self.take(buffer.len());
        buffer[..read.len()].copy_from_slice(read);
        self.mark(read.len() < buffer.len());
        read.len()
    }

    /// `hio_read(buffer, len, 1)`: true if all of it was there
    pub fn read_all(&mut self, buffer: &mut [u8]) -> bool {
        // A read of no bytes succeeds, even after an error
        let is_full = self.read(buffer) == buffer.len();
        self.mark(!is_full);
        is_full
    }

    /// The bytes of one number; all ones if they are not all there
    fn number<const N: usize>(&mut self) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        self.read_all(&mut bytes).then_some(bytes)
    }

    pub fn read8(&mut self) -> u8 {
        self.number::<1>().map_or(0xff, |b| b[0])
    }

    pub fn read16l(&mut self) -> u16 {
        self.number().map_or(u16::MAX, u16::from_le_bytes)
    }

    pub fn read32l(&mut self) -> u32 {
        self.number().map_or(SHORT, u32::from_le_bytes)
    }

    pub fn read32b(&mut self) -> u32 {
        self.number().map_or(SHORT, u32::from_be_bytes)
    }

    /// `hio_seek` from the start. It never reports a failure.
    pub fn seek(&mut self, to: i64) {
        self.short = false;
        self.error = false;
        if self.at_end {
            self.failed = false;
        }
        self.at_end = false;
        if self.failed {
            return;
        }
        if self.clamps {
            self.position = to.clamp(0, self.size());
        } else if to < 0 {
            self.failed = true;
        } else {
            self.position = to;
        }
    }

    /// `hio_seek` from where it is
    pub fn skip(&mut self, by: i64) {
        // `seekg(by, cur)` of a failed stream does nothing, and the state is cleared first
        let from = self.position;
        self.seek(from.saturating_add(by));
    }

    pub fn tell(&mut self) -> i64 {
        if self.failed {
            self.error = true;
            -1
        } else {
            self.position
        }
    }

    /// `hio_error`: whether there was an error since the last call
    pub fn take_error(&mut self) -> bool {
        std::mem::take(&mut self.error)
    }
}

pub fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([byte(bytes, at), byte(bytes, at + 1)])
}

pub fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([byte(bytes, at), byte(bytes, at + 1)])
}

pub fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from(le16(bytes, at)) | u32::from(le16(bytes, at + 2)) << 16
}

pub fn byte(bytes: &[u8], at: usize) -> u8 {
    bytes.get(at).copied().unwrap_or(0)
}
