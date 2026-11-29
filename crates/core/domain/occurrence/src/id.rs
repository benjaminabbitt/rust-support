//! [`OccurrenceId`]: a UUID of version 7 (RFC 9562, 5.7).

use std::fmt;
use std::str::FromStr;

use crate::OccurrenceError;

/// The id of one occurrence: 16 bytes of a version 7, variant 10 UUID.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct OccurrenceId([u8; 16]);

impl OccurrenceId {
    /// The id made of its parts: `unix_ms` (48 bits), `rand_a` (12) and
    /// `rand_b` (62); the version and the variant are set. A part wider than
    /// its bits is refused, never truncated.
    pub fn from_v7_parts(unix_ms: u64, rand_a: u16, rand_b: u64) -> Result<Self, OccurrenceError> {
        if unix_ms >= 1 << 48 {
            return Err(out_of_range("unix_ms", unix_ms, 48));
        }
        if rand_a >= 1 << 12 {
            return Err(out_of_range("rand_a", rand_a.into(), 12));
        }
        if rand_b >= 1 << 62 {
            return Err(out_of_range("rand_b", rand_b, 62));
        }
        let mut bytes = [0u8; 16];
        bytes[..6].copy_from_slice(&unix_ms.to_be_bytes()[2..]);
        bytes[6..8].copy_from_slice(&(0x7000 | rand_a).to_be_bytes());
        bytes[8..].copy_from_slice(&(0x8000_0000_0000_0000 | rand_b).to_be_bytes());
        Ok(Self(bytes))
    }

    /// The id of 16 bytes that are a version 7, variant 10 UUID; any other
    /// is refused.
    pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, OccurrenceError> {
        let version = bytes[6] >> 4;
        let variant = bytes[8] >> 6;
        if version == 7 && variant == 0b10 {
            return Ok(Self(bytes));
        }
        Err(OccurrenceError::NotV7 {
            text: hyphenated(&bytes),
            version,
            variant: format!("{variant:02b}"),
        })
    }

    /// The 16 bytes, most significant first.
    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// The Unix time in milliseconds the id was made at.
    pub fn unix_ms(&self) -> u64 {
        self.0[..6]
            .iter()
            .fold(0, |ms, byte| ms << 8 | u64::from(*byte))
    }
}

impl fmt::Display for OccurrenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hyphenated(&self.0))
    }
}

impl FromStr for OccurrenceId {
    type Err = OccurrenceError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = || OccurrenceError::BadUuid { text: text.into() };
        let raw = text.as_bytes();
        let dashes_ok = raw.len() == 36 && DASHES.iter().all(|&at| raw[at] == b'-');
        if !dashes_ok {
            return Err(bad());
        }
        let digits: Vec<u8> = raw.iter().copied().filter(|&c| c != b'-').collect();
        let bytes = crate::hex::read::<16>(&digits, true).ok_or_else(bad)?;
        Self::from_bytes(bytes)
    }
}

/// Where the hyphens of 8-4-4-4-12 are.
const DASHES: [usize; 4] = [8, 13, 18, 23];

/// The bytes as lowercase 8-4-4-4-12.
fn hyphenated(bytes: &[u8; 16]) -> String {
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn out_of_range(field: &'static str, value: u64, bits: u8) -> OccurrenceError {
    OccurrenceError::FieldOutOfRange {
        field,
        value: value.to_string(),
        bits,
    }
}

#[cfg(test)]
#[path = "id.test.rs"]
mod tests;
