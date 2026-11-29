//! [`TraceId`], [`SpanId`], [`TraceFlags`] and the `traceparent` header
//! they are carried in (W3C Trace Context).

use std::fmt;

use crate::OccurrenceError;

/// A trace's id: 16 bytes, never all zero in a header.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TraceId(pub [u8; 16]);

/// A span's id: 8 bytes, never all zero in a header.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct SpanId(pub [u8; 8]);

/// The trace-flags byte of a traceparent: the bits Trace Context defines.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct TraceFlags(u8);

impl TraceFlags {
    /// The caller may have recorded trace data (Level 1, bit 0).
    pub const SAMPLED: Self = Self(0x01);
    /// The trace id's rightmost 7 bytes are random (Level 2, bit 1).
    pub const RANDOM: Self = Self(0x02);

    /// No flag set.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// The flags of a byte; bits Trace Context does not define are dropped,
    /// as its processing model has a vendor send them as zero.
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & (Self::SAMPLED.0 | Self::RANDOM.0))
    }

    /// The byte.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Whether every flag of `other` is set.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// These flags and `other`'s.
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl fmt::Display for TraceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::hex::write(f, &self.0)
    }
}

impl fmt::Display for SpanId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::hex::write(f, &self.0)
    }
}

impl fmt::Display for TraceFlags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        crate::hex::write(f, &[self.0])
    }
}

/// A `traceparent` header's fields: the caller's trace id, its span as the
/// parent, and the flags. Always written as version `00`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TraceParent {
    /// The trace.
    pub trace_id: TraceId,
    /// The span that sent the header.
    pub parent_id: SpanId,
    /// The flags, defined bits only.
    pub flags: TraceFlags,
}

impl TraceParent {
    /// Reads a header: `version-trace-id-parent-id-flags`, lowercase
    /// hexadecimal, 55 characters at least. Version `00` is exactly that; a
    /// later version may follow the flags with `-` and more, which is not
    /// read; `ff` is refused, and so is an all-zero id.
    pub fn parse(text: &str) -> Result<Self, OccurrenceError> {
        let length = text.chars().count();
        if length < LEN {
            return Err(OccurrenceError::TraceParentTooShort { length });
        }
        if !text.is_ascii() {
            return Err(field("version", text, "it is ASCII"));
        }
        let raw = text.as_bytes();
        let version = version(&text[..2])?;
        let trace_id = id::<16>("trace-id", &text[3..35])?;
        let parent_id = id::<8>("parent-id", &text[36..52])?;
        let flags = id::<1>("trace-flags", &text[53..55])?[0];
        dash("version", raw, 2)?;
        dash("trace-id", raw, 35)?;
        dash("parent-id", raw, 52)?;
        end(version, text)?;
        Ok(Self {
            trace_id: TraceId(trace_id),
            parent_id: SpanId(parent_id),
            flags: TraceFlags::from_bits(flags),
        })
    }
}

impl fmt::Display for TraceParent {
    /// The header as version `00`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "00-{}-{}-{}", self.trace_id, self.parent_id, self.flags)
    }
}

/// The length of version 00's header, and the least of any version's.
const LEN: usize = 55;

fn field(field: &'static str, found: &str, why: &'static str) -> OccurrenceError {
    OccurrenceError::TraceParentField {
        field,
        found: found.into(),
        why,
    }
}

/// The version, two lowercase digits and not `ff`: its value.
fn version(text: &str) -> Result<u8, OccurrenceError> {
    let [version] = crate::hex::read::<1>(text.as_bytes(), false)
        .ok_or_else(|| field("version", text, "it is two lowercase hexadecimal digits"))?;
    if version == 0xff {
        return Err(OccurrenceError::TraceParentVersion { found: text.into() });
    }
    Ok(version)
}

/// A part of N bytes in lowercase digits; a trace-id or parent-id is not
/// all zero.
fn id<const N: usize>(name: &'static str, text: &str) -> Result<[u8; N], OccurrenceError> {
    let bytes = crate::hex::read::<N>(text.as_bytes(), false).ok_or_else(|| {
        field(
            name,
            text,
            "it is lowercase hexadecimal digits of its width",
        )
    })?;
    if N > 1 && bytes.iter().all(|b| *b == 0) {
        return Err(OccurrenceError::TraceParentZero { field: name });
    }
    Ok(bytes)
}

/// The `-` after a part.
fn dash(name: &'static str, raw: &[u8], at: usize) -> Result<(), OccurrenceError> {
    if raw[at] == b'-' {
        return Ok(());
    }
    Err(field(
        name,
        &char::from(raw[at]).to_string(),
        "it is followed by -",
    ))
}

/// What may follow the flags: nothing in version 00, in a later version a
/// `-` and fields this reader does not know.
fn end(version: u8, text: &str) -> Result<(), OccurrenceError> {
    let rest = &text[LEN..];
    if rest.is_empty() || (version != 0 && rest.starts_with('-')) {
        return Ok(());
    }
    let why = if version == 0 {
        "version 00 ends after the flags"
    } else {
        "more fields follow a -"
    };
    Err(field("end", rest, why))
}

#[cfg(test)]
#[path = "span.test.rs"]
mod tests;
