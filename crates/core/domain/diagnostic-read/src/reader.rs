//! The reader: a line of text, a JSON value or a stream, read.

use serde_json::Value;
use tidemark::Registry;

use crate::document::Wire;
use crate::v0::V0;
use crate::versions::{stamp, Stamp};
use crate::{Degraded, Diag, Document, Versions, View};

/// What one piece of an error stream is.
#[derive(Debug, PartialEq)]
pub enum Read {
    /// A diagnostic this reader reads in full: the current line, or an
    /// older shape migrated to it.
    Current(Diag),
    /// A diagnostic newer than this reader, or whose shape it does not
    /// read: its rustc-like view, and the line as written.
    Degraded(Degraded),
    /// Not a diagnostic: the text as it was.
    Text(String),
}

/// Reads diagnostics: the line's own registry (version 0, the shapes
/// before it, to version 1) and what loads each.
pub struct Reader {
    versions: Versions<Diag>,
    documents: Versions<Wire>,
}

impl Default for Reader {
    fn default() -> Reader {
        Reader::new()
    }
}

impl Reader {
    /// The version of the line this reads in full: presentation's
    /// `Line::TIDEMARK` (a test holds the two together).
    pub const TIDEMARK: u32 = 1;

    /// The version of the envelope this reads: presentation's
    /// `Envelope::TIDEMARK` (a test holds the two together).
    pub const ENVELOPE_TIDEMARK: u32 = 1;

    pub fn new() -> Reader {
        let registry = Registry::<Diag>::builder(0, Reader::TIDEMARK)
            .forward::<V0, Diag>(0)
            .build()
            .expect("the line's registry is one step, version 0 to 1");
        let documents =
            Registry::<Wire>::builder(Reader::ENVELOPE_TIDEMARK, Reader::ENVELOPE_TIDEMARK)
                .build()
                .expect("the envelope's registry is its one version");
        Reader {
            versions: Versions::new(registry)
                .load::<V0>(0)
                .load::<Diag>(Reader::TIDEMARK),
            documents: Versions::new(documents).load::<Wire>(Reader::ENVELOPE_TIDEMARK),
        }
    }

    /// `value` as the document a command prints (presentation's
    /// `Envelope`): `None` where it is not one this reader reads, a version
    /// it does not read included. Its notes and error are read as lines.
    pub fn document(&self, value: Value) -> Option<Document> {
        let Stamp::Version(version) = stamp(&value) else {
            return None;
        };
        let wire = self.documents.read(version, &value).ok()?.object;
        Some(Document {
            source: wire.source,
            type_name: wire.type_name,
            value: wire.value,
            notes: wire
                .notes
                .into_iter()
                .map(|note| self.value(note))
                .collect(),
            error: wire
                .error
                .filter(|error| !error.is_null())
                .map(|error| self.value(error)),
        })
    }

    /// `text`, one line (a trailing newline is not part of it), or one whole
    /// document that spans lines, as the failures of the shapes before the
    /// line were written. What is not JSON is [`Read::Text`].
    pub fn line(&self, text: &str) -> Read {
        let text = text.trim_end_matches(['\n', '\r']);
        match serde_json::from_str::<Value>(text) {
            Ok(value) => self.value(value),
            Err(_) => Read::Text(text.to_string()),
        }
    }

    /// `value`, a JSON value already parsed (a YAML entry, read by its
    /// caller, is read this way).
    ///
    /// No `tidemark` is the shapes before the line, `UNSTAMPED`. The
    /// registry reads the versions it has; a version above it, a shape it
    /// cannot load, or a `tidemark` that is not a version is
    /// [`Read::Degraded`] when the value has a `message` (rustc's own
    /// diagnostics do, and no `tidemark`) and [`Read::Text`] when it has
    /// not.
    pub fn value(&self, value: Value) -> Read {
        let version = match stamp(&value) {
            Stamp::Version(version) => Some(version),
            Stamp::Bad(_) => None,
        };
        let read = version.and_then(|version| self.versions.read(version, &value).ok());
        match read {
            Some(migrated) => Read::Current(Diag {
                from: migrated.from,
                ..migrated.object
            }),
            None => degrade(value),
        }
    }

    /// The pieces of `text`, in order: each JSON document (one line, or
    /// several as a pretty-printed one is) a [`Read`] of its own, each other
    /// non-blank line [`Read::Text`].
    pub fn stream<'a>(&'a self, text: &'a str) -> Stream<'a> {
        Stream {
            reader: self,
            rest: text,
        }
    }
}

/// A value this reader does not read in full: its view, or its text.
fn degrade(value: Value) -> Read {
    match View::of(&value) {
        Some(view) => Read::Degraded(Degraded {
            tidemark: value.get("tidemark").and_then(Value::as_u64),
            view,
            raw: value,
        }),
        None => Read::Text(value.to_string()),
    }
}

/// The pieces of a stream: see [`Reader::stream`].
pub struct Stream<'a> {
    reader: &'a Reader,
    rest: &'a str,
}

impl Iterator for Stream<'_> {
    type Item = Read;

    fn next(&mut self) -> Option<Read> {
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let (line, after) = split_line(self.rest);
            if line.trim().is_empty() {
                self.rest = after;
                continue;
            }
            if line.trim_start().starts_with('{') {
                if let Some((value, used)) = first_document(self.rest) {
                    self.rest = &self.rest[used..];
                    return Some(self.reader.value(value));
                }
            }
            self.rest = after;
            return Some(Read::Text(line.trim_end_matches('\r').to_string()));
        }
    }
}

/// The first line of `text` and what follows its newline.
fn split_line(text: &str) -> (&str, &str) {
    match text.split_once('\n') {
        Some((line, after)) => (line, after),
        None => (text, ""),
    }
}

/// The JSON document `text` begins with (after whitespace), and how many
/// bytes of `text` it ends at.
fn first_document(text: &str) -> Option<(Value, usize)> {
    let body = text.trim_start();
    let skipped = text.len() - body.len();
    let mut documents = serde_json::Deserializer::from_str(body).into_iter::<Value>();
    let value = documents.next()?.ok()?;
    Some((value, skipped + documents.byte_offset()))
}

#[cfg(test)]
#[path = "reader.test.rs"]
mod tests;
