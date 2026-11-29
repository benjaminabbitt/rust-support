//! [`Mint`]: where ids come from. The core reads no clock and no
//! randomness, so whoever runs the program supplies the one that does
//! (`occurrence-mint`'s `SystemMint`), and a test supplies [`Counting`].

use crate::{OccurrenceId, SpanId, TraceId};

/// A source of fresh ids, shared by the threads that report (a `Voice` holds
/// one), hence `Send + Sync`.
pub trait Mint: Send + Sync {
    /// A new occurrence id, later than every id this mint made before.
    fn occurrence(&self) -> OccurrenceId;
    /// A new trace id, never all zero.
    fn trace_id(&self) -> TraceId;
    /// A new span id, never all zero.
    fn span_id(&self) -> SpanId;
}

/// A deterministic mint for tests: each kind of id counts from 1. The
/// trace id and the span id of the n-th are n in big-endian bytes; the
/// occurrence id of the n-th has `unix_ms` [`Counting::EPOCH_MS`] + n and n
/// in its low random bits.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Default)]
pub struct Counting {
    occurrences: std::sync::atomic::AtomicU64,
    traces: std::sync::atomic::AtomicU64,
    spans: std::sync::atomic::AtomicU64,
}

#[cfg(any(test, feature = "test-support"))]
impl Counting {
    /// The millisecond the first occurrence id is just after.
    pub const EPOCH_MS: u64 = 1_700_000_000_000;

    /// A mint that has made nothing.
    pub fn new() -> Self {
        Self::default()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Mint for Counting {
    fn occurrence(&self) -> OccurrenceId {
        let n = next(&self.occurrences);
        OccurrenceId::from_v7_parts(Self::EPOCH_MS + n, 0, n)
            .expect("a counted id is within its fields")
    }

    fn trace_id(&self) -> TraceId {
        TraceId(u128::from(next(&self.traces)).to_be_bytes())
    }

    fn span_id(&self) -> SpanId {
        SpanId(next(&self.spans).to_be_bytes())
    }
}

/// The next count of a counter, from 1.
#[cfg(any(test, feature = "test-support"))]
fn next(counter: &std::sync::atomic::AtomicU64) -> u64 {
    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

#[cfg(test)]
#[path = "mint.test.rs"]
mod tests;
