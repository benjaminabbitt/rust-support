//! What `diagnostic-read` reads of the lines this crate writes: each test
//! writes with `write_entry` and reads the result back.

use coded_diagnostic::{Report, Severity};
use diagnostic_read::{Diag, Read, Reader};
use diagnostic_read::{ExtRead, Versions};
use occurrence::{Counting, Mint};
use presentation::line::{Bug, Extension, Line, Rustc, Span};
use presentation::{write_entry, Catalog, Format, Source};
use serde::Deserialize;
use serde::Serialize;
use serde_json::{json, Value};
use tidemark::Registry;

const DEMO: Source = (
    "demo",
    "demo-broke = it broke at { $path }\n\
     demo-broke-fix = mend { $path }\n\
     demo-plain = plain\n",
);

fn catalog() -> Catalog {
    Catalog::en_us(&[DEMO]).expect("the demo catalog loads")
}

fn broke() -> Report {
    Report::new("demo-broke").arg("path", "/db")
}

/// A line as the catalog makes it: fix as a help child, args in ext.
fn line() -> Line {
    catalog().line("demo", &broke(), &[])
}

/// `line` as `write_entry` writes it in `format`.
fn written(line: &Line, format: Format) -> String {
    let mut out = Vec::new();
    write_entry(&mut out, format, line).expect("writes");
    String::from_utf8(out).expect("utf-8")
}

/// `line` as the JSON value its entry holds.
fn json_of(line: &Line) -> Value {
    serde_json::from_str(&written(line, Format::Json)).expect("one json line")
}

fn current(read: Read) -> Diag {
    match read {
        Read::Current(diag) => diag,
        other => panic!("not current: {other:?}"),
    }
}

#[derive(Serialize)]
struct Demo {
    label: String,
}

impl Extension for Demo {
    const KEY: &'static str = "demoapp";
    const TIDEMARK: u32 = 1;
}

#[test]
fn test_the_version_the_reader_reads_is_the_version_the_writer_writes() {
    assert_eq!(Reader::TIDEMARK, Line::TIDEMARK);
}

#[test]
fn test_a_current_json_entry_reads_as_current_with_every_field_it_wrote() {
    let mut said = line();
    said.id = Some(Counting::new().occurrence());
    said.ext = std::mem::take(&mut said.ext)
        .with_exit(3)
        .with_url("https://docs.example/demo#demo-broke");
    let text = written(&said, Format::Json);

    let diag = current(Reader::new().line(text.trim_end()));

    assert_eq!(diag.source.as_deref(), Some("demo"));
    assert_eq!(diag.message, "it broke at /db");
    assert_eq!(diag.code, "demo-broke");
    assert_eq!(diag.level, Severity::Error);
    assert_eq!(diag.id, said.id.map(|id| id.to_string()));
    assert_eq!(diag.rendered, said.rendered);
    assert_eq!(diag.ext.tidemark, Some(1));
    assert_eq!(diag.ext.args["path"], json!("/db"));
    assert_eq!(diag.ext.exit, Some(3));
    assert_eq!(
        diag.ext.url.as_deref(),
        Some("https://docs.example/demo#demo-broke")
    );
    assert_eq!(diag.from, 1);
}

#[test]
fn test_the_fix_a_line_carries_reads_as_a_help_child_without_a_code() {
    let diag = current(Reader::new().value(json_of(&line())));
    assert_eq!(diag.children.len(), 1);
    assert_eq!(diag.children[0].message, "mend /db");
    assert_eq!(diag.children[0].code, None);
    assert_eq!(diag.children[0].level, Severity::Help);
}

#[test]
fn test_a_fingerprint_and_tags_read_as_written() {
    let report = broke().with_identity(["path"]);
    let said = catalog().line("demo", &report, &[]);
    let diag = current(Reader::new().value(json_of(&said)));
    let print = diag.fingerprint.expect("a fingerprint");
    assert!(print.starts_with("v1:"), "{print}");
    assert_eq!(print.len(), 3 + 32);
    assert_eq!(diag.tags, Vec::<String>::new());
}

#[test]
fn test_every_level_the_writer_says_reads_back() {
    for level in Severity::ALL {
        let mut said = line();
        said.level = level;
        let diag = current(Reader::new().value(json_of(&said)));
        assert_eq!(diag.level, level);
    }
}

