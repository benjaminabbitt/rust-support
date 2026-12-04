//! A version in a comment: `# tidemark: 3` at the top of a file, or on the
//! line of a key. The text work only: where each comment is, its opener and
//! where a key starts are the format's ([`CommentSyntax`]), so this crate
//! knows no comment syntax; each commenting format's crate gives its own
//! and names its mapping ([`Marker`] over it).
//!
//! - **A stamp** is a comment whose text, after the opener and any space,
//!   starts with the marker; its version is the first word after it. So
//!   `# tidemark: 3 (do not edit)` is version 3.
//! - **At the top** ([`Marker::top`]): the comments before the first byte
//!   that is neither space nor comment. A new stamp is a line of its own
//!   put first, ending as the file's lines end (`\r\n` or `\n`).
//! - **Next to a key** ([`Marker::next_to`]): the comments on the line the
//!   key starts on. A new stamp goes at that line's end, or just before a
//!   comment already there, so it never lands inside one.
//!
//! An existing stamp has its version word replaced, and nothing else.

use std::ops::Range;

use doc_path::DocPath;
use tidemark::Version;

use crate::mapping::{SchemaVersion, Scheme, Source, STAMP_MARKER};
use crate::{FilesError, Found};

/// What a format says about its comments, for [`Marker`].
pub trait CommentSyntax {
    /// What a line comment starts with (`#`, `//`).
    fn opener(&self) -> &'static str;

    /// The byte range of each comment in `text`, opener included, in order.
    ///
    /// # Errors
    /// The format's, for text it does not read.
    fn comments(&self, text: &str) -> Result<Vec<Range<usize>>, FilesError>;

    /// The byte the key at `path` starts at, if the text has it.
    ///
    /// # Errors
    /// The format's, for text it does not read.
    fn key_offset(&self, text: &str, path: &DocPath) -> Result<Option<usize>, FilesError>;
}

/// The version word of a stamp: its byte range in `text`, inside the
/// comment at `range`; `None` when the comment is no stamp of `marker`. A
/// stamp with no word yet gives the empty range after the marker.
fn word(text: &str, range: &Range<usize>, opener: &str, marker: &str) -> Option<Range<usize>> {
    let body = text[range.clone()].strip_prefix(opener)?;
    let lead = body.len() - body.trim_start().len();
    let after = body.trim_start().strip_prefix(marker)?;
    let start = range.start + opener.len() + lead + marker.len();
    let space = after.len() - after.trim_start().len();
    let rest = after.trim_start();
    let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let len = rest[..len].strip_suffix("*/").map_or(len, str::len);
    let at = start + if len == 0 { 0 } else { space };
    Some(at..at + len)
}

/// The comments before the first byte that is neither space nor comment.
fn top(text: &str, ranges: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut at = text.strip_prefix('\u{feff}').map_or(0, |_| 3);
    let mut found = Vec::new();
    for range in ranges {
        if range.start < at || !text[at..range.start].trim().is_empty() {
            break;
        }
        found.push(range.clone());
        at = range.end;
    }
    found
}

/// The end of the line `at` is on, before its line break.
fn line_end(text: &str, at: usize) -> usize {
    let end = text[at..].find('\n').map_or(text.len(), |n| at + n);
    if text[..end].ends_with('\r') {
        end - 1
    } else {
        end
    }
}

/// The line break the file's first line ends with; `\n` for a file of one
/// line.
fn newline(text: &str) -> &'static str {
    match text.find('\n') {
        Some(n) if text[..n].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// The comments a stamp may be in and, next to a key, the end of its line;
/// `None` for a key the text does not have.
type Place = Option<(Vec<Range<usize>>, Option<usize>)>;

/// A version kept in a comment of the format `S`, after `marker`
/// ([`STAMP_MARKER`] unless said), at the top of the file or on a key's
/// line.
#[derive(Clone, Debug)]
pub struct Marker<S> {
    syntax: S,
    marker: String,
    next_to: Option<DocPath>,
    scheme: Scheme,
}

impl<S: CommentSyntax> Marker<S> {
    /// `# tidemark: 3` (in the format's opener) at the top of the file.
    pub fn top(syntax: S) -> Marker<S> {
        Marker {
            syntax,
            marker: STAMP_MARKER.to_string(),
            next_to: None,
            scheme: Scheme::INTEGER,
        }
    }

    /// On the line of the key at `path` instead.
    #[must_use]
    pub fn next_to(mut self, path: DocPath) -> Marker<S> {
        self.next_to = Some(path);
        self
    }

    /// After `marker` instead of [`STAMP_MARKER`].
    #[must_use]
    pub fn marker(mut self, marker: &str) -> Marker<S> {
        self.marker = marker.to_string();
        self
    }

    /// Read and written by `scheme` instead of [`Scheme::INTEGER`].
    #[must_use]
    pub fn scheme(mut self, scheme: Scheme) -> Marker<S> {
        self.scheme = scheme;
        self
    }

    /// The comments a stamp may be in, and where a new one goes: `None` for
    /// a key the text does not have.
    fn place(&self, text: &str) -> Result<Place, FilesError> {
        let ranges = self.syntax.comments(text)?;
        let Some(path) = &self.next_to else {
            return Ok(Some((top(text, &ranges), None)));
        };
        let Some(key) = self.syntax.key_offset(text, path)? else {
            return Ok(None);
        };
        let end = line_end(text, key);
        let on_line = ranges
            .into_iter()
            .filter(|r| r.start >= key && r.start <= end)
            .collect();
        Ok(Some((on_line, Some(end))))
    }

    /// The stamp's word, among `ranges`.
    fn stamp_word(&self, text: &str, ranges: &[Range<usize>]) -> Option<Range<usize>> {
        ranges
            .iter()
            .find_map(|r| word(text, r, self.syntax.opener(), &self.marker))
    }
}

impl<S: CommentSyntax> SchemaVersion for Marker<S> {
    fn locate_schema_version(&self, doc: &Source) -> Result<Option<Version>, FilesError> {
        let Some((ranges, _)) = self.place(doc.text())? else {
            return Ok(None);
        };
        let Some(word) = self.stamp_word(doc.text(), &ranges) else {
            return Ok(None);
        };
        let found = Found::Text(doc.text()[word].to_string());
        doc.version(&self.scheme, &self.key(), &found).map(Some)
    }

    fn key(&self) -> String {
        match &self.next_to {
            Some(path) => format!("{} {}", path, self.marker),
            None => self.marker.clone(),
        }
    }

    fn restamp_text(&self, text: &str, version: Version) -> Result<String, FilesError> {
        let value = self.scheme.render_text(version);
        let Some((ranges, end)) = self.place(text)? else {
            return Err(FilesError::NoSuchPath {
                edit: "stamp".into(),
                path: self
                    .next_to
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            });
        };
        let mut out = text.to_string();
        if let Some(word) = self.stamp_word(text, &ranges) {
            let value = if word.is_empty() {
                format!(" {value}")
            } else {
                value
            };
            out.replace_range(word, &value);
            return Ok(out);
        }
        let stamp = format!("{} {} {value}", self.syntax.opener(), self.marker);
        match (end, ranges.first()) {
            (None, _) => {
                let at = text.strip_prefix('\u{feff}').map_or(0, |_| 3);
                out.insert_str(at, &format!("{stamp}{}", newline(text)));
            }
            (Some(_), Some(comment)) => out.insert_str(comment.start, &format!("{stamp} ")),
            (Some(end), None) => out.insert_str(end, &format!(" {stamp}")),
        }
        Ok(out)
    }
}

#[cfg(test)]
#[path = "comment.test.rs"]
mod tests;
