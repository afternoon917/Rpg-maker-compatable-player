//! Commands of the `headless` program. The C++ reference driver in
//! `reference/host` has the same commands with the same output.

pub mod exe;
pub mod files;
pub mod lcf;
pub mod ops;
pub mod play;
pub mod rules;
pub mod sound;
pub mod text;

/// What a command returns: `Ok(())` ends with exit code 0.
pub type Outcome = Result<(), Failure>;

pub enum Failure {
    /// The data was refused: exit code 1.
    Refused(String),
    /// Wrong usage: exit code 2.
    Usage(String),
    /// `play` stopped after `--max-frames`: exit code 3.
    FrameLimit,
}

impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        Failure::Refused(error.to_string())
    }
}

/// 64 bit FNV-1a, the same as `Fnv1a` in `reference/host/host.h`.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    add_to_hash(HASH_START, bytes)
}

const HASH_START: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a, going on from `hash`
fn add_to_hash(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_matches_published_values() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }
}
