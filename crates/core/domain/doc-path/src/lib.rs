//! A path into a document's tree, knowing no format: the keys of mappings and
//! the indexes of sequences from the root down, written `a.b[0].c`.
//!
//! - **A key** is written bare when it is not empty and holds none of `.`,
//!   `[`, `]`, `"` and `\`; any other key is written quoted, `"a.b"`, with
//!   `\"` for a quote and `\\` for a backslash in it. So `tool."ruff.lint"`
//!   is two keys, `tool` and `ruff.lint`, and `""` is the empty key.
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
}

/// What one segment of a path's text is, before any meaning is given to it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Lexeme {
    /// A key written bare: its text as written, which a reader may give a
    /// meaning of its own (a `*`, a `#name`).
    Bare(String),
    /// A key written quoted: its text unescaped. Quoted, it has no meaning
    /// but being that key.
    Quoted(String),
    /// An index `[n]`.
    Index(usize),
}

/// One segment as written: what it is, and the byte of the text it starts at
/// (the opening quote of a quoted key, the `[` of an index).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Token {
    pub lexeme: Lexeme,
    pub at: usize,
}

/// The segments of `text` as written, in order, under the same grammar and
/// the same errors as [`DocPath::parse`], which reads them as keys and
/// indexes. For a reader that gives some bare keys a meaning of its own,
/// and wants a refusal to name the byte it is at.
///
/// # Errors
/// [`PathError`] for text that is not a path.
pub fn lex(text: &str) -> Result<Vec<Token>, PathError> {
    Parser { text, at: 0 }.path()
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
        let segments = lex(text)?
            .into_iter()
            .map(|token| match token.lexeme {
                Lexeme::Bare(key) | Lexeme::Quoted(key) => Segment::Key(key),
                Lexeme::Index(n) => Segment::Index(n),
            })
            .collect();
        Ok(DocPath(segments))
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

/// Whether `key` is written without quotes.
fn bare(key: &str) -> bool {
    !key.is_empty() && !key.contains(['.', '[', ']', '"', '\\'])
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

    fn path(mut self) -> Result<Vec<Token>, PathError> {
        let mut tokens = Vec::new();
        if self.text.is_empty() {
            return Ok(tokens);
        }
        if !self.rest().starts_with('[') {
            tokens.push(self.token(Parser::key)?);
        }
        while let Some(c) = self.rest().chars().next() {
            match c {
                '.' => {
                    self.at += 1;
                    tokens.push(self.token(Parser::key)?);
                }
                '[' => tokens.push(self.token(Parser::index)?),
                _ => {
                    return Err(PathError::Unexpected {
                        path: self.text.to_string(),
                        found: c.to_string(),
                        at: self.at,
                    })
                }
            }
        }
        Ok(tokens)
    }

    /// The segment `read` reads, with the byte it starts at.
    fn token(
        &mut self,
        read: fn(&mut Self) -> Result<Lexeme, PathError>,
    ) -> Result<Token, PathError> {
        let at = self.at;
        Ok(Token {
            lexeme: read(self)?,
            at,
        })
    }

    fn key(&mut self) -> Result<Lexeme, PathError> {
        if self.rest().starts_with('"') {
            return self.quoted().map(Lexeme::Quoted);
        }
        let len = self
            .rest()
            .find(['.', '[', ']', '"', '\\'])
            .unwrap_or(self.rest().len());
        if len == 0 {
            return Err(self.error(|path, at| PathError::EmptyKey { path, at }));
        }
        let key = self.rest()[..len].to_string();
        self.at += len;
        Ok(Lexeme::Bare(key))
    }

    fn quoted(&mut self) -> Result<String, PathError> {
        let open = self.at;
        let mut key = String::new();
        let mut chars = self.rest()[1..].char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    self.at += 1 + i + 1;
                    return Ok(key);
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

    fn index(&mut self) -> Result<Lexeme, PathError> {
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
        Ok(Lexeme::Index(n))
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
