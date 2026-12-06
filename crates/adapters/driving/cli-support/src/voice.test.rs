//! The voice: under text a diagnostic is one entry on the error stream;
//! under a structured format it is collected into the one document the
//! command prints on standard output.

use std::io::{self, Write};
use std::sync::Arc;

use coded_diagnostic::{Docs, Report, Severity};
use exit_code::Exit;
use occurrence::{Counting, Mint, Trace};
use presentation::{Catalog, Format, Style};
use serde_json::{json, Value};

use super::{BugInfo, Said, Voice};
use crate::{parse_failure, Failure, Parsed};

const DEMO: presentation::Source = (
    "demo",
    "demo-broke = it broke\n\
     demo-broke-fix = mend it\n\
     demo-gap = gap in { $file }\n\
     demo-gap-fix = fill { $file }\n\
     demo-plain = nothing to add\n",
);

fn catalog() -> Catalog {
    Catalog::en_us(&[crate::EN_US, DEMO]).expect("the catalog loads")
}

fn broke() -> Report {
    Report::new("demo-broke")
}

fn gap() -> Report {
    Report::new("demo-gap").arg("file", "a.rs")
}

fn said_by(voice: &Voice<'_>, said: Said<'_>) -> String {
    let mut err = Vec::new();
    voice.say(said, &mut err).expect("written");
    String::from_utf8(err).expect("utf-8")
}

/// The line `said` is, as JSON.
fn json_line(voice: &Voice<'_>, said: Said<'_>) -> Value {
    serde_json::to_value(voice.line(said)).expect("a line serializes")
}

#[test]
fn test_a_notice_under_text_is_a_warning_with_its_fix_as_a_note() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    assert_eq!(
        said_by(&voice, Said::Notice(&broke())),
        "demo: warning: it broke\n  note: mend it\n"
    );
}

#[test]
fn test_a_notice_that_states_a_severity_keeps_it() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    let note = broke().with_severity(Severity::Info);
    assert_eq!(
        said_by(&voice, Said::Notice(&note)),
        "demo: note: it broke\n  note: mend it\n"
    );
    let warning = Report::new("demo-plain").with_severity(Severity::Warn);
    assert_eq!(
        said_by(&voice, Said::Notice(&warning)),
        "demo: warning: nothing to add\n"
    );
}

#[test]
fn test_an_error_keeps_the_severity_the_diagnostic_states() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    assert_eq!(
        said_by(&voice, Said::Error(&Report::new("demo-plain"))),
        "demo: error: nothing to add\n"
    );
    let warned = Report::new("demo-plain").with_severity(Severity::Warn);
    assert_eq!(
        said_by(&voice, Said::Error(&warned)),
        "demo: warning: nothing to add\n"
    );
}

#[test]
fn test_under_json_a_notice_is_a_line_at_severity_warn() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let line = json_line(&voice, Said::Notice(&broke()));
    assert_eq!(line["tidemark"], 1);
    assert_eq!(line["source"], "demo");
    assert_eq!(line["code"], "demo-broke");
    assert_eq!(line["message"], "it broke");
    assert_eq!(line["severity_text"], "WARN");
    assert_eq!(line["severity_number"], 13);
    assert_eq!(line["children"][0]["severity_text"], "INFO");
    assert_eq!(line["children"][0]["message"], "mend it");
    assert_eq!(line["ext"]["tidemark"], 1);
    assert_eq!(line["ext"]["args"], json!({}));
    assert!(line.get("id").is_none(), "no mint, no id");
    assert!(line["ext"].get("trace").is_none());
    assert!(line.get("spans").is_none());
}

#[test]
fn test_rendered_is_the_plain_text_even_when_the_text_form_is_dressed() {
    let catalog = catalog();
    let dressed = Style {
        color: true,
        symbols: true,
    };
    let voice = Voice::new("demo", Format::Json, &catalog).style(dressed);
    let line = json_line(&voice, Said::Error(&broke()));
    assert_eq!(line["rendered"], "demo: error: it broke\n  note: mend it\n");
    let text = said_by(
        &Voice::new("demo", Format::Text, &catalog).style(dressed),
        Said::Error(&broke()),
    );
    assert!(
        text.contains("\u{1b}[1;31m\u{2716}\u{FE0E} error\u{1b}[0m"),
        "{text:?}"
    );
}

