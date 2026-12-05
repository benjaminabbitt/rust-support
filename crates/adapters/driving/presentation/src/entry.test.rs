//! Entries: one buffer, one write, flushed.

use std::io::{self, Write};

use coded_diagnostic::Severity;
use serde_json::Value;

use super::{write_entry, write_entry_styled};
use crate::line::{Child, Ext, Line};
use crate::{Format, Style};

fn line(message: &str) -> Line {
    Line {
        source: "demo".to_string(),
        message: message.to_string(),
        code: "demo-broke".to_string(),
        level: Severity::Error,
        tags: Vec::new(),
        id: None,
        fingerprint: None,
        children: vec![Child {
            message: "mend it".to_string(),
            code: None,
            level: Severity::Info,
            children: Vec::new(),
            rendered: None,
        }],
        rendered: None,
        ext: Ext::default(),
    }
}

/// Records each `write` and `flush` it is given.
#[derive(Default)]
struct Recorder {
    writes: Vec<Vec<u8>>,
    flushes: usize,
    flushed_writes: usize,
}

impl Write for Recorder {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writes.push(buf.to_vec());
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        self.flushed_writes = self.writes.len();
        Ok(())
    }
}

#[test]
fn test_a_json_entry_is_one_compact_line_in_one_write_then_flushed() {
    let mut out = Recorder::default();
    write_entry(&mut out, Format::Json, &line("it broke")).unwrap();
    assert_eq!(out.writes.len(), 1, "one write_all, one write");
    assert_eq!(out.flushes, 1);
    assert_eq!(out.flushed_writes, 1, "flushed after the write");
    let text = String::from_utf8(out.writes.remove(0)).unwrap();
    assert!(text.ends_with('\n'));
    assert_eq!(text.matches('\n').count(), 1, "{text}");
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["message"], "it broke");
}

#[test]
fn test_a_message_with_newlines_stays_one_json_line() {
    let mut out = Recorder::default();
    write_entry(&mut out, Format::Json, &line("two\nlines")).unwrap();
    let text = String::from_utf8(out.writes.remove(0)).unwrap();
    assert_eq!(text.matches('\n').count(), 1, "{text}");
}

#[test]
fn test_a_text_entry_is_its_words_in_one_write_then_flushed() {
    let mut out = Recorder::default();
    write_entry(&mut out, Format::Text, &line("it broke")).unwrap();
    assert_eq!(out.writes.len(), 1);
    assert_eq!(out.flushes, 1);
    assert_eq!(
        String::from_utf8(out.writes.remove(0)).unwrap(),
        "demo: error: it broke\n  note: mend it\n"
    );
}

#[test]
fn test_write_entry_styled_dresses_the_text_form_only() {
    let colour = Style {
        color: true,
        symbols: false,
    };
    let mut text = Vec::new();
    write_entry_styled(&mut text, Format::Text, &line("it broke"), colour).unwrap();
    assert!(String::from_utf8(text)
        .unwrap()
        .contains("\u{1b}[1;31merror"));
    let mut json = Vec::new();
    write_entry_styled(&mut json, Format::Json, &line("it broke"), colour).unwrap();
    assert!(!String::from_utf8(json).unwrap().contains('\u{1b}'));
}

#[test]
fn test_entries_follow_each_other_in_call_order() {
    let mut out = Vec::new();
    write_entry(&mut out, Format::Json, &line("first")).unwrap();
    write_entry(&mut out, Format::Json, &line("second")).unwrap();
    let text = String::from_utf8(out).unwrap();
    let messages: Vec<String> = text
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["message"].to_string())
        .collect();
    assert_eq!(messages, ["\"first\"", "\"second\""]);
}

/// A writer that fails.
struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn test_a_failed_write_is_the_callers_error() {
    let error = write_entry(&mut Broken, Format::Json, &line("x")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}

#[cfg(feature = "yaml")]
mod yaml {
    use super::*;

    #[test]
    fn test_a_yaml_entry_is_one_document_that_begins_with_dashes() {
        let mut out = Recorder::default();
        write_entry(&mut out, Format::Yaml, &line("it broke")).unwrap();
        assert_eq!(out.writes.len(), 1);
        assert_eq!(out.flushes, 1);
        let text = String::from_utf8(out.writes.remove(0)).unwrap();
        assert!(text.starts_with("---\n"), "{text}");
    }

    #[test]
    fn test_a_yaml_entry_holds_what_the_json_one_does() {
        let mut yaml = Vec::new();
        write_entry(&mut yaml, Format::Yaml, &line("it broke")).unwrap();
        let read: Value =
            serde_saphyr::from_str(&String::from_utf8(yaml).unwrap()).expect("a yaml document");
        let mut json = Vec::new();
        write_entry(&mut json, Format::Json, &line("it broke")).unwrap();
        let written: Value = serde_json::from_slice(&json).unwrap();
        assert_eq!(read, written);
    }

    #[test]
    fn test_yaml_entries_are_separate_documents() {
        let mut out = Vec::new();
        write_entry(&mut out, Format::Yaml, &line("first")).unwrap();
        write_entry(&mut out, Format::Yaml, &line("second")).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches("---\n").count(), 2, "{text}");
    }
}
