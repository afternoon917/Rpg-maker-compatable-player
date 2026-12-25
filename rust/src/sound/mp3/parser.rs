//! Finds the frames of a file, past tags and junk: `INT123_read_frame` of mpg123's `parse.c`,
//! with the reader of `readers.c`.
//! Follows mpg123 1.34.1, by Michael Hipp, Thomas Orgis and the mpg123 project, LGPL 2.1.

use std::ops::Range;

use super::header::{Header, MAX_BODY};

/// The most bytes of junk at the start of a file
const START_LIMIT: u64 = 65536;

/// Frames whose position is kept, for going back to them
const INDEX_LEN: usize = 16;

/// The file, with a position that can be behind its end
struct Input {
    data: Vec<u8>,
    position: u64,
    /// Without an ID3v1 tag at the end
    length: u64,
}

impl Input {
    /// Up to `count` bytes, fewer at the end of the file
    fn take(&mut self, count: usize) -> Range<usize> {
        let size = self.data.len();
        let start = usize::try_from(self.position).map_or(size, |start| start.min(size));
        let end = start.saturating_add(count).min(size);
        self.position += (end - start) as u64;
        start..end
    }

    /// All `count` bytes
    fn read(&mut self, count: usize) -> Result<Range<usize>, Stop> {
        let range = self.take(count);
        if range.len() == count {
            Ok(range)
        } else {
            Err(Stop::Failed)
        }
    }

    fn head(&mut self) -> Result<u32, Stop> {
        let range = self.take(4);
        let bytes = self.data[range].try_into().map_err(|_| Stop::End)?;
        Ok(u32::from_be_bytes(bytes))
    }

    /// Moves `head` on by one byte.
    fn shift(&mut self, head: &mut u32) -> Result<(), Stop> {
        let range = self.take(1);
        let byte = *self.data[range].first().ok_or(Stop::End)?;
        *head = *head << 8 | u32::from(byte);
        Ok(())
    }

    fn skip(&mut self, count: u64) {
        self.position = self.position.saturating_add(count);
    }

    fn back(&mut self, count: u64) {
        self.position = self.position.saturating_sub(count);
    }
}

/// Why there is no further frame
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The end of the data
    End,
    /// Something cut off, or too much junk. A later call goes on behind it.
    Failed,
}

/// What the Info or Xing frame at the start says about the silence around the music
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Encoding {
    /// Frames of the music, 0 if unknown
    pub frames: u64,
    /// Samples that the encoder added at the start and at the end
    pub delay: u64,
    pub padding: u64,
}

enum Next {
    /// Read a new header.
    Again,
    /// Look at this header.
    Head(u32),
}

pub struct Frame {
    pub header: Header,
    pub body: Range<usize>,
}

pub struct Parser {
    input: Input,
    resync_limit: u64,
    /// The first header since the start of the stream was looked for
    first: Option<Header>,
    /// The size of the frames of a free format stream, without padding
    free_len: Option<usize>,
    /// The number of the last frame, -1 before the first
    pub number: i64,
    /// Junk was skipped, so the bit reservoir is lost.
    pub has_lost_sync: bool,
    /// Where the first frames start
    index: Vec<u64>,
    pub encoding: Option<Encoding>,
}

impl Parser {
    pub fn new(data: Vec<u8>, resync_limit: u64) -> Self {
        let mut length = data.len() as u64;
        if data.len() >= 128 && data[data.len() - 128..].starts_with(b"TAG") {
            length -= 128;
        }
        Self {
            input: Input {
                data,
                position: 0,
                length,
            },
            resync_limit,
            first: None,
            free_len: None,
            number: -1,
            has_lost_sync: false,
            index: Vec::with_capacity(INDEX_LEN),
            encoding: None,
        }
    }

    pub fn into_data(self) -> Vec<u8> {
        self.input.data
    }

    pub fn body(&self, frame: &Frame) -> &[u8] {
        &self.input.data[frame.body.clone()]
    }

    /// Whether the position is that of the end. A failure there counts as the end.
    pub fn is_at_end(&self) -> bool {
        self.input.position == self.input.length
    }

