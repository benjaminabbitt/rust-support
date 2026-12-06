//! The envelope: one document per invocation, its shape pinned.

use coded_diagnostic::{Report, Severity};
use serde::Serialize;
use serde_json::{json, Value};

use super::{Envelope, NoValue, Typed};
use crate::{write_json, write_json_line, Catalog};

#[derive(Serialize)]
struct Trust {
    path: String,
    granted: bool,
}

impl Typed for Trust {
    const TYPE: &'static str = "demo.v2.Trust";
}

const DEMO: crate::Source = (
    "demo",
    "demo-previewed = nothing was changed; run `{ $apply_command }` to apply it\n\
     demo-refused = it was refused\n\
     demo-refused-fix = ask again\n",
);

fn catalog() -> Catalog {
    Catalog::en_us(&[DEMO]).unwrap()
}

fn trust() -> Trust {
    Trust {
        path: "/p".into(),
        granted: true,
    }
}

fn compact<T: Serialize>(envelope: &Envelope<'_, T>) -> String {
    serde_json::to_string(envelope).unwrap()
}

#[test]
fn test_a_value_document_is_its_tidemark_source_type_value_and_empty_notes() {
    let value = trust();
    assert_eq!(
        compact(&Envelope::answer("demo", &value, &[])),
        concat!(
            r#"{"tidemark":1,"source":"demo","type":"demo.v2.Trust","#,
            r#""value":{"path":"/p","granted":true},"notes":[],"error":null}"#
        )
    );
}

#[test]
fn test_a_preview_is_an_info_note_that_names_the_command_that_applies_it() {
    let preview = Report::new("demo-previewed")
        .with_severity(Severity::Info)
        .arg("apply_command", "demo trust /p --yes");
    let note = catalog().line("demo", &preview, &[]);
    let value = trust();
    let doc: Value = serde_json::to_value(Envelope::answer(
        "demo",
        &value,
        std::slice::from_ref(&note),
    ))
    .unwrap();
    let note = &doc["notes"][0];
    assert_eq!(note["code"], "demo-previewed");
    assert_eq!(note["severity_text"], "INFO");
    assert_eq!(note["severity_number"], 9);
    assert_eq!(
        note["ext"]["args"],
        json!({"apply_command": "demo trust /p --yes"})
    );
    assert_eq!(doc["value"]["granted"], true);
    assert_eq!(doc["error"], Value::Null);
}

#[test]
fn test_a_failure_has_no_value_and_no_type_and_the_error_is_a_line_with_its_fix_as_a_child() {
    let refused = catalog().line("demo", &Report::new("demo-refused"), &[]);
    let doc: Value = serde_json::to_value(Envelope::failure("demo", &[], &refused)).unwrap();
    assert_eq!(doc["tidemark"], 1);
    assert_eq!(doc["source"], "demo");
    assert_eq!(doc["type"], Value::Null);
    assert_eq!(doc["value"], Value::Null);
    assert_eq!(doc["notes"], json!([]));
    assert_eq!(doc["error"]["code"], "demo-refused");
    assert_eq!(doc["error"]["severity_text"], "ERROR");
    assert_eq!(doc["error"]["children"][0]["message"], "ask again");
    assert_eq!(doc["error"]["children"][0]["severity_text"], "INFO");
}

#[test]
fn test_a_document_is_pretty_and_a_stream_line_is_one_flushed_line() {
    let value = trust();
    let mut pretty = Vec::new();
    write_json(&mut pretty, &Envelope::answer("demo", &value, &[])).unwrap();
    assert!(String::from_utf8(pretty).unwrap().lines().count() > 1);
    let mut line = Vec::new();
    write_json_line(&mut line, &Envelope::answer("demo", &value, &[])).unwrap();
    let text = String::from_utf8(line).unwrap();
    assert_eq!(text.matches('\n').count(), 1, "{text}");
    assert!(text.ends_with("}\n"));
}

#[test]
fn test_a_stream_ends_with_a_line_carrying_the_error() {
    let refused = catalog().line("demo", &Report::new("demo-refused"), &[]);
    let value = trust();
    let mut out = Vec::new();
    write_json_line(&mut out, &Envelope::answer("demo", &value, &[])).unwrap();
    write_json_line(
        &mut out,
        &Envelope::<NoValue>::failure("demo", &[], &refused),
    )
    .unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["error"], Value::Null);
    assert_eq!(lines[0]["value"]["path"], "/p");
    assert_eq!(lines[1]["value"], Value::Null);
    assert_eq!(lines[1]["error"]["code"], "demo-refused");
}

#[test]
fn test_an_answer_that_failed_has_its_type_its_value_and_its_error_in_one_document() {
    let refused = catalog().line("demo", &Report::new("demo-refused"), &[]);
    let value = trust();
    let doc: Value =
        serde_json::to_value(Envelope::answer_failed("demo", &value, &[], &refused)).unwrap();
    assert_eq!(doc["tidemark"], 1);
    assert_eq!(doc["type"], "demo.v2.Trust");
    assert_eq!(doc["value"], json!({"path": "/p", "granted": true}));
    assert_eq!(doc["error"]["code"], "demo-refused");
}