#[test]
fn test_json_carries_no_escape_codes_whatever_the_style() {
    let catalog = catalog();
    let dressed = Style {
        color: true,
        symbols: true,
    };
    let voice = Voice::new("demo", Format::Json, &catalog).style(dressed);
    assert!(!said_by(&voice, Said::Error(&broke())).contains('\u{1b}'));
}

/// Counts the writes it is given.
#[derive(Default)]
struct Recorder {
    writes: usize,
    flushes: usize,
}

impl Write for Recorder {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writes += 1;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        Ok(())
    }
}

#[test]
fn test_a_text_entry_is_one_write_and_one_flush() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    let mut out = Recorder::default();
    voice.say(Said::Error(&broke()), &mut out).unwrap();
    assert_eq!((out.writes, out.flushes), (1, 1));
}

#[test]
fn test_a_diagnostic_that_declares_an_identity_has_a_fingerprint() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let line = json_line(&voice, Said::Error(&gap().with_identity(["file"])));
    let print = line["fingerprint"].as_str().expect("a fingerprint");
    assert!(print.starts_with("v1:"), "{print}");
    assert!(json_line(&voice, Said::Error(&gap()))
        .get("fingerprint")
        .is_none());
}

#[test]
fn test_a_diagnostic_s_tags_are_the_lines() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let line = json_line(&voice, Said::Notice(&broke().with_tag("deprecated")));
    assert_eq!(line["tags"], json!(["deprecated"]));
}

#[test]
fn test_a_mint_gives_each_line_its_own_id() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog).mint(Arc::new(Counting::new()));
    let first = json_line(&voice, Said::Error(&broke()));
    let second = json_line(&voice, Said::Error(&broke()));
    let expected = Counting::new();
    assert_eq!(first["id"], json!(expected.occurrence().to_string()));
    assert_eq!(second["id"], json!(expected.occurrence().to_string()));
    assert_ne!(first["id"], second["id"]);
}

#[test]
fn test_a_trace_is_in_every_lines_ext() {
    let catalog = catalog();
    let mint = Counting::new();
    let trace = Trace::root(&mint);
    let voice = Voice::new("demo", Format::Json, &catalog).trace(trace.clone());
    let line = json_line(&voice, Said::Error(&broke()));
    assert_eq!(
        line["ext"]["trace"]["trace_id"],
        json!(trace.trace_id().to_string())
    );
    assert_eq!(
        line["ext"]["trace"]["span_id"],
        json!(trace.span_id().to_string())
    );
}

#[test]
fn test_the_url_comes_from_the_docs_the_voice_was_given_and_this_crates_and_presentations() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog)
        .docs(&[("demo", Docs::anchored("https://docs.test/demo.md"))]);
    let line = json_line(&voice, Said::Error(&broke()));
    assert_eq!(line["ext"]["url"], "https://docs.test/demo.md#demo-broke");
    let usage = parse_usage();
    let line = json_line(&voice, Said::Usage(&usage));
    assert_eq!(
        line["ext"]["url"],
        "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/cli-support.md#cli-support-usage"
    );
    let unknown = presentation::Unrendered::Unknown {
        code: "x".to_string(),
    };
    let line = json_line(&voice, Said::Error(&unknown));
    assert_eq!(
        line["ext"]["url"],
        "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/presentation.md#presentation-unknown-code"
    );
}

#[test]
fn test_a_voice_is_shared_by_threads_and_each_line_has_its_own_id() {
    fn is_sync<T: Sync>() {}
    is_sync::<Voice<'static>>();
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog).mint(Arc::new(Counting::new()));
    let ids: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let line = json_line(&voice, Said::Error(&broke()));
                    line["id"].as_str().expect("an id").to_string()
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 4, "{ids:?}");
}

// ---------------------------------------------------------------- failures

fn failure() -> Failure {
    Failure::new(broke(), Exit::FAILED).with_refusal(gap())
}

