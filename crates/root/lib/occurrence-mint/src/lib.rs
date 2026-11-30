//! The system's [`Mint`]: the operating system's clock and randomness behind
//! `occurrence`'s trait, which its core cannot read.
//!
//! - **Occurrence ids** are UUIDs of version 7 (RFC 9562, 5.7) from the
//!   `uuid` crate's generator, which orders every id made by the process:
//!   within one millisecond a counter keeps them increasing.
//! - **Trace ids and span ids** are the operating system's random bytes
//!   (`getrandom`), never all zero.
//!
//! A system that refuses randomness stops the process (a panic naming it):
//! an id is not made from a weaker source in silence.

use occurrence::{Mint, OccurrenceId, SpanId, TraceId};

/// The mint of a running program.
#[derive(Clone, Copy, Default, Debug)]
pub struct SystemMint;

impl SystemMint {
    /// The system's mint.
    pub fn new() -> Self {
        Self
    }
}

impl Mint for SystemMint {
    fn occurrence(&self) -> OccurrenceId {
        let id = uuid::Uuid::now_v7();
        OccurrenceId::from_bytes(*id.as_bytes())
            .expect("the uuid crate makes version 7, variant 10 ids")
    }

    fn trace_id(&self) -> TraceId {
        TraceId(random())
    }

    fn span_id(&self) -> SpanId {
        SpanId(random())
    }
}

/// N random bytes of the operating system's, never all zero (an all-zero
/// id is invalid in a traceparent).
fn random<const N: usize>() -> [u8; N] {
    nonzero(|bytes| {
        getrandom::fill(bytes).expect("the operating system's randomness is available");
    })
}

/// N bytes from `fill`, drawn again until they are not all zero.
fn nonzero<const N: usize>(mut fill: impl FnMut(&mut [u8])) -> [u8; N] {
    loop {
        let mut bytes = [0u8; N];
        fill(&mut bytes);
        if bytes.iter().any(|b| *b != 0) {
            return bytes;
        }
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
