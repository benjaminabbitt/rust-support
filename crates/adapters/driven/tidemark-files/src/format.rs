//! A text format as a form: a required [`Loader`] (a stream read as a
//! tree, and as a type) and an optional [`Writer`] (edits made to what was
//! read, written to a stream).
//!
//! A form reads its stream ONCE, into an owned [`Source`] (the text as it
//! was, and its tree); everything after (the version, a typed read, an
//! edit) works from that. It opens and closes no file: a stream comes in and
//! a stream goes out, and the path layer ([`load`](crate::load),
//! [`save`](crate::save)) is the one place a file is.
//!
//! A form with no writer migrates in memory and cannot be written: the
//! write functions take a form that is a [`PreservesLayout`] writer, so the
//! mistake does not compile.
//!
//! # Lossless or regenerated
//!
//! Whether a writer keeps a file's layout is in its type. Every form this
//! suite ships (`tidemark-json`, `tidemark-toml`, `tidemark-yaml`) is
//! lossless: it edits the syntax tree of the text it was read from, so a
//! write changes only the bytes of what changed, and every comment,
//! blank line, key order and quote style stays. Each says so by
//! implementing [`PreservesLayout`], and every function that promises a file
//! its layout ([`Layout::write`](crate::Layout::write), [`save`](crate::save):
//! the write of a file through edits and a version mapping, a file
//! another tool owns included) takes only such a writer.
//!
//! A **regenerating** writer is the fallback for a format no maintained
//! library can edit losslessly: it parses the file and writes it afresh
//! from the object, so the file's comments, its key order and its
//! formatting are lost. It would be a crate of its own per format, named
//! `tidemark-<format>-regenerate` (or `-non-material-lossy`, naming what it
//! loses: everything a reader of the data does not see), over that format's
//! plain serializer: `tidemark-toml-regenerate` over the `toml` crate, say.
//! It implements [`Writer`] (its [`Writer::apply`] makes the edits on the
//! tree and writes the tree out) and never [`PreservesLayout`], so the
//! compiler refuses it wherever a layout is promised: a file another tool
//! or a person owns is never regenerated, because losing its comments and
//! order is a change its owner did not ask for and may not see. None exists
//! today: all three formats are lossless.
//!
//! ```compile_fail
//! use std::io::{Read, Write};
//! use tidemark_files::{read_text, Edit, FilesError, Loader, Source, Value, Writer};
//!
//! /// A regenerating writer: a Writer, never PreservesLayout.
//! struct Regenerate;
//! impl Loader for Regenerate {
//!     fn name(&self) -> &'static str { "demo" }
//!     fn read(&self, input: &mut dyn Read) -> Result<Source, FilesError> {
//!         Ok(Source::new(read_text(input)?, Value::Null))
//!     }
//!     fn typed<T: serde::de::DeserializeOwned + std::any::Any>(&self, _: &Source)
//!         -> Result<T, FilesError> { unimplemented!() }
//! }
//! impl Writer for Regenerate {
//!     fn blank(&self) -> &'static str { "" }
//!     fn apply(&self, _: &Source, _: &[Edit], _: &mut dyn Write) -> Result<(), FilesError> {
//!         Ok(())
//!     }
//! }
//!
//! fn promises_layout<W: tidemark_files::PreservesLayout>(_: W) {}
//! promises_layout(Regenerate); // refused: Regenerate is no PreservesLayout
//! ```

use std::any::Any;
use std::io::{Read, Write};

use serde::de::DeserializeOwned;

use crate::edit::{self, Edit};
use crate::{FilesError, Source};

/// The required half of a form: a stream as a tree and as a type.
pub trait Loader {
    /// The format's name, as errors say it (`json`).
    fn name(&self) -> &'static str;

    /// Read `input`, once, to its end: its text and its tree, every key, the
    /// ones no type models too, read as the format reads a value of no
    /// type. A form whose parser needs the whole text reads the stream to
    /// text itself ([`read_text`](crate::read_text)).
    ///
    /// # Errors
    /// [`FilesError::Input`] and [`FilesError::NotUtf8`] for a stream that
    /// fails or is not text, [`FilesError::Parse`] (or
    /// [`FilesError::Document`]) for text that is not the format.
    fn read(&self, input: &mut dyn Read) -> Result<Source, FilesError>;

    /// What `source` holds as a `T`. A key the type does not model is
    /// ignored, unless the type itself says `deny_unknown_fields`.
    ///
    /// # Errors
    /// [`FilesError::Parse`] for a document that is not a `T`.
    fn typed<T: DeserializeOwned + Any>(&self, source: &Source) -> Result<T, FilesError>;
}

/// The optional half: edits made to what was read.
pub trait Writer: Loader {
    /// The text of a document that holds no key yet: what a create edits.
    /// A form says it because only it knows: strict JSON has no empty
    /// text (`{}` is its least), where TOML and YAML read none as an
    /// empty mapping. Read through [`Loader::read`], it is a mapping with
    /// no entry.
    fn blank(&self) -> &'static str;

    /// `source` with `edits` made, in order, written to `output`: the
    /// form's own syntax tree edited, for a lossless form, every byte no
    /// edit names kept.
    ///
    /// # Errors
    /// [`FilesError::Parse`] for text that is not the format,
    /// [`FilesError::NoSuchPath`] and [`FilesError::PathTaken`] as
    /// [`edit::apply`] has them, [`FilesError::Unsupported`] for an edit the
    /// form cannot make there, [`FilesError::Output`] for a stream that
    /// fails, and the form's own.
    fn apply(
        &self,
        source: &Source,
        edits: &[Edit],
        output: &mut dyn Write,
    ) -> Result<(), FilesError>;
}

/// A [`Writer`] that keeps a file's layout: a write through it changes
/// only the bytes of what changed. Every function that promises a file its
/// layout takes only such a writer.
pub trait PreservesLayout: Writer {}

/// `source` with `edits` fitted to its tree ([`edit::fit`], `new` the tree
/// they were taken towards) and made by `format`, read back and checked to
/// be the tree they leave. `source` itself when no edit is left.
pub(crate) fn edit_source<F: Writer>(
    format: &F,
    source: &Source,
    new: &crate::Value,
    edits: Vec<Edit>,
) -> Result<Source, FilesError> {
    let (edits, expected) = edit::fit(source.tree(), new, edits)?;
    if edits.is_empty() {
        return Ok(source.clone());
    }
    let mut written = Vec::new();
    format.apply(source, &edits, &mut written)?;
    let edited = format.read(&mut written.as_slice())?;
    if !edited.tree().same(&expected) {
        return Err(FilesError::NotRoundTrip {
            format: format.name().into(),
        });
    }
    Ok(edited)
}
