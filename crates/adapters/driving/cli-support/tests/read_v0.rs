//! What `diagnostic-read` reads of the shapes this crate wrote before the
//! line (`say_failure`, `say_notices`, `say_warning`), and of a stream that
//! mixes them with current lines: each test writes with the real function
//! and reads the result back.

use cli_support::{say_failure, say_notices, say_warning};
use coded_diagnostic::{Diagnostic, Report, Severity};
use diagnostic_read::{Diag, Read, Reader};
use presentation::line::Line;
use presentation::{write_entry, write_json_line, Catalog, Format, Source};
use serde_json::{json, Value};

const DEMO: Source = (
    "demo",
    "demo-broke = it broke at { $path }\n\
     demo-broke-fix = mend { $path }\n\
     demo-busy = the store is busy\n\
     demo-busy-fix = wait\n\
     demo-note = just so\n\
     demo-note-fix = do it\n\
     demo-plain = plain\n",
);

fn catalog() -> Catalog {
    Catalog::en_us(&[DEMO]).expect("the demo catalog loads")
}

fn broke() -> Report {
    Report::new("demo-broke").arg("path", "/db")
}

fn line() -> Line {
    catalog().line("demo", &broke(), &[])
}

fn written(line: &Line, format: Format) -> String {
    let mut out = Vec::new();
    write_entry(&mut out, format, line).expect("writes");
    String::from_utf8(out).expect("utf-8")
}

fn json_of(line: &Line) -> Value {
    serde_json::from_str(&written(line, Format::Json)).expect("one json line")
}

fn current(read: Read) -> Diag {
    match read {
        Read::Current(diag) => diag,
        other => panic!("not current: {other:?}"),
    }
}

fn said_failure(refusals: &[Box<dyn Diagnostic>]) -> String {
    let mut out = Vec::new();
    say_failure(
        "demo",
        Format::Json,
        &catalog(),
        &broke(),
        refusals,
        &mut out,
    )
    .unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn test_a_pretty_failure_with_its_fix_and_refusals_reads_as_an_error_with_children() {
    let refusals: Vec<Box<dyn Diagnostic>> = vec![Box::new(Report::new("demo-busy"))];
    let text = said_failure(&refusals);
    assert!(text.lines().count() > 1, "pretty: {text}");

    let diag = current(Reader::new().line(&text));

    assert_eq!(diag.from, 0);
    assert_eq!(diag.source, None);
    assert_eq!(diag.level, Severity::Error);
    assert_eq!(diag.code, "demo-broke");
    assert_eq!(diag.message, "it broke at /db");
    assert_eq!(diag.ext.args["path"], json!("/db"));
    assert_eq!(diag.ext.tidemark, None);
    let [fix, refusal] = diag.children.as_slice() else {
        panic!("{:?}", diag.children)
    };
    assert_eq!((fix.level, fix.code.as_deref()), (Severity::Help, None));
    assert_eq!(fix.message, "mend /db");
    assert_eq!(refusal.level, Severity::Error);
    assert_eq!(refusal.code.as_deref(), Some("demo-busy"));
    assert_eq!(refusal.message, "the store is busy");
    assert_eq!(refusal.children.len(), 1, "the refusal's own fix");
    assert_eq!(refusal.children[0].message, "wait");
}

#[test]
fn test_a_failure_without_a_fix_or_refusals_has_no_children() {
    let mut out = Vec::new();
    let plain = Report::new("demo-plain");
    say_failure("demo", Format::Json, &catalog(), &plain, &[], &mut out).unwrap();
    let diag = current(Reader::new().line(&String::from_utf8(out).unwrap()));
    assert_eq!(diag.code, "demo-plain");
    assert!(diag.children.is_empty());
}

#[test]
fn test_a_v0_notice_reads_as_a_warning_from_its_program_with_its_remedy_as_help() {
    let mut out = Vec::new();
    say_notices(
        &[Report::new("demo-note")],
        "demo",
        Format::Json,
        &catalog(),
        &mut out,
    );
    let text = String::from_utf8(out).unwrap();

    let diag = current(Reader::new().line(text.trim_end()));

    assert_eq!(diag.from, 0);
    assert_eq!(diag.level, Severity::Warning);
    assert_eq!(diag.source.as_deref(), Some("demo"));
    assert_eq!(diag.code, "demo-note");
    assert_eq!(diag.message, "just so");
    assert_eq!(diag.children.len(), 1);
    assert_eq!(diag.children[0].level, Severity::Help);
    assert_eq!(diag.children[0].message, "do it");
}

#[test]
fn test_a_v0_notice_without_a_remedy_has_no_children() {
    let mut out = Vec::new();
    say_notices(
        &[Report::new("demo-plain")],
        "demo",
        Format::Json,
        &catalog(),
        &mut out,
    );
    let diag = current(Reader::new().line(String::from_utf8(out).unwrap().trim_end()));
    assert!(diag.children.is_empty());
}

#[test]
fn test_a_v0_notice_sent_as_an_envelope_reads_as_an_error_by_design() {
    // Known loss: an envelope names no level, and a warning said as one
    // (`say_warning`, a consumer's compact envelope) cannot be told from a
    // failure. Read as an error, the safe side.
    let mut pretty = Vec::new();
    say_warning(
        &Report::new("demo-note"),
        "demo",
        Format::Json,
        &catalog(),
        &mut pretty,
    );
    let mut compact = Vec::new();
    write_json_line(&mut compact, &catalog().envelope(&Report::new("demo-note"))).unwrap();
    for text in [pretty, compact] {
        let diag = current(Reader::new().line(String::from_utf8(text).unwrap().trim()));
        assert_eq!(diag.level, Severity::Error);
        assert_eq!(diag.code, "demo-note");
        assert_eq!(diag.message, "just so");
        assert_eq!(diag.from, 0);
    }
}

#[test]
fn test_a_stream_of_mixed_lines_reads_each_piece_in_order() {
    let current_line = written(&line(), Format::Json);
    let mut newer = json_of(&line());
    newer["tidemark"] = json!(7);
    let pretty = said_failure(&[]);
    let text = format!("starting\n{current_line}\n{pretty}{newer}\n{{broken\n{current_line}done");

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
