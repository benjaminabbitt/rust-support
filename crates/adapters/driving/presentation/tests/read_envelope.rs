//! What `diagnostic-read` reads of the documents this crate writes: each
//! test writes an `Envelope` and reads the result back.

use coded_diagnostic::{Report, Severity};
use diagnostic_read::{Read, Reader};
use presentation::{write_json, Catalog, Envelope, NoValue, Source, Typed};
use serde::Serialize;
use serde_json::{json, Value};

const DEMO: Source = (
    "demo",
    "demo-previewed = nothing changed; run `{ $apply_command }`\n\
     demo-refused = it was refused\n",
);

#[derive(Serialize)]
struct Trust {
    path: String,
}

impl Typed for Trust {
    const TYPE: &'static str = "demo.v2.Trust";
}

fn catalog() -> Catalog {
    Catalog::en_us(&[DEMO]).expect("the demo catalog loads")
}

fn written<T: Serialize>(envelope: &Envelope<'_, T>) -> Value {
    let mut out = Vec::new();
    write_json(&mut out, envelope).expect("writes");
    serde_json::from_slice(&out).expect("one document")
}

// The reader's version of the envelope is the writer's: a test holds the
// two together, since diagnostic-read cannot depend on presentation.
#[test]
fn test_the_reader_reads_the_version_the_writer_stamps() {
    assert_eq!(Envelope::<NoValue>::TIDEMARK, Reader::ENVELOPE_TIDEMARK);
}

#[test]
fn test_an_answer_with_a_preview_note_reads_back() {
    let preview = Report::new("demo-previewed")
        .with_severity(Severity::Info)
        .arg("apply_command", "demo trust --yes");
    let note = catalog().line("demo", &preview, &[]);
    let value = Trust { path: "/p".into() };
    let document = Reader::new()
        .document(written(&Envelope::answer(
            "demo",
            &value,
            std::slice::from_ref(&note),
        )))
        .expect("an envelope");
    assert_eq!(document.type_name.as_deref(), Some("demo.v2.Trust"));
    assert_eq!(document.value, json!({"path": "/p"}));
    let [Read::Current(note)] = &document.notes[..] else {
        panic!("one current note: {:?}", document.notes);
    };
    assert_eq!(note.code, "demo-previewed");
    assert_eq!(note.level, Severity::Info);
    assert_eq!(note.ext.args["apply_command"], "demo trust --yes");
}

#[test]
fn test_a_failure_reads_back_with_its_error_and_no_value() {
    let refused = catalog().line("demo", &Report::new("demo-refused"), &[]);
    let document = Reader::new()
        .document(written(&Envelope::failure("demo", &[], &refused)))
        .expect("an envelope");
    assert_eq!(document.value, Value::Null);
    let Some(Read::Current(error)) = document.error else {
        panic!("a current error");
    };
    assert_eq!(error.level, Severity::Error);
    assert_eq!(error.code, "demo-refused");
}
