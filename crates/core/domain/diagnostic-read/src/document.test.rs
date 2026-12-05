//! The envelope as the writer writes it, read.

use serde_json::{json, Value};

use crate::testing::current_value;
use crate::{Read, Reader};

fn envelope() -> Value {
    json!({
        "tidemark": 1,
        "source": "demo",
        "type": "demo.v2.Trust",
        "value": {"path": "/p"},
        "notes": [current_value()],
        "error": null
    })
}

#[test]
fn test_an_envelope_reads_its_source_type_value_and_notes_as_lines() {
    let document = Reader::new().document(envelope()).expect("an envelope");
    assert_eq!(document.source, "demo");
    assert_eq!(document.type_name.as_deref(), Some("demo.v2.Trust"));
    assert_eq!(document.value, json!({"path": "/p"}));
    assert_eq!(document.error, None);
    assert!(
        matches!(document.notes[..], [Read::Current(_)]),
        "{:?}",
        document.notes
    );
}

#[test]
fn test_a_failure_envelope_reads_its_error_as_a_line_and_has_no_value() {
    let mut value = envelope();
    value["type"] = Value::Null;
    value["value"] = Value::Null;
    value["notes"] = json!([]);
    value["error"] = current_value();
    let document = Reader::new().document(value).expect("an envelope");
    assert_eq!(document.type_name, None);
    assert_eq!(document.value, Value::Null);
    assert!(document.notes.is_empty());
    assert!(matches!(document.error, Some(Read::Current(_))));
}

#[test]
fn test_an_envelope_of_a_newer_version_is_not_read() {
    let mut value = envelope();
    value["tidemark"] = json!(2);
    assert_eq!(Reader::new().document(value), None);
}

#[test]
fn test_an_unstamped_object_or_one_missing_a_field_is_not_an_envelope() {
    let mut unstamped = envelope();
    unstamped.as_object_mut().unwrap().remove("tidemark");
    assert_eq!(Reader::new().document(unstamped), None);
    let mut no_notes = envelope();
    no_notes.as_object_mut().unwrap().remove("notes");
    assert_eq!(Reader::new().document(no_notes), None);
}
