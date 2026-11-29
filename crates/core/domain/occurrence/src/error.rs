//! Why a text or a set of bytes is not an occurrence id or a traceparent:
//! one code each, what was read in its args.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// Why an id, or a trace header, was refused.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum OccurrenceError {
    /// The 16 bytes are not a version 7, variant 10 UUID (RFC 9562, 5.7).
    NotV7 {
        /// The bytes, written 8-4-4-4-12.
        text: String,
        /// The version nibble found.
        version: u8,
        /// The variant's two top bits found, as binary digits.
        variant: String,
    },
    /// The text is not 8-4-4-4-12 hexadecimal digits.
    BadUuid {
        /// What was read.
        text: String,
    },
    /// A part of an id is wider than the bits RFC 9562 gives it.
    FieldOutOfRange {
        /// The part's name.
        field: &'static str,
        /// The value offered, in decimal.
        value: String,
        /// The width the part has.
        bits: u8,
    },
    /// A traceparent shorter than the 55 characters of version 00.
    TraceParentTooShort {
        /// Its length in characters.
        length: usize,
    },
    /// A traceparent of version ff, which W3C Trace Context reserves.
    TraceParentVersion {
        /// The two characters read.
        found: String,
    },
    /// A traceparent whose part is not what the format says.
    TraceParentField {
        /// The part: version, trace-id, parent-id, trace-flags or its end.
        field: &'static str,
        /// What was read there.
        found: String,
        /// What is wrong with it.
        why: &'static str,
    },
    /// A trace-id or parent-id of all zeros, which is invalid.
    TraceParentZero {
        /// The part: trace-id or parent-id.
        field: &'static str,
    },
}

impl fmt::Display for OccurrenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for OccurrenceError {}

impl Diagnostic for OccurrenceError {
    fn code(&self) -> &str {
        match self {
            Self::NotV7 { .. } => code!("not-v7"),
            Self::BadUuid { .. } => code!("bad-uuid"),
            Self::FieldOutOfRange { .. } => code!("field-out-of-range"),
            Self::TraceParentTooShort { .. } => code!("traceparent-too-short"),
            Self::TraceParentVersion { .. } => code!("traceparent-version"),
            Self::TraceParentField { .. } => code!("traceparent-field"),
            Self::TraceParentZero { .. } => code!("traceparent-zero"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Self::NotV7 {
                text,
                version,
                variant,
            } => vec![
                ("text", text.as_str().into()),
                ("version", Arg::from(*version)),
                ("variant", variant.as_str().into()),
            ],
            Self::BadUuid { text } => vec![("text", text.as_str().into())],
            Self::FieldOutOfRange { field, value, bits } => vec![
                ("field", (*field).into()),
                ("value", value.as_str().into()),
                ("bits", Arg::from(*bits)),
            ],
            Self::TraceParentTooShort { length } => vec![("length", Arg::from(*length))],
            Self::TraceParentVersion { found } => vec![("found", found.as_str().into())],
            Self::TraceParentField { field, found, why } => vec![
                ("field", (*field).into()),
                ("found", found.as_str().into()),
                ("why", (*why).into()),
            ],
            Self::TraceParentZero { field } => vec![("field", (*field).into())],
        }
    }
}

/// This crate's en-US messages, its name first.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// This crate's catalogs by locale, under the same name.
pub const LOCALES: (&str, &[(&str, &str)]) = (
    env!("CARGO_PKG_NAME"),
    include!(concat!(env!("OUT_DIR"), "/locales.rs")),
);

/// Where this crate's codes are documented: its page, an anchor to each.
pub const DOCS: (&str, coded_diagnostic::Docs) = (
    env!("CARGO_PKG_NAME"),
    coded_diagnostic::Docs::anchored(concat!(
        "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/",
        env!("CARGO_PKG_NAME"),
        ".md"
    )),
);

/// One value of every error, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    vec![
        Box::new(OccurrenceError::NotV7 {
            text: "00000000-0000-4000-8000-000000000000".into(),
            version: 4,
            variant: "10".into(),
        }),
        Box::new(OccurrenceError::BadUuid { text: "abc".into() }),
        Box::new(OccurrenceError::FieldOutOfRange {
            field: "unix_ms",
            value: "281474976710656".into(),
            bits: 48,
        }),
        Box::new(OccurrenceError::TraceParentTooShort { length: 10 }),
        Box::new(OccurrenceError::TraceParentVersion { found: "ff".into() }),
        Box::new(OccurrenceError::TraceParentField {
            field: "trace-id",
            found: "ABC".into(),
            why: "it is 32 lowercase hexadecimal digits",
        }),
        Box::new(OccurrenceError::TraceParentZero { field: "trace-id" }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
