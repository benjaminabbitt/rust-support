//! A text format as a form: a required [`Loader`] (the text as a tree, and
//! as a type) and an optional [`Writer`] (edits made to the text).
//!
//! A form with no writer migrates in memory and cannot be written back: the
//! write-back functions take a form that is a [`Writer`], so the mistake does
//! not compile.
//!
//! # Lossless or regenerated
//!
//! Whether a writer keeps a file's layout is in its type. Every form this
//! suite ships (`tidemark-json`, `tidemark-toml`, `tidemark-yaml`) is
//! lossless: it edits the syntax tree of the text it was read from, so a
//! write-back changes only the bytes of what changed, and every comment,
//! blank line, key order and quote style stays. Each says so by
//! implementing [`PreservesLayout`], and every function that promises a file
//! its layout ([`write_back`](crate::write_back), [`save`](crate::save):
//! the write-back of a file through edits and a version mapping, a file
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
//! use tidemark_files::{Edit, FilesError, Loader, Value, Writer};
//!
//! /// A regenerating writer: a Writer, never PreservesLayout.
//! struct Regenerate;
//! impl Loader for Regenerate {
//!     fn name(&self) -> &'static str { "demo" }
//!     fn tree(&self, _: &str) -> Result<Value, FilesError> { Ok(Value::Null) }
//!     fn read<T: serde::de::DeserializeOwned + std::any::Any>(&self, _: &str)
//!         -> Result<T, FilesError> { unimplemented!() }
//! }
//! impl Writer for Regenerate {
//!     fn apply(&self, _: &str, _: &[Edit]) -> Result<String, FilesError> { Ok(String::new()) }
//! }
//!
//! fn promises_layout<W: tidemark_files::PreservesLayout>(_: W) {}
//! promises_layout(Regenerate); // refused: Regenerate is no PreservesLayout
//! ```

use std::any::Any;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::edit::{self, Edit};
use crate::{to_value, FilesError, Value};

/// The required half of a form: the text as a tree and as a type.
pub trait Loader {
    /// The format's name, as errors say it (`json`).
    fn name(&self) -> &'static str;

    /// The text as a tree: every key, the ones no type models too, read as
    /// the format reads a value of no type.
    ///
    /// # Errors
    /// [`FilesError::Parse`] (or [`FilesError::Document`]) for text that is
    /// not the format.
    fn tree(&self, text: &str) -> Result<Value, FilesError>;

    /// The text as a `T`. A key the type does not model is ignored, unless
    /// the type itself says `deny_unknown_fields`.
    ///
    /// # Errors
    /// [`FilesError::Parse`] for text that is not a `T`.
    fn read<T: DeserializeOwned + Any>(&self, text: &str) -> Result<T, FilesError>;
}

/// The optional half: edits made to the text.
pub trait Writer: Loader {
    /// `original` with `edits` made, in order: the form's own syntax tree
    /// edited, for a lossless form, every byte no edit names kept.
    ///
    /// # Errors
    /// [`FilesError::Parse`] for text that is not the format,
    /// [`FilesError::NoSuchPath`] and [`FilesError::PathTaken`] as
    /// [`edit::apply`] has them, [`FilesError::Unsupported`] for an edit the
    /// form cannot make there, and the form's own.
    fn apply(&self, original: &str, edits: &[Edit]) -> Result<String, FilesError>;

    /// `object` as the text to replace `original`, which was read as a `T`:
    /// the old object (`original` read as a `T`) diffed against `object`,
    /// so only what the type models is edited, fitted to the text's tree
    /// and applied ([`edit`]), and the result checked to read as that tree.
    /// The polymorphic write: a form that cannot keep a layout overrides it.
    ///
    /// # Errors
    /// [`Loader::read`]'s, [`Writer::apply`]'s, [`to_value`]'s, and
    /// [`FilesError::NotRoundTrip`] for a text that does not read as the
    /// edits leave the tree.
    fn write_back<T: Serialize + DeserializeOwned + Any>(
        &self,
        original: &str,
        object: &T,
    ) -> Result<String, FilesError>
    where
        Self: Sized,
    {
        let old = to_value(&self.read::<T>(original)?)?;
        let new = to_value(object)?;
        let edits = edit::diff(&old, &new);
        edit_text(self, original, &new, edits)
    }
}

/// A [`Writer`] that keeps a file's layout: a write-back through it changes
/// only the bytes of what changed. Every function that promises a file its
/// layout takes only such a writer.
pub trait PreservesLayout: Writer {}

/// `original` with `edits` fitted to its tree ([`edit::fit`], `new` the
/// tree they were taken towards) and made by `format`, checked to read back
/// as the tree they leave.
pub(crate) fn edit_text<F: Writer>(
    format: &F,
    original: &str,
    new: &Value,
    edits: Vec<Edit>,
) -> Result<String, FilesError> {
    let document = format.tree(original)?;
    let (edits, expected) = edit::fit(&document, new, edits)?;
    if edits.is_empty() {
        return Ok(original.to_string());
    }
    let text = format.apply(original, &edits)?;
    if !format.tree(&text)?.same(&expected) {
        return Err(FilesError::NotRoundTrip {
            format: format.name().into(),
        });
    }
    Ok(text)
}
