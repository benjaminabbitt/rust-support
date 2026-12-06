//! Text files as forms of the `tidemark` registry, edited losslessly: a form
//! reads a document as a tree and as a type, and writes back only the bytes
//! of what changed. Versions and migration are a layer over that, never
//! required by it.
//!
//! - **A form** is a [`Loader`] (a stream read, once, as a tree and as a
//!   type: a [`Source`]) and, optionally, a [`Writer`] (edits made to what
//!   was read, written to a stream). This crate knows no format: each is a
//!   crate of its own (`tidemark-json`, `tidemark-toml`, `tidemark-yaml`),
//!   so a consumer compiles only the parsers of the formats it reads. Each is
//!   lossless ([`PreservesLayout`]); see [`format`](Writer) for the
//!   regenerating kind, which none is.
//! - **Edits** ([`Edit`], [`edit`]): what changes, as paths ([`DocPath`]),
//!   found by diffing the old object against the new, so a key no type
//!   models is never named; a rename or a move is said, not found.
//! - **A layout** ([`Layout`]) has no I/O. It says where a document's
//!   schema version is (a [`SchemaVersion`]: a [`mapping::Path`], a
//!   [`mapping::Sidecar`], a format's comment marker or preset, or a
//!   function) and which type each version loads as, and it reads a stream
//!   ([`Layout::read`]: detect the version, load, migrate in memory) and
//!   writes one ([`Layout::write`]: the whole document at the registry's
//!   current version, the version restamped when it was migrated). An
//!   application's own version (a `version` field) is no concern of this:
//!   it is data, changed by an edit. A file edited as it is, with no version
//!   at all (a `package.json`, a `Cargo.toml`), is [`Layout::unversioned`].
//! - **The path layer** ([`load`], [`save`]) is the only code that opens,
//!   backs up or replaces a file: [`load`] reads a file through a layout,
//!   [`save`] writes it back (the old bytes copied to `<file>.pre-<n>`
//!   first when it was migrated, the replace atomic, a file someone else
//!   wrote since the read refused).
//!
//! The stamp's name is [`STAMP`] (`tidemark: 3`, `# tidemark: 3`), spelt in
//! one place. Every file operation goes through [`file_system::Fs`]. Behind
//! `test-support`, `form_check` holds the fixtures and checks every form's
//! crate runs its form through.

pub mod comment;
pub mod edit;
mod error;
mod files;
#[cfg(any(test, feature = "test-support"))]
pub mod form_check;
mod format;
mod layout;
pub mod mapping;
mod stream;
mod value;

#[cfg(test)]
#[path = "json_form.test.rs"]
mod json_form;

pub use doc_path::{DocPath, Segment};
pub use edit::Edit;
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{FilesError, DOCS, EN_US};
pub use files::{backup_path, create, load, save, Created, Saved};
pub use format::{Loader, PreservesLayout, Writer};
pub use layout::{Changed, Layout, Opened};
pub use mapping::{
    Found, Origin, SchemaVersion, Scheme, Source, SCHEMA_KEY, STAMP, STAMP_MARKER, STREAM,
};
pub use stream::{read_text, write_text};
pub use value::{from_value, to_value, Value};
