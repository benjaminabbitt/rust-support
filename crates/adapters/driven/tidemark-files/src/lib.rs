//! Text files as forms of the `tidemark` registry, edited losslessly: a form
//! reads a document as a tree and as a type, and writes back only the bytes
//! of what changed. Versions and migration are a layer over that, never
//! required by it.
//!
//! - **A form** is a [`Loader`] (the text as a tree, and as a type) and,
//!   optionally, a [`Writer`] (edits made to the text's own syntax tree).
//!   This crate knows no format: each is a crate of its own
//!   (`tidemark-json`, `tidemark-toml`, `tidemark-yaml`), so a consumer
//!   compiles only the parsers of the formats it reads. Each is lossless
//!   ([`PreservesLayout`]); see [`format`](Writer) for the regenerating
//!   kind, which none is.
//! - **Edits** ([`Edit`], [`edit`]): what changes, as paths ([`DocPath`]),
//!   found by diffing the old object against the new, so a key no type
//!   models is never named; a rename or a move is said, not found.
//! - **A file as it is:** [`open`] and [`save`] read a file as a type and
//!   write back what changed. No version is read or written.
//! - **A file with a schema version:** a [`Layout`] says where it is (a
//!   [`SchemaVersion`]: a [`mapping::Path`], a [`mapping::Sidecar`], a
//!   format's comment marker or preset, or a function) and which type each
//!   version loads as. [`load`] reads it, detects its version, loads and
//!   migrates it, and writes nothing; [`write_back`] writes the migration
//!   back, a backup taken first, the schema version restamped. An
//!   application's own version (a `version` field) is no concern of
//!   this: it is data, changed by an edit.
//!
//! The stamp's name is [`STAMP`] (`tidemark: 3`, `# tidemark: 3`), spelt in
//! one place. Every file operation goes through [`file_system::Fs`]. Behind
//! `test-support`, `form_check` holds the fixtures and checks every form's
//! crate runs its form through.

pub mod comment;
mod document;
pub mod edit;
mod error;
mod files;
#[cfg(any(test, feature = "test-support"))]
pub mod form_check;
mod format;
pub mod mapping;
mod value;

#[cfg(test)]
#[path = "json_form.test.rs"]
mod json_form;

pub use doc_path::{DocPath, Segment};
pub use document::{open, save, Opened, Saved};
pub use edit::Edit;
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{FilesError, DOCS, EN_US};
pub use files::{backup_path, load, write_back, Layout, Loaded, Written};
pub use format::{Loader, PreservesLayout, Writer};
pub use mapping::{Found, SchemaVersion, Scheme, Source, SCHEMA_KEY, STAMP, STAMP_MARKER};
pub use value::{from_value, to_value, Value};