#[test]
fn test_a_failure_is_one_line_with_its_exit_and_its_refusals_as_children() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let line = json_line(&voice, Said::Failure(&failure()));
    assert_eq!(line["severity_text"], "ERROR");
    assert_eq!(line["ext"]["exit"], 32);
    let children: Vec<(&str, &str)> = line["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["severity_text"].as_str().unwrap(),
                c["message"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(children, [("INFO", "mend it"), ("ERROR", "gap in a.rs")]);
    assert_eq!(line["children"][1]["code"], "demo-gap");
    assert_eq!(line["children"][1]["children"][0]["message"], "fill a.rs");
}

#[test]
fn test_a_failure_under_text_is_its_words_with_each_refusal_indented() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    assert_eq!(
        said_by(&voice, Said::Failure(&failure())),
        concat!(
            "demo: error: it broke\n",
            "  note: mend it\n",
            "  error: gap in a.rs\n",
            "    note: fill a.rs\n"
        )
    );
}

#[test]
fn test_a_bug_is_said_fatal_and_tagged_bug_with_its_report() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog).bug_info(BugInfo {
        version: "1.2.3".to_string(),
        build: "abc1234".to_string(),
        toolchain: "rustc 1.96.0".to_string(),
    });
    let bug = Failure::bug(Report::new("demo-plain"));
    let line = json_line(&voice, Said::Failure(&bug));
    assert_eq!(line["severity_text"], "FATAL");
    assert_eq!(line["tags"], json!(["bug"]));
    assert_eq!(line["ext"]["exit"], 47);
    let report = &line["ext"]["bug"];
    assert_eq!(report["version"], "1.2.3");
    assert_eq!(report["build"], "abc1234");
    assert_eq!(report["toolchain"], "rustc 1.96.0");
    assert_eq!(report["os"], std::env::consts::OS);
    assert_eq!(report["arch"], std::env::consts::ARCH);
    assert_eq!(report["backtrace"], json!(bug.backtrace.clone().unwrap()));
    assert!(!report["backtrace"].as_str().unwrap().is_empty());
}

#[test]
fn test_a_bug_under_text_is_an_internal_error_with_its_report() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog).bug_info(BugInfo {
        version: "1.2.3".to_string(),
        build: "abc1234".to_string(),
        toolchain: "rustc 1.96.0".to_string(),
    });
    let mut bug = Failure::bug(Report::new("demo-plain"));
    bug.backtrace = Some("0: main".to_string());
    assert_eq!(
        said_by(&voice, Said::Failure(&bug)),
        format!(
            concat!(
                "demo: internal error: nothing to add\n",
                "  version: 1.2.3\n",
                "  build: abc1234\n",
                "  os: {} {}\n",
                "  toolchain: rustc 1.96.0\n",
                "  backtrace:\n",
                "    0: main\n"
            ),
            std::env::consts::OS,
            std::env::consts::ARCH
        )
    );
}

#[test]
fn test_a_bug_without_info_says_unknown() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let line = json_line(
        &voice,
        Said::Failure(&Failure::bug(Report::new("demo-plain"))),
    );
    assert_eq!(line["ext"]["bug"]["version"], "unknown");
    assert_eq!(line["ext"]["bug"]["build"], "unknown");
    assert_eq!(line["ext"]["bug"]["toolchain"], "unknown");
}

#[test]
fn test_an_error_of_severity_bug_has_a_report_without_a_backtrace() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let defect = Report::new("demo-plain").with_severity(Severity::Fatal);
    let line = json_line(&voice, Said::Error(&defect));
    assert_eq!(line["severity_text"], "FATAL");
    assert_eq!(line["ext"]["bug"]["backtrace"], "");
}

#[test]
fn test_failure_bug_ends_broken_with_a_backtrace() {
    let bug = Failure::bug(Report::new("demo-plain"));
    assert!(bug.is_bug());
    assert_eq!(bug.exit, Exit::BROKEN);
    assert!(bug.refusals.is_empty());
    assert!(!bug.backtrace.as_deref().unwrap_or_default().is_empty());
    assert!(!Failure::new(Report::new("demo-plain"), Exit::FAILED).is_bug());
}

// ---------------------------------------------------------------- usage

fn parse_usage() -> crate::Usage {
    let command = clap::Command::new("demo");
    let error = command
        .try_get_matches_from(["demo", "--bogus"])
        .expect_err("an unknown flag");
    match parse_failure(&error) {
        Parsed::Usage(usage) => usage,
        Parsed::Answer(text) => panic!("not an answer: {text}"),
    }
}

