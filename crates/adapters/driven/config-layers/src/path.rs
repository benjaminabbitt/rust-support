//! The two things a path is made of beyond keys: [`Path`], and [`Overlay`],
//! the name of a virtual node that code registers and a path may read
//! through.

use std::fmt;

use coded_diagnostic::Diagnostic;
use doc_path::Lexeme;

use crate::LayersError;

/// A registered overlay's name, as a const the code that registers it and
/// the code that reads it both name:
///
/// ```
/// use config_layers::Overlay;
///
/// pub const ENGINE: Overlay = Overlay::new("engine");
/// assert_eq!(ENGINE.name(), "engine");
/// ```
///
/// In a path, `#engine` is the virtual segment `ENGINE` names; `path!`
/// resolves `#engine` to the const `ENGINE` in scope, so a misspelled
/// overlay does not compile.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Overlay {
    name: &'static str,
}

impl Overlay {
    /// The overlay called `name`: the text after the `#` of its segment.
    pub const fn new(name: &'static str) -> Overlay {
        Overlay { name }
    }

    /// The name, without the `#`.
    pub const fn name(self) -> &'static str {
        self.name
    }
}

/// The built-in overlay: on a mapping with a `use: K` key, `#used` is the
/// sibling block `K`. Registered by no one; `path!("#used")` names it.
pub const USED: Overlay = Overlay::new("used");

/// One step of a [`Path`].
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Segment {
    /// A mapping's key, written bare or quoted: `"*"` and `"#x"` quoted are
    /// keys.
    Key(String),
    /// A list's item, counted from 0: `[n]`.
    Index(usize),
    /// A virtual node, written `#name` bare: an overlay or the built-in
    /// `used`.
    Virtual(String),
    /// A bare `*`: any one key at its depth. Only a placement
    /// ([`OverlayBuilder::at`](crate::OverlayBuilder::at)) takes it; a read
    /// finds nothing at one.
    Wildcard,
}

/// A path into the graph: keys, indexes, virtual `#` segments and the `*`
/// wildcard, built by `path!` at compile time or read from text at run time
/// ([`Path::parse`]). The grammar is doc-path's (`a.b[0].c`, a key with a
/// dot quoted), read by its lexer, plus the two segments this crate owns.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Path(Vec<Segment>);

impl Path {
    /// The root: no segment.
    pub fn root() -> Path {
        Path(Vec::new())
    }

    /// The text as a path, for a path a person typed (`config show
    /// <path>`). A bare `*` is the wildcard and a bare `#name` a virtual
    /// segment; either quoted is a key. A name no overlay registered is not
    /// refused here; it finds nothing.
    ///
    /// # Errors
    /// [`LayersError::BadPath`] for text that is not doc-path's grammar,
    /// [`LayersError::EmptyVirtual`] for a `#` with no name.
    pub fn parse(text: &str) -> Result<Path, LayersError> {
        let tokens = doc_path::lex(text).map_err(|e| LayersError::BadPath {
            path: text.to_string(),
            at: e.at(),
            cause: e.code().to_string(),
        })?;
        let mut segments = Vec::new();
        for token in tokens {
            segments.push(match token.lexeme {
                Lexeme::Index(n) => Segment::Index(n),
                Lexeme::Quoted(key) => Segment::Key(key),
                Lexeme::Bare(star) if star == "*" => Segment::Wildcard,
                Lexeme::Bare(hash) if hash.starts_with('#') => match &hash[1..] {
                    "" => {
                        return Err(LayersError::EmptyVirtual {
                            path: text.to_string(),
                            at: token.at,
                        })
                    }
                    name => Segment::Virtual(name.to_string()),
                },
                Lexeme::Bare(key) => Segment::Key(key),
            });
        }
        Ok(Path(segments))
    }

    /// This path and then `key`, as given: one whole key, never re-parsed,
    /// so `a.b` is the one key `a.b`, and `*` the key `*`.
    #[must_use]
    pub fn key(self, key: impl AsRef<str>) -> Path {
        self.with(Segment::Key(key.as_ref().to_string()))
    }

    /// This path and then the item `index` of a list.
    #[must_use]
    pub fn index(self, index: usize) -> Path {
        self.with(Segment::Index(index))
    }

    /// This path and then the virtual segment `overlay` names.
    #[must_use]
    pub fn overlay(self, overlay: Overlay) -> Path {
        self.with(Segment::Virtual(overlay.name().to_string()))
    }

    /// This path and then the wildcard.
    #[must_use]
    pub fn wildcard(self) -> Path {
        self.with(Segment::Wildcard)
    }

    /// The segments, from the root.
    pub fn segments(&self) -> &[Segment] {
        &self.0
    }

    /// This path and then all of `other`.
    #[must_use]
    pub(crate) fn joined(&self, other: &Path) -> Path {
        Path([self.0.as_slice(), other.0.as_slice()].concat())
    }

    fn with(mut self, segment: Segment) -> Path {
        self.0.push(segment);
        self
    }
}

impl fmt::Display for Segment {
    /// As written in a path, with no `.` before it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Segment::Key(key) if key == "*" || key.starts_with('#') => {
                f.write_str("\"")?;
                for c in key.chars() {
                    if c == '"' || c == '\\' {
                        f.write_str("\\")?;
                    }
                    write!(f, "{c}")?;
                }
                f.write_str("\"")
            }
            Segment::Key(key) => write!(f, "{}", doc_path::DocPath::key(key)),
            Segment::Index(n) => write!(f, "[{n}]"),
            Segment::Virtual(name) => write!(f, "#{name}"),
            Segment::Wildcard => f.write_str("*"),
        }
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.0.iter().enumerate() {
            if i > 0 && !matches!(segment, Segment::Index(_)) {
                f.write_str(".")?;
            }
            segment.fmt(f)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "path.test.rs"]
mod tests;