    /// `INT123_read_frame`
    pub fn next_frame(&mut self) -> Result<Frame, Stop> {
        let mut free_len = self.free_len;
        let mut junk = 0;
        let mut guesses = 0;
        let mut next = Next::Again;
        loop {
            let mut head = match next {
                Next::Again => self.input.head()?,
                Next::Head(head) => head,
            };
            if self.first.is_none() && Header::new(head).is_none() {
                match self.skip_junk(head, &mut junk, &mut free_len)? {
                    Next::Again => {
                        next = Next::Again;
                        continue;
                    }
                    Next::Head(found) => head = found,
                }
            }
            let found = Header::new(head).and_then(|header| {
                let len = self.frame_len(header, &mut guesses, &mut free_len)?;
                Some((header, len))
            });
            let Some((header, len)) = found else {
                next = self.recover(head)?;
                continue;
            };
            if self.first.is_none() && !self.is_followed(header, len)? {
                next = Next::Again;
                continue;
            }

            let start = self.input.position.saturating_sub(4);
            let body = self.input.read(len)?;
            let frame = Frame { header, body };
            self.free_len = free_len;
            if self.first.is_none() {
                self.first = Some(header);
                if self.number < 0
                    && header.layer() == 3
                    && let Some(encoding) = read_info(header, self.body(&frame))
                {
                    self.encoding = Some(encoding);
                    next = Next::Again;
                    continue;
                }
            }
            self.number += 1;
            if self.number as usize == self.index.len() && self.index.len() < INDEX_LEN {
                self.index.push(start);
            }
            return Ok(frame);
        }
    }

    /// The length of the body: `decode_header`. `None` if the header cannot be used.
    fn frame_len(
        &mut self,
        header: Header,
        guesses: &mut u32,
        free_len: &mut Option<usize>,
    ) -> Option<usize> {
        let len = if !header.is_free_format() {
            header.body_len()
        } else if let Some(len) = *free_len {
            len + header.padding()
        } else {
            *guesses += 1;
            if *guesses > 5 {
                return None;
            }
            let len = self.guess_free_len(header)?;
            *free_len = Some(len.saturating_sub(header.padding()));
            len
        };
        let is_too_short = header.layer() == 3 && len < header.side_info_len();
        (!is_too_short && len <= MAX_BODY).then_some(len)
    }

    /// Looks for the next header like this one: `guess_freeformat_framesize`
    fn guess_free_len(&mut self, header: Header) -> Option<usize> {
        let mut head = self.input.head().ok()?;
        for i in 4..MAX_BODY + 4 {
            self.input.shift(&mut head).ok()?;
            if header.is_same_free_format(head) {
                self.input.back(i as u64 + 1);
                return Some(i - 3);
            }
        }
        self.input.back(MAX_BODY as u64 + 4);
        None
    }

    /// Whether a fitting header follows the first one: `do_readahead`
    fn is_followed(&mut self, header: Header, len: usize) -> Result<bool, Stop> {
        let start = self.input.position;
        self.input.skip(len as u64);
        let following = self.input.head();
        self.input.position = start;
        let following = following?;
        let fits = Header::new(following).is_some_and(|next| header.is_compatible(next));
        if !fits {
            // On with the second byte of the header
            self.input.back(3);
        }
        Ok(fits)
    }

    /// Something else than a frame at the start of the file: `skip_junk`
    fn skip_junk(
        &mut self,
        mut head: u32,
        count: &mut u64,
        free_len: &mut Option<usize>,
    ) -> Result<Next, Stop> {
        if head >> 8 == u32::from_be_bytes(*b"\0ID3") {
            self.skip_id3v2(head)?;
            return Ok(Next::Again);
        }
        if head == u32::from_be_bytes(*b"RIFF") {
            head = self.input.head()?;
            while head != u32::from_be_bytes(*b"data") {
                self.input.shift(&mut head)?;
            }
            self.input.head()?;
            return Ok(Next::Again);
        }
        let limit = self.resync_limit.max(START_LIMIT);
        let mut guesses = 0;
        loop {
            *count += 1;
            if *count >= limit {
                return Err(Stop::Failed);
            }
            self.input.shift(&mut head)?;
            let header = Header::new(head);
            if header.is_some_and(|header| self.frame_len(header, &mut guesses, free_len).is_some())
            {
                return Ok(Next::Head(head));
            }
        }
    }

