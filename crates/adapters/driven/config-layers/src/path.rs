//! The two things a path is made of beyond keys: [`Path`], and [`Overlay`],
//! the name of a virtual node that code registers and a path may read
//! through.

use std::fmt;

use doc_path::{DocPath, PathError, Segment};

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

/// A path into the graph: keys, indexes and virtual `#` segments, built by
/// `path!` at compile time or read from text at run time ([`Path::parse`]).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Path(DocPath);

impl Path {
    /// The root: no segment.
    pub fn root() -> Path {
        Path(DocPath::root())
    }

    /// The text as a path, for a path a person typed (`config show
    /// <path>`): doc-path's grammar, `#name` virtual segments included. A
    /// name no overlay registered is not refused here; it finds nothing.
    ///
    /// # Errors
    /// [`PathError`] for text that is not a path.
    pub fn parse(text: &str) -> Result<Path, PathError> {
        DocPath::parse(text).map(Path)
    }

    /// This path and then `key`, as given: one whole key, never re-parsed,
    /// so `a.b` is the one key `a.b`.
    #[must_use]
    pub fn key(self, key: impl AsRef<str>) -> Path {
        Path(self.0.with(Segment::Key(key.as_ref().to_string())))
    }

    /// This path and then the item `index` of a list.
    #[must_use]
    pub fn index(self, index: usize) -> Path {
        Path(self.0.child_index(index))
    }

    /// This path and then the virtual segment `overlay` names.
    #[must_use]
    pub fn overlay(self, overlay: Overlay) -> Path {
        Path(self.0.with(Segment::Virtual(overlay.name().to_string())))
    }

    /// The same path as doc-path's, for the segments.
    pub fn as_doc_path(&self) -> &DocPath {
        &self.0
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
#[path = "path.test.rs"]
mod tests;