#[test]
fn test_a_bug_and_a_rustc_ext_read_as_values() {
    let mut said = line();
    said.level = Severity::Bug;
    said.ext = std::mem::take(&mut said.ext)
        .with_bug(Bug {
            version: "1.2.3".into(),
            build: "abc".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            toolchain: "1.96".into(),
            backtrace: String::new(),
        })
        .with_rustc(Rustc {
            code_explanation: None,
            spans: vec![Span {
                file_name: "a.rs".into(),
                ..Span::default()
            }],
        });
    let diag = current(Reader::new().value(json_of(&said)));
    assert_eq!(diag.ext.bug.expect("a bug")["version"], json!("1.2.3"));
    assert_eq!(
        diag.ext.rustc.expect("rustc")["spans"][0]["file_name"],
        json!("a.rs")
    );
}

#[test]
fn test_an_applications_extension_is_kept_raw_under_its_key() {
    let mut said = line();
    said.ext = std::mem::take(&mut said.ext)
        .with_extension(&Demo { label: "x".into() })
        .expect("a free key");
    let diag = current(Reader::new().value(json_of(&said)));
    assert_eq!(
        diag.ext.applications["demoapp"],
        json!({"tidemark": 1, "label": "x"})
    );
    assert!(!diag.ext.applications.contains_key("args"));
}

#[cfg(feature = "yaml")]
#[test]
fn test_a_yaml_entry_round_trips_to_the_same_diag_as_its_json_entry() {
    let said = line();
    let yaml = written(&said, Format::Yaml);
    let value: Value = serde_saphyr::from_str(&yaml).expect("a yaml document");
    assert_eq!(
        Reader::new().value(value),
        Reader::new().value(json_of(&said))
    );
}

#[test]
fn test_the_text_form_of_an_entry_is_text() {
    let plain = catalog().line("demo", &Report::new("demo-plain"), &[]);
    let text = written(&plain, Format::Text);
    assert_eq!(
        Reader::new().line(&text),
        Read::Text("demo: error: plain".into())
    );
}

#[test]
fn test_a_stream_of_entries_the_writer_wrote_reads_every_entry() {
    let mut out = Vec::new();
    for level in [Severity::Note, Severity::Warning, Severity::Error] {
        let mut said = line();
        said.level = level;
        write_entry(&mut out, Format::Json, &said).unwrap();
    }
    let text = String::from_utf8(out).unwrap();
    let levels: Vec<Severity> = Reader::new()
        .stream(&text)
        .map(|read| current(read).level)
        .collect();
    assert_eq!(levels, [Severity::Note, Severity::Warning, Severity::Error]);
}

#[test]
fn test_two_documents_on_one_line_are_two_pieces() {
    let one = written(&line(), Format::Json);
    let text = format!("{}{}", one.trim_end(), one);
    assert_eq!(Reader::new().stream(&text).count(), 2);
}

#[derive(Deserialize)]
struct AppV1 {
    label: String,
}

#[derive(Deserialize, Debug, PartialEq)]
struct AppV2 {
    label: String,
    weight: u32,
}

impl From<AppV1> for AppV2 {
    fn from(old: AppV1) -> AppV2 {
        AppV2 {
            label: old.label,
            weight: 0,
        }
    }
}

/// The application's own registry: its extension is at version 2, and
/// version 1 is still read.
fn versions() -> Versions<AppV2> {
    let registry = Registry::<AppV2>::builder(1, 2)
        .forward::<AppV1, AppV2>(1)
        .build()
        .expect("a registry");
    Versions::new(registry).load::<AppV1>(1).load::<AppV2>(2)
}

#[test]
fn test_an_older_extension_the_registry_knows_is_migrated_to_its_current_version() {
    let mut said = line();
    said.ext = std::mem::take(&mut said.ext)
        .with_extension(&Demo { label: "x".into() })
        .unwrap();
    let diag = current(Reader::new().value(json_of(&said)));

    let ExtRead::Current(read) = diag.extension("demoapp", &versions()) else {
        panic!("read")
    };

    assert_eq!(
        read.object,
        AppV2 {
            label: "x".into(),
            weight: 0
        }
    );
    assert_eq!((read.from, read.to, read.applied), (1, 2, vec![1]));
}
