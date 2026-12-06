//! The reader: the current line as the writer writes it, the shapes before
//! it through the v0 step, a newer line degraded, text, and a stream.

use coded_diagnostic::Severity;
use serde_json::json;

use super::{Read, Reader};
use crate::testing::{current_value, CURRENT, FAILURE};
use crate::{Degraded, Diag, View};

fn current(read: Read) -> Diag {
    match read {
        Read::Current(diag) => diag,
        other => panic!("not current: {other:?}"),
    }
}

fn degraded(read: Read) -> Degraded {
    match read {
        Read::Degraded(degraded) => degraded,
        other => panic!("not degraded: {other:?}"),
    }
}

#[test]
fn test_a_reader_is_shared_across_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<Reader>();
}

// The current line, as presentation's `write_entry` writes it.

#[test]
fn test_a_line_with_an_added_optional_field_still_reads_as_current() {
    let mut value = current_value();
    value["brand_new"] = json!(true);
    value["ext"]["brand_new"] = json!(1);
    assert!(matches!(Reader::new().value(value), Read::Current(_)));
}

// The shapes before the line, as the functions that wrote them write them.

#[test]
fn test_an_unstamped_object_that_is_neither_notice_nor_envelope_is_text() {
    for text in [r#"{"warning":"x"}"#, r#"{"code":"a"}"#, r#"{"a":1}"#] {
        assert_eq!(Reader::new().line(text), Read::Text(text.to_string()));
    }
}

// A newer line, degraded.

#[test]
fn test_a_newer_line_degrades_to_its_rustc_like_view_keeping_the_line() {
    let newer = json!({
        "tidemark": 2,
        "source": "demo",
        "message": "it broke",
        "code": {"code": "demo-broke", "explanation": null},
        "severity_text": "CATASTROPHIC",
        "children": [{"message": "mend it", "code": null, "severity_text": "INFO", "extra": 1}],
        "rendered": "demo: error: it broke\n",
        "ext": {"tidemark": 2, "args": []},
        "brand_new": true
    });

    let degraded = degraded(Reader::new().value(newer.clone()));

    assert_eq!(degraded.tidemark, Some(2));
    assert_eq!(degraded.raw, newer);
    assert_eq!(
        degraded.view,
        View {
            source: Some("demo".into()),
            message: "it broke".into(),
            code: Some("demo-broke".into()),
            level: None,
            children: vec![View {
                source: None,
                message: "mend it".into(),
                code: None,
                level: Some(Severity::Info),
                children: Vec::new(),
                rendered: None,
            }],
            rendered: Some("demo: error: it broke\n".into()),
        }
    );
}

#[test]
fn test_a_newer_line_is_degraded_even_when_it_fits_the_current_shape() {
    let mut value = current_value();
    value["tidemark"] = json!(2);
    let degraded = degraded(Reader::new().value(value));
    assert_eq!(degraded.tidemark, Some(2));
    assert_eq!(degraded.view.level, Some(Severity::Error));
    assert_eq!(degraded.view.code.as_deref(), Some("demo-broke"));
}

#[test]
fn test_a_line_of_the_current_version_with_a_level_word_added_since_degrades() {
    let mut value = current_value();
    value["severity_text"] = json!("CATASTROPHIC");
    let degraded = degraded(Reader::new().value(value));
    assert_eq!(degraded.tidemark, Some(1));
    assert_eq!(degraded.view.level, None);
    assert_eq!(degraded.view.message, "it broke at /db");
}

#[test]
fn test_a_rustc_diagnostic_with_no_tidemark_degrades_to_its_view() {
    let rustc = json!({
        "message": "unused variable",
        "code": {"code": "unused_variables", "explanation": null},
        "severity_text": "WARN",
        "spans": [],
        "children": [],
        "rendered": "warning: unused variable\n"
    });
    let degraded = degraded(Reader::new().value(rustc));
    assert_eq!(degraded.tidemark, None);
    assert_eq!(degraded.view.level, Some(Severity::Warn));
    assert_eq!(degraded.view.code.as_deref(), Some("unused_variables"));
}

