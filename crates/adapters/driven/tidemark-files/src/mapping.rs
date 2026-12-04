//! Where a document keeps its schema version: tidemark's own [`Version`],
//! the integer that only increases and routes a document to its up- and
//! downcasts. Never the application's version (a `version` field a package
//! manager reads): that is data like any other, changed by an ordinary edit
//! ([`load`](crate::load), [`save`](crate::save)).
//!
//! One interface, [`SchemaVersion`]; every location is an implementation of
//! it, none special to the engine.
//!
//! - [`Path`]: a value in the document's tree (`tidemark`, `x-tidemark`,
//!   `tool.tidemark.schema`, an annotation), restamped by an edit.
//! - [`Sidecar`]: a file beside the document holding the schema version
//!   alone, for a format with no place of its own for it (strict JSON a tool
//!   validates).
//! - A comment marker (`# tidemark: 3`) is each commenting format's own
//!   (`tidemark-toml`'s `TomlComment`, `tidemark-yaml`'s `YamlComment`,
//!   `tidemark-json`'s `JsoncComment`), over this crate's
//!   [`comment`](crate::comment) text work, so this crate knows no comment
//!   syntax.
//! - Each ecosystem's sanctioned place for a tool's metadata is a preset in
//!   its format's crate (`Pyproject`, `CargoPackage`, `ComposeExtension`,
//!   `K8sAnnotation`, `PackageJson`, ...): named, imported and passed by the
//!   caller, never picked from a file's name, never applied unasked.
//! - A plain function locates one too: any
//!   `Fn(&Source) -> Result<Option<Version>, FilesError>` is a
//!   [`SchemaVersion`] that restamps nothing.
//!
//! A [`Scheme`] says how a stamp's value is a [`Version`] and how one is
//! written. A document with no schema version needs no implementation.

use std::collections::BTreeMap;
use std::path::PathBuf;

use doc_path::{DocPath, Segment};
use tidemark::MigrateError;
pub use tidemark::Version;

use crate::{Edit, FilesError, Value};

macro_rules! stamp_name {
    () => {
        "tidemark"
    };
}

/// The name a stamp goes by: the default key (`tidemark: 3`), and the
/// marker of a comment stamp (`# tidemark: 3`). The one place it is spelt.
pub const STAMP: &str = stamp_name!();

/// A comment stamp's marker: [`STAMP`] and a colon.
pub const STAMP_MARKER: &str = concat!(stamp_name!(), ":");

/// The key under a tool's own table or object that holds the schema version, in a
/// preset whose place is a table of [`STAMP`]'s (`[tool.tidemark] schema = 3`).
pub const SCHEMA_KEY: &str = "schema";

/// What a stamp's value is, before a [`Scheme`] reads it as a version.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Found {
    /// An integer.
    Int(i64),
    /// Text: a string, or what a comment or a sidecar file holds.
    Text(String),
    /// Anything else: what it is, as a word (`null`, `list`, `float`,
    /// `number-too-large`).
    Other(&'static str),
}

impl Found {
    /// A tree's value as found.
    pub fn of(value: &Value) -> Found {
        match value {
            Value::Int(i) => Found::Int(*i),
            Value::Str(s) => Found::Text(s.clone()),
            Value::UInt(_) => Found::Other("number-too-large"),
            other => Found::Other(other.kind()),
        }
    }

    /// What it is, as an error says it.
    pub fn describe(&self) -> String {
        match self {
            Found::Int(i) => i.to_string(),
            Found::Text(s) => s.clone(),
            Found::Other(kind) => (*kind).to_string(),
        }
    }
}

/// How a stamp's value is a version, and how a version is written as one:
/// two plain functions.
#[derive(Clone, Copy, Debug)]
pub struct Scheme {
    parse: fn(&Found) -> Option<Version>,
    render: fn(Version) -> Value,
}

