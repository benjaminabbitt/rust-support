use super::{Counting, Mint};
use crate::{SpanId, TraceId};

#[test]
fn test_counting_makes_trace_and_span_ids_that_count_from_1() {
    let mint = Counting::new();
    let mut trace = [0u8; 16];
    trace[15] = 1;
    assert_eq!(mint.trace_id(), TraceId(trace));
    assert_eq!(mint.span_id(), SpanId([0, 0, 0, 0, 0, 0, 0, 1]));
    trace[15] = 2;
    assert_eq!(mint.trace_id(), TraceId(trace));
    assert_eq!(mint.span_id(), SpanId([0, 0, 0, 0, 0, 0, 0, 2]));
}

#[test]
fn test_counting_counts_each_kind_on_its_own() {
    let mint = Counting::new();
    mint.trace_id();
    mint.trace_id();
    assert_eq!(mint.span_id(), SpanId([0, 0, 0, 0, 0, 0, 0, 1]));
}

#[test]
fn test_counting_occurrence_ids_are_ordered_and_valid() {
    let mint = Counting::new();
    let a = mint.occurrence();
    let b = mint.occurrence();
    assert!(a < b);
    assert_eq!(a.unix_ms(), Counting::EPOCH_MS + 1);
    assert_eq!(b.unix_ms(), Counting::EPOCH_MS + 2);
    assert_eq!(crate::OccurrenceId::from_bytes(*a.as_bytes()).unwrap(), a);
}

#[test]
fn test_counting_ids_are_never_all_zero() {
    let mint = Counting::new();
    assert_ne!(mint.trace_id().0, [0; 16]);
    assert_ne!(mint.span_id().0, [0; 8]);
}

#[test]
fn test_a_mint_is_shared_across_threads() {
    // A `Voice` holding a `dyn Mint` is shared by worker threads.
    fn shared<T: ?Sized + Send + Sync>() {}
    shared::<dyn Mint>();
}
