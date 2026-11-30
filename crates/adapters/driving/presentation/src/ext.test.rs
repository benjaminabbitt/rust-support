//! `ext`: the reserved keys, an application's extension, rustc's spans, a
//! bug's report and the trace.

use occurrence::{Counting, Trace};
use serde::Serialize;
use serde_json::{json, Value};

use super::{Bug, Ext, Extension, Rustc, Span, SpanText, RESERVED};
use crate::ExtensionRefused;

fn written(ext: &Ext) -> String {
    serde_json::to_string(ext).expect("serializes")
}

fn value(ext: &Ext) -> Value {
    serde_json::to_value(ext).expect("serializes")
}

#[derive(Serialize)]
struct Demo {
    zeta: u32,
    alpha: &'static str,
}

impl Extension for Demo {
    const KEY: &'static str = "demo";
    const TIDEMARK: u32 = 7;
}

#[derive(Serialize)]
struct Squatter;

impl Extension for Squatter {
    const KEY: &'static str = "trace";
    const TIDEMARK: u32 = 1;
}

#[derive(Serialize)]
struct Scalar(u32);

impl Extension for Scalar {
    const KEY: &'static str = "scalar";
    const TIDEMARK: u32 = 1;
}

#[test]
fn test_an_empty_ext_is_its_tidemark_and_no_args() {
    assert_eq!(written(&Ext::default()), r#"{"tidemark":1,"args":{}}"#);
}

#[test]
fn test_the_reserved_keys_are_the_ones_this_crate_writes() {
    assert_eq!(
        RESERVED,
        ["tidemark", "args", "exit", "url", "rustc", "bug", "trace"]
    );
}

#[test]
fn test_ext_writes_its_keys_in_order_and_leaves_out_what_is_absent() {
    let mint = Counting::new();
    let trace = Trace::root(&mint);
    let ext = Ext::default()
        .with_trace(&trace)
        .with_bug(Bug::default())
        .with_rustc(Rustc::default())
        .with_url("https://example.test/p#demo-x")
        .with_exit(32)
        .with_extension(&Demo {
            zeta: 1,
            alpha: "a",
        })
        .expect("an extension");
    let text = written(&ext);
    let at = |key: &str| text.find(&format!("\"{key}\":")).unwrap_or(usize::MAX);
    let order: Vec<usize> = [
        "tidemark", "args", "exit", "url", "rustc", "bug", "trace", "demo",
    ]
    .iter()
    .map(|k| at(k))
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
}

#[test]
fn test_an_extension_is_written_under_its_key_beginning_with_its_own_tidemark() {
    let ext = Ext::default()
        .with_extension(&Demo {
            zeta: 1,
            alpha: "a",
        })
        .expect("an extension");
    assert_eq!(
        written(&ext),
        r#"{"tidemark":1,"args":{},"demo":{"tidemark":7,"alpha":"a","zeta":1}}"#
    );
}

#[test]
fn test_extensions_follow_in_the_order_they_were_added() {
    #[derive(Serialize)]
    struct Early {}
    impl Extension for Early {
        const KEY: &'static str = "zzz";
        const TIDEMARK: u32 = 1;
    }
    #[derive(Serialize)]
    struct Late {}
    impl Extension for Late {
        const KEY: &'static str = "aaa";
        const TIDEMARK: u32 = 1;
    }
    let ext = Ext::default()
        .with_extension(&Early {})
        .and_then(|e| e.with_extension(&Late {}))
        .expect("extensions");
    assert_eq!(
        written(&ext),
        r#"{"tidemark":1,"args":{},"zzz":{"tidemark":1},"aaa":{"tidemark":1}}"#
    );
}

#[test]
fn test_an_extension_added_twice_replaces_the_first() {
    let ext = Ext::default()
        .with_extension(&Demo {
            zeta: 1,
            alpha: "a",
        })
        .and_then(|e| {
            e.with_extension(&Demo {
                zeta: 2,
                alpha: "b",
            })
        })
        .expect("extensions");
    assert_eq!(
        written(&ext),
        r#"{"tidemark":1,"args":{},"demo":{"tidemark":7,"alpha":"b","zeta":2}}"#
    );
}

#[test]
fn test_an_extension_may_not_take_a_reserved_key() {
    let refused = Ext::default().with_extension(&Squatter).unwrap_err();
    assert_eq!(
        refused,
        ExtensionRefused::Reserved {
            key: "trace".to_string()
        }
    );
}

#[test]
fn test_an_extension_that_is_not_an_object_is_refused() {
    let refused = Ext::default().with_extension(&Scalar(3)).unwrap_err();
    assert_eq!(
        refused,
        ExtensionRefused::NotAnObject {
            key: "scalar".to_string()
        }
    );
}

#[test]
fn test_the_trace_is_hex_ids_flags_and_a_parent_only_when_inherited() {
    let mint = Counting::new();
    let root = Trace::root(&mint);
    let ext = Ext::default().with_trace(&root);
    assert_eq!(
        value(&ext)["trace"],
        json!({
            "trace_id": root.trace_id().to_string(),
            "span_id": root.span_id().to_string(),
            "trace_flags": "02"
        })
    );
    let header = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    let inherited = Trace::inherit(Some(header), None, &mint).trace;
    let ext = Ext::default().with_trace(&inherited);
    assert_eq!(
        value(&ext)["trace"],
        json!({
            "trace_id": "4bf92f3577b34da6a3ce929d0e0e4736",
            "span_id": inherited.span_id().to_string(),
            "parent_id": "00f067aa0ba902b7",
            "trace_flags": "01"
        })
    );
}

#[test]
fn test_a_bug_is_its_version_build_os_arch_toolchain_and_backtrace() {
    let bug = Bug {
        version: "1.2.3".to_string(),
        build: "abc1234".to_string(),
        os: "linux".to_string(),
        arch: "x86_64".to_string(),
        toolchain: "rustc 1.96.0".to_string(),
        backtrace: "0: main".to_string(),
    };
    assert_eq!(
        value(&Ext::default().with_bug(bug))["bug"],
        json!({
            "version": "1.2.3", "build": "abc1234", "os": "linux", "arch": "x86_64",
            "toolchain": "rustc 1.96.0", "backtrace": "0: main"
        })
    );
}

fn span() -> Span {
    Span {
        file_name: "src/lib.rs".to_string(),
        byte_start: 10,
        byte_end: 14,
        line_start: 2,
        line_end: 2,
        column_start: 5,
        column_end: 9,
        is_primary: true,
        text: vec![SpanText {
            text: "let x = 1;".to_string(),
            highlight_start: 5,
            highlight_end: 9,
        }],
        label: Some("here".to_string()),
    }
}

#[test]
fn test_rustc_holds_its_message_type_its_explanation_and_the_spans() {
    let ext = Ext::default().with_rustc(Rustc {
        code_explanation: None,
        spans: vec![span()],
    });
    assert_eq!(
        value(&ext)["rustc"],
        json!({
            "message_type": "diagnostic",
            "code_explanation": null,
            "spans": [{
                "file_name": "src/lib.rs",
                "byte_start": 10, "byte_end": 14,
                "line_start": 2, "line_end": 2,
                "column_start": 5, "column_end": 9,
                "is_primary": true,
                "text": [{"text": "let x = 1;", "highlight_start": 5, "highlight_end": 9}],
                "label": "here",
                "suggested_replacement": null,
                "suggestion_applicability": null,
                "expansion": null
            }]
        })
    );
}

#[test]
fn test_a_span_without_a_label_writes_null() {
    let ext = Ext::default().with_rustc(Rustc {
        code_explanation: Some("E0001: ...".to_string()),
        spans: vec![Span {
            label: None,
            ..span()
        }],
    });
    assert_eq!(value(&ext)["rustc"]["spans"][0]["label"], Value::Null);
    assert_eq!(
        value(&ext)["rustc"]["code_explanation"],
        json!("E0001: ...")
    );
}

// A span's keys are rustc's, in rustc's order, so a reader written for
// rustc's spans reads ours.
#[test]
fn test_a_span_writes_rustcs_keys_in_rustcs_order() {
    let ext = Ext::default().with_rustc(Rustc {
        code_explanation: None,
        spans: vec![span()],
    });
    let text = written(&ext);
    let keys = [
        "file_name",
        "byte_start",
        "byte_end",
        "line_start",
        "line_end",
        "column_start",
        "column_end",
        "is_primary",
        "text",
        "label",
        "suggested_replacement",
        "suggestion_applicability",
        "expansion",
    ];
    let at: Vec<usize> = keys
        .iter()
        .map(|k| text.find(&format!("\"{k}\":")).unwrap_or(usize::MAX))
        .collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{text}");
}
