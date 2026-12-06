//! A path into a document's tree, knowing no format: the keys of mappings and
//! the indexes of sequences from the root down, written `a.b[0].c`.
//!
//! - **A key** is written bare when it is not empty and holds none of `.`,
//!   `[`, `]`, `"` and `\`; any other key is written quoted, `"a.b"`, with
//!   `\"` for a quote and `\\` for a backslash in it. So `tool."ruff.lint"`
//!   is two keys, `tool` and `ruff.lint`, and `""` is the empty key.
//! - **A virtual segment** is `#name`, bare: a computed node, not a stored
//!   one (`auth.#used`). The name ends where a bare key does and is not
//!   empty. A key that starts with `#` is written quoted, `"#used"`, and
//!   stays a [`Segment::Key`]; a `#` inside a bare key is part of the key.
//! - **An index** is `[n]`, decimal digits, after a key or another index,
//!   or first: `[1].spec` is the key `spec` of the second item of a
//!   sequence at the root.
//! - **The root** is the empty path, written as nothing.
//!
//! [`DocPath::parse`] reads that text and [`DocPath`]'s `Display` writes it
//! back, so a path parsed from its display is the same path. A text that is
//! not a path is a [`PathError`], its byte offset in its args.

mod error;

use std::fmt;
use std::str::FromStr;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{PathError, DOCS, EN_US};

/// One step down a tree: a mapping's key or a sequence's index.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Segment {
    /// A mapping's key.
    Key(String),
    /// A sequence's item, counted from 0.
    Index(usize),
    /// A computed node, not a stored one, written `#name` bare.
    Virtual(String),
}

/// A path from a document's root: its segments, in order.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct DocPath(Vec<Segment>);

impl DocPath {
    /// The root: no segment.
    pub fn root() -> DocPath {
        DocPath(Vec::new())
    }

    /// The path of these segments.
    pub fn of(segments: Vec<Segment>) -> DocPath {
        DocPath(segments)
    }

    /// The path of one key at the root, as written, never parsed: `a.b`
    /// is the one key `a.b`.
    pub fn key(key: &str) -> DocPath {
        DocPath(vec![Segment::Key(key.to_string())])
    }

    /// The text as a path.
    ///
    /// # Errors
    /// [`PathError`] for text that is not one.
    pub fn parse(text: &str) -> Result<DocPath, PathError> {
        Parser { text, at: 0 }.path()
    }

    /// The segments, from the root.
    pub fn segments(&self) -> &[Segment] {
        &self.0
    }

    /// Whether this is the root.
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// This path and then `key`.
    #[must_use]
    pub fn child_key(&self, key: &str) -> DocPath {
        self.with(Segment::Key(key.to_string()))
    }

    /// This path and then `index`.
    #[must_use]
    pub fn child_index(&self, index: usize) -> DocPath {
        self.with(Segment::Index(index))
    }

    /// This path and then `segment`.
    #[must_use]
    pub fn with(&self, segment: Segment) -> DocPath {
        let mut segments = self.0.clone();
        segments.push(segment);
        DocPath(segments)
    }

    /// The path above the last segment, and that segment; `None` at the
    /// root.
    pub fn split_last(&self) -> Option<(DocPath, &Segment)> {
        let (last, parent) = self.0.split_last()?;
        Some((DocPath(parent.to_vec()), last))
    }

    /// Whether `self` is `other` or below it.
    pub fn starts_with(&self, other: &DocPath) -> bool {
        self.0.starts_with(&other.0)
    }
}

impl FromStr for DocPath {
    type Err = PathError;

    fn from_str(text: &str) -> Result<DocPath, PathError> {
        DocPath::parse(text)
    }
}

/// The characters that end a bare key or a virtual name.
const DELIMITERS: [char; 5] = ['.', '[', ']', '"', '\\'];

