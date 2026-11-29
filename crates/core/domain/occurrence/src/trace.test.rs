use super::Trace;
use crate::{Counting, OccurrenceError, SpanId, TraceFlags, TraceId};

const TP: &str = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";
const TRACE: &str = "0af7651916cd43dd8448eb211c80319c";

fn id(n: u8) -> (TraceId, SpanId) {
    let mut t = [0; 16];
    t[15] = n;
    let mut s = [0; 8];
    s[7] = n;
    (TraceId(t), SpanId(s))
}

#[test]
fn test_no_header_is_a_root_trace_flagged_random() {
    let inherited = Trace::inherit(None, None, &Counting::new());
    let (t, s) = id(1);
    assert_eq!(inherited.ignored, None);
    assert_eq!(inherited.trace.trace_id(), t);
    assert_eq!(inherited.trace.span_id(), s);
    assert_eq!(inherited.trace.parent_id(), None);
    assert_eq!(inherited.trace.flags(), TraceFlags::RANDOM);
}

#[test]
fn test_root_is_the_trace_of_no_header() {
    assert_eq!(
        Trace::root(&Counting::new()),
        Trace::inherit(None, None, &Counting::new()).trace
    );
}

#[test]
fn test_inherit_keeps_the_trace_id_and_flags_and_mints_its_own_span() {
    let inherited = Trace::inherit(Some(TP), None, &Counting::new());
    let trace = inherited.trace;
    assert_eq!(inherited.ignored, None);
    assert_eq!(trace.trace_id().to_string(), TRACE);
    assert_eq!(trace.flags(), TraceFlags::SAMPLED);
    assert_eq!(trace.span_id(), id(1).1);
    assert_eq!(trace.parent_id().unwrap().to_string(), "b7ad6b7169203331");
}

#[test]
fn test_inherit_mints_no_trace_id() {
    let mint = Counting::new();
    Trace::inherit(Some(TP), None, &mint);
    // the next trace id is still the first
    use crate::Mint;
    assert_eq!(mint.trace_id(), id(1).0);
}

#[test]
fn test_a_bad_header_restarts_the_trace_and_says_why() {
    let bad = "00-00000000000000000000000000000000-b7ad6b7169203331-01";
    let inherited = Trace::inherit(Some(bad), Some("vendor=x"), &Counting::new());
    assert_eq!(
        inherited.ignored,
        Some(OccurrenceError::TraceParentZero { field: "trace-id" })
    );
    let trace = inherited.trace;
    assert_eq!(trace.trace_id(), id(1).0);
    assert_eq!(trace.parent_id(), None);
    assert_eq!(trace.flags(), TraceFlags::RANDOM);
    assert_eq!(trace.tracestate(), None);
}

#[test]
fn test_a_tracestate_without_a_traceparent_is_dropped() {
    let inherited = Trace::inherit(None, Some("vendor=x"), &Counting::new());
    assert_eq!(inherited.trace.tracestate(), None);
    assert_eq!(inherited.trace.child_env().len(), 1);
}

#[test]
fn test_the_child_traceparent_names_this_span_as_its_parent() {
    let trace = Trace::inherit(Some(TP), None, &Counting::new()).trace;
    assert_eq!(
        trace.child_env(),
        vec![("TRACEPARENT", format!("00-{TRACE}-0000000000000001-01"))]
    );
}

#[test]
fn test_the_tracestate_passes_through_unchanged() {
    let state = "congo=t61rcWkgMzE,  rojo=00f067aa0ba902b7";
    let trace = Trace::inherit(Some(TP), Some(state), &Counting::new()).trace;
    assert_eq!(trace.tracestate(), Some(state));
    assert_eq!(
        trace.child_env(),
        vec![
            ("TRACEPARENT", format!("00-{TRACE}-0000000000000001-01")),
            ("TRACESTATE", state.to_string()),
        ]
    );
}

#[test]
fn test_an_empty_tracestate_is_none() {
    let trace = Trace::inherit(Some(TP), Some(""), &Counting::new()).trace;
    assert_eq!(trace.tracestate(), None);
}

#[test]
fn test_a_root_child_env_carries_the_random_flag() {
    let trace = Trace::root(&Counting::new());
    assert_eq!(
        trace.child_env(),
        vec![(
            "TRACEPARENT",
            "00-00000000000000000000000000000001-0000000000000001-02".to_string()
        )]
    );
}