#[test]
fn test_a_tidemark_that_is_not_an_integer_degrades_with_no_version() {
    let mut value = current_value();
    value["tidemark"] = json!("one");
    assert_eq!(degraded(Reader::new().value(value)).tidemark, None);
}

// Text.

#[test]
fn test_text_that_is_not_json_is_text_as_it_was() {
    for text in ["demo: error: it broke", "  indented", "", "{broken", "{"] {
        assert_eq!(Reader::new().line(text), Read::Text(text.to_string()));
    }
}

#[test]
fn test_a_trailing_newline_is_not_part_of_the_text() {
    assert_eq!(Reader::new().line("plain\n"), Read::Text("plain".into()));
}

#[test]
fn test_json_that_is_no_diagnostic_is_text_as_compact_json() {
    assert_eq!(Reader::new().line("[1, 2]"), Read::Text("[1,2]".into()));
    assert_eq!(Reader::new().value(json!(42)), Read::Text("42".into()));
    assert_eq!(
        Reader::new().value(json!({"tidemark": 1})),
        Read::Text(r#"{"tidemark":1}"#.into())
    );
}

// A stream.

#[test]
fn test_a_stream_skips_blank_lines_and_ends_with_its_text() {
    assert_eq!(Reader::new().stream("").count(), 0);
    assert_eq!(Reader::new().stream("\n\n  \n").count(), 0);
    let reads: Vec<Read> = Reader::new().stream("a\n\nb\n").collect();
    assert_eq!(reads, [Read::Text("a".into()), Read::Text("b".into())]);
}

// The literals: a current line, and a failure of the shape before it.

#[test]
fn test_a_current_line_literal_reads_as_current_with_its_fields() {
    let diag = current(Reader::new().line(CURRENT));
    assert_eq!(diag.source.as_deref(), Some("demo"));
    assert_eq!(diag.code, "demo-broke");
    assert_eq!(diag.level, Severity::Error);
    assert_eq!(diag.ext.args["path"], json!("/db"));
    assert_eq!(diag.children[0].level, Severity::Info);
    assert_eq!(diag.children[0].code, None);
    assert_eq!(diag.ext.tidemark, Some(1));
    assert_eq!(diag.from, 1);
}

#[test]
fn test_a_pretty_failure_literal_reads_as_v0_error_with_its_fix() {
    let diag = current(Reader::new().line(FAILURE));
    assert_eq!(diag.from, 0);
    assert_eq!(diag.level, Severity::Error);
    assert_eq!(diag.children.len(), 1);
    assert_eq!(diag.children[0].message, "mend /db");
}

#[test]
fn test_a_stream_of_mixed_literals_reads_each_piece_in_order() {
    let mut newer = current_value();
    newer["tidemark"] = json!(7);
    let text = format!("starting\n{CURRENT}\n{FAILURE}{newer}\n{{broken\n{CURRENT}\ndone");

    let reads: Vec<Read> = Reader::new().stream(&text).collect();

    let kinds: Vec<&str> = reads
        .iter()
        .map(|read| match read {
            Read::Current(d) if d.from == 0 => "v0",
            Read::Current(_) => "current",
            Read::Degraded(_) => "degraded",
            Read::Text(_) => "text",
        })
        .collect();
    assert_eq!(
        kinds,
        ["text", "current", "v0", "degraded", "text", "current", "text"]
    );
    assert_eq!(reads[0], Read::Text("starting".into()));
    assert_eq!(reads[4], Read::Text("{broken".into()));
    assert_eq!(reads[6], Read::Text("done".into()));
}

#[test]
fn test_two_documents_on_one_line_are_two_pieces() {
    let text = format!("{CURRENT}{CURRENT}");
    assert_eq!(Reader::new().stream(&text).count(), 2);
}
