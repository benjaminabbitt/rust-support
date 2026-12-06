//! The core's tests' own form: JSON over serde_json, a dev-dependency, so
//! the tests of `load`, `save`, `Layout` and the comment marker need no
//! format crate (a format crate depends on this one). A line whose first
//! byte is `#` is a comment, for the marker's tests. It REGENERATES the
//! JSON after the leading comments on every edit: it claims
//! `PreservesLayout` only so the core's write-back can be tested; the forms
//! consumers use (`tidemark-json`, ...) are lossless.

use std::any::Any;
use std::io::{Read, Write};
use std::ops::Range;

use serde::de::DeserializeOwned;

use crate::comment::{CommentSyntax, Marker};
use crate::{
    edit, read_text, write_text, DocPath, Edit, FilesError, Loader, PreservesLayout, Source, Writer,
};

/// JSON, pretty, `#` lines comments.
#[derive(Clone, Copy, Debug, Default)]
pub struct Json;

/// The text with each comment cut, and a leading byte-order mark.
fn uncommented(text: &str) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.split_inclusive('\n')
        .map(|line| match line.find('#') {
            Some(n) => format!("{}\n", &line[..n]),
            None => line.to_string(),
        })
        .collect()
}

/// The leading comment lines.
fn head(text: &str) -> &str {
    let mut end = 0;
    for line in text.split_inclusive('\n') {
        if !line.starts_with('#') {
            break;
        }
        end += line.len();
    }
    &text[..end]
}

impl Loader for Json {
    fn name(&self) -> &'static str {
        "json"
    }

    fn read(&self, input: &mut dyn Read) -> Result<Source, FilesError> {
        let text = read_text(input)?;
        let tree =
            serde_json::from_str(&uncommented(&text)).map_err(|e| FilesError::parse("json", e))?;
        Ok(Source::new(text, tree))
    }

    fn typed<T: DeserializeOwned + Any>(&self, source: &Source) -> Result<T, FilesError> {
        serde_json::from_str(&uncommented(source.text())).map_err(|e| FilesError::parse("json", e))
    }
}

impl Writer for Json {
    fn blank(&self) -> &'static str {
        "{}"
    }

    fn apply(
        &self,
        source: &Source,
        edits: &[Edit],
        output: &mut dyn Write,
    ) -> Result<(), FilesError> {
        let mut tree = source.tree().clone();
        edit::apply(&mut tree, edits)?;
        let body = serde_json::to_string_pretty(&tree).map_err(|e| FilesError::parse("json", e))?;
        write_text(output, &format!("{}{body}\n", head(source.text())))
    }
}

impl PreservesLayout for Json {}

impl CommentSyntax for Json {
    fn opener(&self) -> &'static str {
        "#"
    }

    fn comments(&self, text: &str) -> Result<Vec<Range<usize>>, FilesError> {
        let mut at = 0;
        let mut found = Vec::new();
        for line in text.split_inclusive('\n') {
            if let Some(n) = line.find('#') {
                found.push(at + n..at + line.trim_end().len());
            }
            at += line.len();
        }
        Ok(found)
    }

    fn key_offset(&self, text: &str, path: &DocPath) -> Result<Option<usize>, FilesError> {
        let Some((_, crate::Segment::Key(key))) = path.split_last() else {
            return Ok(None);
        };
        Ok(text.find(&format!("\"{key}\"")))
    }
}

/// The test form's comment marker.
pub fn marker() -> Marker<Json> {
    Marker::top(Json)
}