/// Whether `key` is written without quotes: a leading `#` would read as a
/// virtual segment.
fn bare(key: &str) -> bool {
    !key.is_empty() && !key.starts_with('#') && !key.contains(DELIMITERS)
}

fn write_key(key: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if bare(key) {
        return f.write_str(key);
    }
    f.write_str("\"")?;
    for c in key.chars() {
        if c == '"' || c == '\\' {
            f.write_str("\\")?;
        }
        write!(f, "{c}")?;
    }
    f.write_str("\"")
}

impl fmt::Display for DocPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.0.iter().enumerate() {
            match segment {
                Segment::Key(key) => {
                    if i > 0 {
                        f.write_str(".")?;
                    }
                    write_key(key, f)?;
                }
                Segment::Index(n) => write!(f, "[{n}]")?,
                Segment::Virtual(name) => {
                    if i > 0 {
                        f.write_str(".")?;
                    }
                    write!(f, "#{name}")?;
                }
            }
        }
        Ok(())
    }
}

/// The parse: `at` is the byte the next segment starts at.
struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn error(&self, make: fn(String, usize) -> PathError) -> PathError {
        make(self.text.to_string(), self.at)
    }

    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn path(mut self) -> Result<DocPath, PathError> {
        let mut segments = Vec::new();
        if self.text.is_empty() {
            return Ok(DocPath(segments));
        }
        if !self.rest().starts_with('[') {
            segments.push(self.key()?);
        }
        while let Some(c) = self.rest().chars().next() {
            match c {
                '.' => {
                    self.at += 1;
                    segments.push(self.key()?);
                }
                '[' => segments.push(self.index()?),
                _ => {
                    return Err(PathError::Unexpected {
                        path: self.text.to_string(),
                        found: c.to_string(),
                        at: self.at,
                    })
                }
            }
        }
        Ok(DocPath(segments))
    }

    fn key(&mut self) -> Result<Segment, PathError> {
        if self.rest().starts_with('"') {
            return self.quoted();
        }
        let virtual_name = self.rest().starts_with('#');
        if virtual_name {
            self.at += 1;
        }
        let len = self.rest().find(DELIMITERS).unwrap_or(self.rest().len());
        if len == 0 && virtual_name {
            self.at -= 1;
            return Err(self.error(|path, at| PathError::EmptyVirtual { path, at }));
        }
        if len == 0 {
            return Err(self.error(|path, at| PathError::EmptyKey { path, at }));
        }
        let name = self.rest()[..len].to_string();
        self.at += len;
        Ok(if virtual_name {
            Segment::Virtual(name)
        } else {
            Segment::Key(name)
        })
    }

    fn quoted(&mut self) -> Result<Segment, PathError> {
        let open = self.at;
        let mut key = String::new();
        let mut chars = self.rest()[1..].char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    self.at += 1 + i + 1;
                    return Ok(Segment::Key(key));
                }
                '\\' => match chars.next() {
                    Some((_, e @ ('"' | '\\'))) => key.push(e),
                    Some((_, e)) => {
                        return Err(PathError::BadEscape {
                            path: self.text.to_string(),
                            found: e.to_string(),
                            at: open + 1 + i,
                        })
                    }
                    None => break,
                },
                c => key.push(c),
            }
        }
        Err(PathError::UnclosedQuote {
            path: self.text.to_string(),
            at: open,
        })
    }

    fn index(&mut self) -> Result<Segment, PathError> {
        let open = self.at;
        let body = &self.rest()[1..];
        let Some(close) = body.find(']') else {
            return Err(PathError::BadIndex {
                path: self.text.to_string(),
                found: body.to_string(),
                at: open,
            });
        };
        let digits = &body[..close];
        let bad = || PathError::BadIndex {
            path: self.text.to_string(),
            found: digits.to_string(),
            at: open,
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad());
        }
        let n = digits.parse().map_err(|_| bad())?;
        self.at += 1 + close + 1;
        Ok(Segment::Index(n))
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