    /// A header that cannot be used, in the stream: `wetwork`
    fn recover(&mut self, mut head: u32) -> Result<Next, Stop> {
        match head >> 8 {
            tag if tag == u32::from_be_bytes(*b"\0TAG") => {
                self.input.take(124);
                return Ok(Next::Again);
            }
            tag if tag == u32::from_be_bytes(*b"\0ID3") => {
                self.skip_id3v2(head)?;
                return Ok(Next::Again);
            }
            _ => {}
        }
        if head == u32::from_be_bytes(*b"APET") {
            self.skip_ape_tag();
            return Ok(Next::Again);
        }
        self.has_lost_sync = true;
        for _ in 1..self.resync_limit {
            self.input.shift(&mut head)?;
            if Header::new(head).is_some() {
                return Ok(Next::Head(head));
            }
        }
        // mpg123 reads one byte less than the limit before it gives up
        Err(Stop::Failed)
    }

    /// `INT123_parse_new_id3`. Only its length matters, the player shows no tags.
    fn skip_id3v2(&mut self, head: u32) -> Result<(), Stop> {
        let major = head & 0xff;
        if major == 0xff {
            return Ok(());
        }
        let range = self.input.read(6)?;
        let &[revision, flags, a, b, c, d] = &self.input.data[range] else {
            return Ok(());
        };
        if revision == 0xff || (a | b | c | d) & 0x80 != 0 {
            return Ok(());
        }
        let length = [a, b, c, d]
            .iter()
            .fold(0, |length, &byte| length << 7 | usize::from(byte));
        let footer = if flags & 16 != 0 { 10 } else { 0 };
        // Tags that mpg123 understands are read, which fails if they are cut off.
        let is_skipped = flags & 15 != 0
            || !(2..=4).contains(&major)
            || major == 2 && flags & 64 != 0
            || major == 3 && flags & 128 != 0
            || length < 10;
        if is_skipped {
            self.input.skip((length + footer) as u64);
        } else {
            self.input.read(length + footer)?;
        }
        Ok(())
    }

    /// `handle_apetag`
    fn skip_ape_tag(&mut self) {
        let range = self.input.take(28);
        let read = range.len();
        let size = match <&[u8; 28]>::try_from(&self.input.data[range]) {
            Ok(tag)
                if tag.starts_with(b"AGEX")
                    && tag[4..8] == 2000u32.to_le_bytes()
                    && tag[20..] == [0; 8] =>
            {
                Some(u32::from_le_bytes([tag[8], tag[9], tag[10], tag[11]]))
            }
            _ => None,
        };
        match size {
            Some(size) => self.input.skip(u64::from(size)),
            None => self.input.back(3 + read as u64),
        }
    }

    /// The start of `stream_seek_frame`: goes back, or forward over what is already known, to
    /// the frame `target`. From there the following frames have to be read up to it.
    pub fn jump(&mut self, target: i64) {
        let entry = usize::try_from(target)
            .unwrap_or(0)
            .min(self.index.len().saturating_sub(1));
        if self.number >= target || self.number < entry as i64 {
            match self.index.get(entry) {
                Some(&position) => self.input.position = position,
                None => {
                    self.input.position = 0;
                    self.first = None;
                }
            }
            self.number = entry as i64 - 1;
        }
    }
}

/// The Info or Xing frame of LAME and others, which holds no music: `check_lame_tag`
fn read_info(header: Header, body: &[u8]) -> Option<Encoding> {
    let start = match (header.is_mono(), header.is_lsf()) {
        (false, false) => 32,
        (false, true) | (true, false) => 17,
        (true, true) => 9,
    };
    if body.get(2..start)?.iter().any(|&byte| byte != 0) {
        return None;
    }
    let [a, b, c, d, e, f, g, flags] = *body.get(start..start + 8)?.first_chunk::<8>()?;
    if ![*b"Info", *b"Xing"].contains(&[a, b, c, d]) {
        return None;
    }
    let flags = u32::from_be_bytes([e, f, g, flags]);
    let mut encoding = Encoding::default();
    let mut at = start + 8;
    if flags & 1 != 0 {
        let Some(&frames) = body.get(at..).and_then(|rest| rest.first_chunk::<4>()) else {
            return Some(encoding);
        };
        encoding.frames = u64::from(u32::from_be_bytes(frames));
        at += 4;
    }
    for (flag, size) in [(2, 4), (4, 100), (8, 4)] {
        if flags & flag != 0 {
            if body.len() < at + size {
                return Some(encoding);
            }
            at += size;
        }
    }
    if let Some(lame) = body.get(at..).and_then(|rest| rest.first_chunk::<24>())
        && lame[0] != 0
    {
        encoding.delay = u64::from(lame[21]) << 4 | u64::from(lame[22] >> 4);
        encoding.padding = u64::from(lame[22] & 15) << 8 | u64::from(lame[23]);
    }
    Some(encoding)
}
