use super::{SpanId, TraceFlags, TraceId, TraceParent};
use crate::OccurrenceError;

const SPEC: &str = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";

fn spec() -> TraceParent {
    TraceParent::parse(SPEC).unwrap()
}

#[test]
fn test_traceparent_reads_its_fields() {
    let tp = spec();
    assert_eq!(
        tp.trace_id,
        TraceId([
            0x0a, 0xf7, 0x65, 0x19, 0x16, 0xcd, 0x43, 0xdd, 0x84, 0x48, 0xeb, 0x21, 0x1c, 0x80,
            0x31, 0x9c
        ])
    );
    assert_eq!(
        tp.parent_id,
        SpanId([0xb7, 0xad, 0x6b, 0x71, 0x69, 0x20, 0x33, 0x31])
    );
    assert_eq!(tp.flags, TraceFlags::SAMPLED);
}

#[test]
fn test_traceparent_displays_as_version_00_and_parses_back() {
    assert_eq!(spec().to_string(), SPEC);
}

#[test]
fn test_traceparent_refuses_an_all_zero_trace_id() {
    let err =
        TraceParent::parse("00-00000000000000000000000000000000-b7ad6b7169203331-01").unwrap_err();
    assert_eq!(err, OccurrenceError::TraceParentZero { field: "trace-id" });
}

#[test]
fn test_traceparent_refuses_an_all_zero_parent_id() {
    let err =
        TraceParent::parse("00-0af7651916cd43dd8448eb211c80319c-0000000000000000-01").unwrap_err();
    assert_eq!(err, OccurrenceError::TraceParentZero { field: "parent-id" });
}

#[test]
fn test_traceparent_refuses_upper_case_hex_in_any_field() {
    for text in [
        "00-0AF7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
        "00-0af7651916cd43dd8448eb211c80319c-B7ad6b7169203331-01",
        "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-0A",
        "0A-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
    ] {
        let err = TraceParent::parse(text).unwrap_err();
        assert!(
            matches!(err, OccurrenceError::TraceParentField { .. }),
            "{text}: {err:?}"
        );
    }
}

#[test]
fn test_traceparent_refuses_version_ff() {
    let err =
        TraceParent::parse("ff-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01").unwrap_err();
    assert_eq!(
        err,
        OccurrenceError::TraceParentVersion { found: "ff".into() }
    );
}

#[test]
fn test_traceparent_reads_a_future_version_and_writes_it_as_00() {
    let future = "01-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";
    assert_eq!(TraceParent::parse(future).unwrap().to_string(), SPEC);
}

#[test]
fn test_traceparent_future_version_may_carry_more_fields_after_a_dash() {
    let future = "cc-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01-what-the-future-holds";
    assert_eq!(TraceParent::parse(future).unwrap(), spec());
}

#[test]
fn test_traceparent_future_version_refuses_extra_data_without_a_dash() {
    let err =
        TraceParent::parse("01-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01x").unwrap_err();
    assert!(matches!(
        err,
        OccurrenceError::TraceParentField { field: "end", .. }
    ));
}

#[test]
fn test_traceparent_version_00_refuses_anything_after_the_flags() {
    for text in [
        "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01-extra",
        "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01-",
    ] {
        let err = TraceParent::parse(text).unwrap_err();
        assert!(
            matches!(err, OccurrenceError::TraceParentField { field: "end", .. }),
            "{text}: {err:?}"
        );
    }
}

#[test]
fn test_traceparent_shorter_than_55_is_refused_with_its_length() {
    let text = &SPEC[..54];
    assert_eq!(
        TraceParent::parse(text).unwrap_err(),
        OccurrenceError::TraceParentTooShort { length: 54 }
    );
    assert_eq!(
        TraceParent::parse("").unwrap_err(),
        OccurrenceError::TraceParentTooShort { length: 0 }
    );
}

#[test]
fn test_traceparent_refuses_a_missing_dash() {
    let err =
        TraceParent::parse("00_0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01").unwrap_err();
    assert!(matches!(err, OccurrenceError::TraceParentField { .. }));
    let err =
        TraceParent::parse("00-0af7651916cd43dd8448eb211c80319c_b7ad6b7169203331-01").unwrap_err();
    assert!(matches!(err, OccurrenceError::TraceParentField { .. }));
    let err =
        TraceParent::parse("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331_01").unwrap_err();
    assert!(matches!(err, OccurrenceError::TraceParentField { .. }));
}

#[test]
fn test_traceparent_refuses_non_hex_digits() {
    let err =
        TraceParent::parse("00-0af7651916cd43dd8448eb211c80319g-b7ad6b7169203331-01").unwrap_err();
    assert!(matches!(
        err,
        OccurrenceError::TraceParentField {
            field: "trace-id",
            ..
        }
    ));
}

#[test]
fn test_traceparent_does_not_split_a_multibyte_character() {
    let text = format!("00-{}-b7ad6b7169203331-01", "\u{e9}".repeat(16));
    assert!(TraceParent::parse(&text).is_err());
}

#[test]
fn test_traceparent_drops_flag_bits_trace_context_does_not_define() {
    let tp = TraceParent::parse("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-ff").unwrap();
    assert_eq!(tp.flags, TraceFlags::SAMPLED.with(TraceFlags::RANDOM));
    assert!(tp.to_string().ends_with("-03"));
}

#[test]
fn test_flags_are_sampled_01_and_random_02() {
    assert_eq!(TraceFlags::SAMPLED.bits(), 0x01);
    assert_eq!(TraceFlags::RANDOM.bits(), 0x02);
    assert_eq!(TraceFlags::empty().bits(), 0);
    assert!(TraceFlags::from_bits(3).contains(TraceFlags::RANDOM));
    assert!(!TraceFlags::SAMPLED.contains(TraceFlags::RANDOM));
}

#[test]
fn test_ids_and_flags_display_as_lowercase_hex() {
    assert_eq!(
        TraceId([0xab; 16]).to_string(),
        "abababababababababababababababab"
    );
    assert_eq!(SpanId([0x0f; 8]).to_string(), "0f0f0f0f0f0f0f0f");
    assert_eq!(TraceFlags::RANDOM.to_string(), "02");
}

#[test]
fn test_traceparent_end_says_why_for_each_version() {
    let why = |text: &str| match TraceParent::parse(text).unwrap_err() {
        OccurrenceError::TraceParentField {
            field: "end", why, ..
        } => why,
        other => panic!("{text}: {other:?}"),
    };
    assert_eq!(
        why("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01-extra"),
        "version 00 ends after the flags"
    );
    assert_eq!(
        why("01-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01x"),
        "more fields follow a -"
    );
}