#[test]
fn test_a_usage_error_is_said_as_an_error_with_its_hint_as_a_note() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    let text = said_by(&voice, Said::Usage(&parse_usage()));
    assert!(
        text.starts_with("demo: error: unexpected argument '--bogus' found\n  note: Usage: demo"),
        "{text}"
    );
}

#[test]
fn test_a_usage_error_under_json_is_one_line_with_the_refused_exit() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let line = json_line(&voice, Said::Usage(&parse_usage()));
    assert_eq!(line["code"], "cli-support-usage");
    assert_eq!(line["severity_text"], "ERROR");
    assert_eq!(line["ext"]["exit"], 48);
    assert_eq!(line["message"], "unexpected argument '--bogus' found");
}

#[test]
fn test_a_closed_stream_is_the_write_error() {
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    assert!(voice.say(Said::Error(&broke()), &mut Closed).is_err());
}

// ------------------------------------------------- the structured document

#[derive(serde::Serialize)]
struct Answer {
    n: u32,
}

impl presentation::Typed for Answer {
    const TYPE: &'static str = "demo.cli.v1.Answer";
}

fn answered(voice: &Voice<'_>) -> (String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    voice.say(Said::Notice(&broke()), &mut err).unwrap();
    voice
        .answer(&mut out, &Answer { n: 7 }, |w| w.write_all(b"seven\n"))
        .unwrap();
    (
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn test_under_json_a_notice_joins_the_answer_and_nothing_is_said_on_the_error_stream() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let (out, err) = answered(&voice);
    assert_eq!(err, "");
    let doc: Value = serde_json::from_str(&out).expect("one document");
    assert_eq!(doc["tidemark"], 1);
    assert_eq!(doc["source"], "demo");
    assert_eq!(doc["type"], "demo.cli.v1.Answer");
    assert_eq!(doc["value"], json!({"n": 7}));
    assert_eq!(doc["error"], Value::Null);
    assert_eq!(doc["notes"].as_array().unwrap().len(), 1);
    assert_eq!(doc["notes"][0]["code"], "demo-broke");
    assert_eq!(doc["notes"][0]["severity_text"], "WARN");
}

#[test]
fn test_under_text_the_notice_goes_to_the_error_stream_and_the_answer_is_the_words() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    let (out, err) = answered(&voice);
    assert_eq!(out, "seven\n");
    assert_eq!(err, "demo: warning: it broke\n  note: mend it\n");
}

#[test]
fn test_an_answer_with_nothing_said_has_empty_notes() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let mut out = Vec::new();
    voice
        .answer(&mut out, &Answer { n: 1 }, |_| panic!("text"))
        .unwrap();
    let doc: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(doc["notes"], json!([]));
}

#[test]
fn test_notes_are_said_once_the_next_answer_has_only_what_was_said_since() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog).stream();
    let mut out = Vec::new();
    let mut err = Vec::new();
    voice.say(Said::Notice(&broke()), &mut err).unwrap();
    voice
        .answer(&mut out, &Answer { n: 1 }, |_| panic!())
        .unwrap();
    voice
        .answer(&mut out, &Answer { n: 2 }, |_| panic!())
        .unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "a stream is one envelope a line");
    assert_eq!(lines[0]["notes"].as_array().unwrap().len(), 1);
    assert_eq!(lines[1]["notes"], json!([]));
    assert_eq!(lines[1]["value"], json!({"n": 2}));
}

#[test]
fn test_under_json_a_failure_is_the_error_of_a_document_without_a_value() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    voice.say(Said::Notice(&gap()), &mut err).unwrap();
    voice.say(Said::Failure(&failure()), &mut err).unwrap();
    assert!(err.is_empty());
    voice.close(&mut out).unwrap();
    let doc: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(doc["value"], Value::Null);
    assert_eq!(doc["type"], Value::Null);
    assert_eq!(doc["notes"][0]["code"], "demo-gap");
    assert_eq!(doc["error"]["code"], "demo-broke");
    assert_eq!(doc["error"]["severity_text"], "ERROR");
    assert_eq!(doc["error"]["children"][0]["message"], "mend it");
    assert_eq!(doc["error"]["ext"]["exit"], 32);
}

