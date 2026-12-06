//! One diagnostic as one structured line: rustc-like at the top level
//! (`message`, `code`, `level`, `children`, `rendered`), with the
//! program, the line's version and everything application-specific beside
//! it.

use std::fmt;

use coded_diagnostic::Severity;
use occurrence::OccurrenceId;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::ext::ExtAt;
pub use crate::ext::{Bug, Ext, Extension, Rustc, Span, SpanText, TraceContext, RESERVED};
use crate::{Fingerprint, Style};

/// A diagnostic as it is written on the error stream, its fields in this
/// order: `tidemark` (the line's version, [`Line::TIDEMARK`]), `source`
/// (the program), `message`, `code` (a string), `severity_text` and
/// `severity_number` (OpenTelemetry's: `INFO` 9, `WARN` 13, `ERROR` 17,
/// `FATAL` 21 ...; a defect in the program is `FATAL`, tagged `bug`), `tags`, `id` (the occurrence, left out
/// when there is none), `fingerprint` (left out when the diagnostic names
/// no identity), `children`, `rendered` and `ext`. There is no `spans`:
/// spans are rustc's and live in `ext.rustc`.
#[derive(Clone, Debug)]
pub struct Line {
    /// The program that said it.
    pub source: String,
    pub message: String,
    pub code: String,
    pub level: Severity,
    /// Tags in tagma's spelling.
    pub tags: Vec<String>,
    /// This occurrence of the diagnostic.
    pub id: Option<OccurrenceId>,
    /// The same problem across runs.
    pub fingerprint: Option<Fingerprint>,
    /// What goes with it: related diagnostics, the fix, refusals.
    pub children: Vec<Child>,
    /// The text form without colour or symbols, so a reader that only
    /// relays the line can print it; `None` until [`seal`](Line::seal)ed.
    pub rendered: Option<String>,
    pub ext: Ext,
}

/// A diagnostic that goes with another (a related one, a fix as an `INFO` child,
/// a refusal), in rustc's child shape without spans: `message`, `code`
/// (`null` for a fix), `severity_text`, `severity_number`, `children`,
/// `rendered` (`null`).
#[derive(Clone, Debug)]
pub struct Child {
    pub message: String,
    pub code: Option<String>,
    pub level: Severity,
    pub children: Vec<Child>,
    pub rendered: Option<String>,
}

impl Line {
    /// The version of the line's shape, written as `tidemark`.
    pub const TIDEMARK: tidemark::Version = 1;

    /// The text form of the line in `style`: `source: level: message`, a
    /// bug's report and each child indented under it.
    pub fn text(&self, style: Style) -> String {
        let mut out = format!(
            "{}: {}: {}\n",
            self.source,
            level_tag(self.level, style),
            self.message
        );
        if let Some(bug) = self.ext.bug() {
            push_report(&mut out, bug);
        }
        push_children(&mut out, &self.children, 1, style);
        out
    }

    /// This line with `rendered` set to its text form, plain.
    pub fn seal(self) -> Line {
        Line {
            rendered: Some(self.text(Style::PLAIN)),
            ..self
        }
    }
}

/// The level's word, with its symbol and colour where the style has them.
fn level_tag(level: Severity, style: Style) -> String {
    let word = match level {
        Severity::Trace => "trace",
        Severity::Debug => "debug",
        Severity::Info => "note",
        Severity::Warn => "warning",
        Severity::Fatal => "internal error",
        _ => "error",
    };
    if !style.color {
        return word.to_string();
    }
    let symbol = if style.symbols {
        format!("{} ", Style::symbol(level))
    } else {
        String::new()
    };
    format!("\u{1b}[{}m{symbol}{word}\u{1b}[0m", Style::sgr(level))
}

/// A bug's report, indented under its line.
fn push_report(out: &mut String, bug: &Bug) {
    out.push_str(&format!("  version: {}\n", bug.version));
    out.push_str(&format!("  build: {}\n", bug.build));
    out.push_str(&format!("  os: {} {}\n", bug.os, bug.arch));
    out.push_str(&format!("  toolchain: {}\n", bug.toolchain));
    if bug.backtrace.is_empty() {
        out.push_str("  backtrace: none captured\n");
        return;
    }
    out.push_str("  backtrace:\n");
    for frame in bug.backtrace.lines() {
        out.push_str(&format!("    {}\n", frame.trim_end()));
    }
}

/// `children`, each on a line of its own `depth` steps of two spaces in, and
/// theirs a step deeper.
fn push_children(out: &mut String, children: &[Child], depth: usize, style: Style) {
    for child in children {
        out.push_str(&format!(
            "{}{}: {}\n",
            "  ".repeat(depth),
            level_tag(child.level, style),
            child.message
        ));
        push_children(out, &child.children, depth + 1, style);
    }
}

/// A value written as its `Display`.
struct Shown<'a, T: fmt::Display>(&'a T);

impl<T: fmt::Display> Serialize for Shown<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self.0)
    }
}

impl Serialize for Line {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("tidemark", &Line::TIDEMARK)?;
        map.serialize_entry("source", &self.source)?;
        map.serialize_entry("message", &self.message)?;
        map.serialize_entry("code", &self.code)?;
        map.serialize_entry("severity_text", self.level.as_str())?;
        map.serialize_entry("severity_number", &self.level.number())?;
        map.serialize_entry("tags", &self.tags)?;
        if let Some(id) = &self.id {
            map.serialize_entry("id", &Shown(id))?;
        }
        if let Some(fingerprint) = &self.fingerprint {
            map.serialize_entry("fingerprint", fingerprint)?;
        }
        map.serialize_entry("children", &self.children)?;
        map.serialize_entry("rendered", &self.rendered)?;
        map.serialize_entry("ext", &ExtAt(&self.ext, self.level))?;
        map.end()
    }
}

impl Serialize for Child {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(6))?;
        map.serialize_entry("message", &self.message)?;
        map.serialize_entry("code", &self.code)?;
        map.serialize_entry("severity_text", self.level.as_str())?;
        map.serialize_entry("severity_number", &self.level.number())?;
        map.serialize_entry("children", &self.children)?;
        map.serialize_entry("rendered", &self.rendered)?;
        map.end()
    }
}

#[cfg(test)]
#[path = "line.test.rs"]
mod tests;