fn integer(found: &Found) -> Option<Version> {
    match found {
        Found::Int(n) => Version::try_from(*n).ok(),
        Found::Text(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
        _ => None,
    }
}

impl Scheme {
    /// A version is a non-negative integer, or its decimal digits as text;
    /// it is written as an integer.
    pub const INTEGER: Scheme = Scheme {
        parse: integer,
        render: |v| Value::Int(v.into()),
    };

    /// As [`Scheme::INTEGER`], written as its digits in a string: for a
    /// place that holds only strings (a Kubernetes annotation).
    pub const DIGITS: Scheme = Scheme {
        parse: integer,
        render: |v| Value::Str(v.to_string()),
    };

    /// A scheme of the caller's: `parse` reads a stamp (`None`: it is no
    /// version), `render` writes one.
    pub const fn new(parse: fn(&Found) -> Option<Version>, render: fn(Version) -> Value) -> Scheme {
        Scheme { parse, render }
    }

    /// The version `found` is.
    pub fn parse(&self, found: &Found) -> Option<Version> {
        (self.parse)(found)
    }

    /// `version` as a stamp's value.
    pub fn render(&self, version: Version) -> Value {
        (self.render)(version)
    }

    /// `version` as a stamp's text, for a comment or a sidecar.
    pub fn render_text(&self, version: Version) -> String {
        self.render(version)
            .text()
            .unwrap_or_else(|| version.to_string())
    }
}

/// What a stream's name is in an error, when it came from no file.
pub const STREAM: &str = "<stream>";

/// Where a document came from: its file, and the other files the mapping
/// keeps the schema version in ([`SchemaVersion::schema_files`]), read with
/// it (`None` where there is none). Only the path layer ([`load`](crate::load))
/// knows a file; a document read from a stream has no origin.
#[derive(Clone, Debug)]
pub struct Origin {
    path: PathBuf,
    files: BTreeMap<PathBuf, Option<Vec<u8>>>,
}

impl Origin {
    /// A file, and the bytes of each of its mapping's other files.
    pub fn new(path: &std::path::Path, files: BTreeMap<PathBuf, Option<Vec<u8>>>) -> Origin {
        Origin {
            path: path.to_path_buf(),
            files,
        }
    }

    /// The file.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Each of the mapping's other files and its bytes, `None` for one that
    /// was not there.
    pub fn files(&self) -> &BTreeMap<PathBuf, Option<Vec<u8>>> {
        &self.files
    }
}

/// A document as a form reads it, once, from a stream: its text, as read
/// (a lossless write keeps every byte of it no edit names), its tree, and
/// where it came from, if a file. Owned: a mapping, a typed read and an
/// edit all work from it, so nothing reads the stream twice.
#[derive(Clone, Debug)]
pub struct Source {
    text: String,
    tree: Value,
    origin: Option<Origin>,
}

impl Source {
    /// A document of `text`, which a form read as `tree`.
    pub fn new(text: String, tree: Value) -> Source {
        Source {
            text,
            tree,
            origin: None,
        }
    }

    /// The same document, read from the file `origin` says.
    #[must_use]
    pub fn with_origin(mut self, origin: Origin) -> Source {
        self.origin = Some(origin);
        self
    }

    /// The text that was read.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text as a tree: every key, the ones no type models too.
    pub fn tree(&self) -> &Value {
        &self.tree
    }

    /// The file it came from; `None` for a stream.
    pub fn origin(&self) -> Option<&Origin> {
        self.origin.as_ref()
    }

    /// What errors call it: its file, or [`STREAM`].
    pub fn name(&self) -> String {
        self.origin
            .as_ref()
            .map_or_else(|| STREAM.to_string(), |o| o.path.display().to_string())
    }

    /// The origin a mapping that keeps the schema version in `key`, a file
    /// beside the document, needs.
    ///
    /// # Errors
    /// [`FilesError::NeedsFile`] for a stream.
    pub fn file_origin(&self, key: &str) -> Result<&Origin, FilesError> {
        self.origin.as_ref().ok_or_else(|| FilesError::NeedsFile {
            key: key.to_string(),
        })
    }
}

impl Source {
    /// `found` at `key` is no version: the registry's error, naming the
    /// file.
    pub fn bad_version(&self, key: &str, found: &Found) -> FilesError {
        self.migrate_error(MigrateError::BadVersion {
            key: key.to_string(),
            found: found.describe(),
        })
    }

    /// The registry's `cause`, naming the file.
    pub fn migrate_error(&self, cause: MigrateError) -> FilesError {
        FilesError::Migrate {
            path: self.name(),
            cause,
        }
    }

    /// `found`, read by `scheme`, at `key`.
    ///
    /// # Errors
    /// [`Source::bad_version`] when it is no version.
    pub fn version(
        &self,
        scheme: &Scheme,
        key: &str,
        found: &Found,
    ) -> Result<Version, FilesError> {
        scheme
            .parse(found)
            .ok_or_else(|| self.bad_version(key, found))
    }
}

/// Where a document keeps its schema version: locate it, and say how to
/// restamp it. Every method but `locate_schema_version` has a default that
/// restamps nothing.
pub trait SchemaVersion {
    /// The document's schema version; `None` when it holds none
    /// (unstamped).
    ///
    /// # Errors
    /// [`Source::bad_version`] for a stamp that is no version, and the
    /// mapping's own.
    fn locate_schema_version(&self, doc: &Source) -> Result<Option<Version>, FilesError>;

    /// What a stamp is called, as errors say it (a path, a marker, a file).
    fn key(&self) -> String {
        STAMP.to_string()
    }

    /// The files besides the document the schema version is kept in, for the
    /// document at `document`: read when it loads, backed up and replaced
    /// with it.
    // A default that restamps nothing: `vec![]` is the same nothing.
    #[cfg_attr(test, mutants::skip)]
    fn schema_files(&self, document: &std::path::Path) -> Vec<PathBuf> {
        let _ = document;
        Vec::new()
    }

    /// The paths of the tree the stamp is at: a diff of the objects leaves
    /// them out, the stamp's own edits ([`SchemaVersion::restamp_edits`])
    /// set them.
    // A default that restamps nothing: `vec![]` is the same nothing.
    #[cfg_attr(test, mutants::skip)]
    fn restamp_paths(&self) -> Vec<DocPath> {
        Vec::new()
    }

    /// The edits to the document's tree that stamp `version`.
    ///
    /// # Errors
    /// The mapping's own.
    // A default that restamps nothing: `vec![]` is the same nothing.
    #[cfg_attr(test, mutants::skip)]
    fn restamp_edits(&self, doc: &Source, version: Version) -> Result<Vec<Edit>, FilesError> {
        let _ = (doc, version);
        Ok(Vec::new())
    }

    /// `text` (the document with every edit made) with `version` stamped in
    /// it, for a stamp the tree does not hold (a comment).
    ///
    /// # Errors
    /// The mapping's own.
    fn restamp_text(&self, text: &str, version: Version) -> Result<String, FilesError> {
        let _ = version;
        Ok(text.to_string())
    }

    /// The files of [`SchemaVersion::schema_files`] as they are with `version`
    /// stamped: each path and its new bytes.
    ///
    /// # Errors
    /// The mapping's own.
    // A default that restamps nothing: `vec![]` is the same nothing.
    #[cfg_attr(test, mutants::skip)]
    fn restamp_files(
        &self,
        doc: &Source,
        version: Version,
    ) -> Result<Vec<(PathBuf, Vec<u8>)>, FilesError> {
        let _ = (doc, version);
        Ok(Vec::new())
    }
}

/// A plain function locates a schema version, and restamps nothing.
impl<F> SchemaVersion for F
where
    F: Fn(&Source) -> Result<Option<Version>, FilesError>,
{
    fn locate_schema_version(&self, doc: &Source) -> Result<Option<Version>, FilesError> {
        self(doc)
    }
}

/// The schema version is the value at a path of the tree: a key at the root
/// (`tidemark: 3`), or nested (`tool.tidemark.schema`, an annotation).
#[derive(Clone, Debug)]
pub struct Path {
    path: DocPath,
    scheme: Scheme,
}

impl Path {
    /// The version at `path`, an integer ([`Scheme::INTEGER`]).
    pub fn new(path: DocPath) -> Path {
        Path {
            path,
            scheme: Scheme::INTEGER,
        }
    }

    /// The version at the root key [`STAMP`].
    pub fn stamp() -> Path {
        Path::new(DocPath::key(STAMP))
    }

    /// Read and written by `scheme` instead.
    #[must_use]
    pub fn scheme(mut self, scheme: Scheme) -> Path {
        self.scheme = scheme;
        self
    }

    /// The path.
    pub fn path(&self) -> &DocPath {
        &self.path
    }
}

impl SchemaVersion for Path {
    fn locate_schema_version(&self, doc: &Source) -> Result<Option<Version>, FilesError> {
        let keyed = matches!(self.path.segments().first(), Some(Segment::Key(_)));
        if keyed && !matches!(doc.tree(), Value::Map(_)) {
            return Err(doc.migrate_error(MigrateError::RootNotAMapping));
        }
        let Some(value) = doc.tree().get(&self.path) else {
            return Ok(None);
        };
        let found = Found::of(value);
        doc.version(&self.scheme, &self.key(), &found).map(Some)
    }

    fn key(&self) -> String {
        self.path.to_string()
    }

    fn restamp_paths(&self) -> Vec<DocPath> {
        vec![self.path.clone()]
    }

    fn restamp_edits(&self, _doc: &Source, version: Version) -> Result<Vec<Edit>, FilesError> {
        Ok(vec![Edit::Set {
            path: self.path.clone(),
            value: self.scheme.render(version),
        }])
    }
}

/// The schema version is the whole of a file beside the document (its text, the
/// space around it trimmed), written with a final newline. A relative path
/// is from the document's directory.
#[derive(Clone, Debug)]
pub struct Sidecar {
    file: PathBuf,
    scheme: Scheme,
}

impl Sidecar {
    /// The version in `file`, an integer.
    pub fn new(file: impl Into<PathBuf>) -> Sidecar {
        Sidecar {
            file: file.into(),
            scheme: Scheme::INTEGER,
        }
    }

    /// Read and written by `scheme` instead.
    #[must_use]
    pub fn scheme(mut self, scheme: Scheme) -> Sidecar {
        self.scheme = scheme;
        self
    }

    fn at(&self, document: &std::path::Path) -> PathBuf {
        match document.parent() {
            Some(dir) => dir.join(&self.file),
            None => self.file.clone(),
        }
    }
}

impl SchemaVersion for Sidecar {
    fn locate_schema_version(&self, doc: &Source) -> Result<Option<Version>, FilesError> {
        let origin = doc.file_origin(&self.key())?;
        let Some(Some(bytes)) = origin.files.get(&self.at(&origin.path)) else {
            return Ok(None);
        };
        let found = Found::Text(String::from_utf8_lossy(bytes).trim().to_string());
        doc.version(&self.scheme, &self.key(), &found).map(Some)
    }

    fn key(&self) -> String {
        self.file.display().to_string()
    }

    fn schema_files(&self, document: &std::path::Path) -> Vec<PathBuf> {
        vec![self.at(document)]
    }

    fn restamp_files(
        &self,
        doc: &Source,
        version: Version,
    ) -> Result<Vec<(PathBuf, Vec<u8>)>, FilesError> {
        let text = format!("{}\n", self.scheme.render_text(version));
        let origin = doc.file_origin(&self.key())?;
        Ok(vec![(self.at(&origin.path), text.into_bytes())])
    }
}

/// Declare a preset: a named unit struct that is the [`SchemaVersion`] the
/// expression makes, every method handed to it. A format's crate names its
/// ecosystem's places with it:
///
/// ```
/// use tidemark_files::mapping::Path;
/// use tidemark_files::{preset, DocPath, SchemaVersion};
///
/// preset! {
///     /// The demo tool's place: `demo.schema`.
///     Demo => Path::new(DocPath::parse("demo.schema").unwrap())
/// }
/// assert_eq!(Demo.key(), "demo.schema");
/// ```
#[macro_export]
macro_rules! preset {
    ($(#[$doc:meta])* $name:ident => $make:expr) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name;

        impl $name {
            /// The mapping this preset is.
            pub fn mapping(&self) -> impl $crate::SchemaVersion {
                $make
            }
        }

        impl $crate::SchemaVersion for $name {
            fn locate_schema_version(
                &self,
                doc: &$crate::Source,
            ) -> Result<Option<$crate::mapping::Version>, $crate::FilesError> {
                self.mapping().locate_schema_version(doc)
            }
            fn key(&self) -> String {
                self.mapping().key()
            }
            fn schema_files(&self, document: &std::path::Path) -> Vec<std::path::PathBuf> {
                self.mapping().schema_files(document)
            }
            fn restamp_paths(&self) -> Vec<$crate::DocPath> {
                self.mapping().restamp_paths()
            }
            fn restamp_edits(
                &self,
                doc: &$crate::Source,
                version: $crate::mapping::Version,
            ) -> Result<Vec<$crate::Edit>, $crate::FilesError> {
                self.mapping().restamp_edits(doc, version)
            }
            fn restamp_text(
                &self,
                text: &str,
                version: $crate::mapping::Version,
            ) -> Result<String, $crate::FilesError> {
                self.mapping().restamp_text(text, version)
            }
            fn restamp_files(
                &self,
                doc: &$crate::Source,
                version: $crate::mapping::Version,
            ) -> Result<Vec<(std::path::PathBuf, Vec<u8>)>, $crate::FilesError> {
                self.mapping().restamp_files(doc, version)
            }
        }
    };
}

/// The key path of a preset: `STAMP`'s table under `above`, and its
/// [`SCHEMA_KEY`] (`tool.tidemark.schema`).
pub fn stamp_table(above: &[&str]) -> DocPath {
    above
        .iter()
        .fold(DocPath::root(), |path, key| path.child_key(key))
        .child_key(STAMP)
        .child_key(SCHEMA_KEY)
}

#[cfg(test)]
#[path = "mapping.test.rs"]
mod tests;