#[test]
fn test_closing_with_no_failure_says_nothing_and_under_text_either() {
    let catalog = catalog();
    for format in [Format::Json, Format::Text] {
        let voice = Voice::new("demo", format, &catalog);
        let mut out = Vec::new();
        voice.close(&mut out).unwrap();
        assert!(out.is_empty(), "{format:?}");
    }
}

#[test]
fn test_a_failure_under_text_is_said_on_the_error_stream_and_close_adds_nothing() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    voice.say(Said::Failure(&failure()), &mut err).unwrap();
    voice.close(&mut out).unwrap();
    assert!(out.is_empty());
    assert!(String::from_utf8(err)
        .unwrap()
        .starts_with("demo: error: it broke"));
}

#[test]
fn test_a_stream_ends_with_one_line_carrying_the_error() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog).stream();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    voice
        .answer(&mut out, &Answer { n: 1 }, |_| panic!())
        .unwrap();
    voice.say(Said::Failure(&failure()), &mut err).unwrap();
    voice.close(&mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert_eq!(lines[1]["error"]["code"], "demo-broke");
    assert_eq!(lines[1]["value"], Value::Null);
}

// A preview is said as an INFO notice whose code is the program's
// `<prog>-previewed` and whose arg `apply_command` names what applies it.
#[test]
fn test_a_preview_is_an_info_note_with_the_command_that_applies_it() {
    let catalog = Catalog::en_us(&[
        crate::EN_US,
        (
            "demo",
            "demo-previewed = nothing changed; run `{ $apply_command }` to apply it\n",
        ),
    ])
    .unwrap();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let preview = Report::new("demo-previewed")
        .with_severity(Severity::Info)
        .arg("apply_command", "demo do --yes");
    let mut err = Vec::new();
    let mut out = Vec::new();
    voice.say(Said::Notice(&preview), &mut err).unwrap();
    voice
        .answer(&mut out, &Answer { n: 1 }, |_| panic!())
        .unwrap();
    let doc: Value = serde_json::from_slice(&out).unwrap();
    let note = &doc["notes"][0];
    assert_eq!(note["code"], "demo-previewed");
    assert_eq!(note["severity_text"], "INFO");
    assert_eq!(note["ext"]["args"]["apply_command"], "demo do --yes");
}

#[test]
fn test_under_json_an_answer_that_failed_is_one_document_with_its_value_and_its_error() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    voice.say(Said::Notice(&gap()), &mut err).unwrap();
    voice.say(Said::Failure(&failure()), &mut err).unwrap();
    voice
        .answer_failed(&mut out, &Answer { n: 7 }, |_| panic!("text"))
        .unwrap();
    voice.close(&mut out).unwrap();
    assert!(err.is_empty());
    let doc: Value = serde_json::from_slice(&out).expect("one document, not two");
    assert_eq!(doc["type"], "demo.cli.v1.Answer");
    assert_eq!(doc["value"], json!({"n": 7}));
    assert_eq!(doc["notes"][0]["code"], "demo-gap");
    assert_eq!(doc["error"]["code"], "demo-broke");
    assert_eq!(doc["error"]["ext"]["exit"], 32);
}

#[test]
fn test_under_text_an_answer_that_failed_is_the_value_on_out_and_the_error_on_err() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Text, &catalog);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    voice.say(Said::Failure(&failure()), &mut err).unwrap();
    voice
        .answer_failed(&mut out, &Answer { n: 7 }, |w| w.write_all(b"seven\n"))
        .unwrap();
    voice.close(&mut out).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "seven\n");
    assert!(String::from_utf8(err)
        .unwrap()
        .starts_with("demo: error: it broke"));
}

#[test]
fn test_under_a_stream_an_answer_that_failed_is_one_line_and_close_adds_none() {
    let catalog = catalog();
    let voice = Voice::new("demo", Format::Json, &catalog).stream();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    voice.say(Said::Failure(&failure()), &mut err).unwrap();
    voice
        .answer_failed(&mut out, &Answer { n: 7 }, |_| panic!("text"))
        .unwrap();
    voice.close(&mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(doc["value"], json!({"n": 7}));
    assert_eq!(doc["error"]["code"], "demo-broke");
}
