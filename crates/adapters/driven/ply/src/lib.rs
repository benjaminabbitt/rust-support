//! Layered configuration as one object graph: several layers (an engine's
//! defaults, the user's home file, the project's file), each an
//! already-upcast [`tidemark_files::Value`], merged PER KEY AT EVERY DEPTH,
//! so a project overrides one deeply nested key and leaves its siblings.
//! Every node knows the layer it came from ([`Origin`]), so a show prints
//! the evaluated value with its source.
//!
//! - **Differentiated settings.** The family's shape for a setting with
//!   variants is `{ use: KEY, KEY: {..}, OTHER: {..} }`. `#used` is built
//!   in: on a mapping with a `use: K` key, `#used` is the sibling block `K`.
//! - **Virtual nodes** are bare `#name` segments (`auth.#used`,
//!   `agents.batch.#engine`), read with the same paths as real ones; a real
//!   key that starts with `#` is written quoted (`"#odd"`). The graph is
//!   read-only. Other virtual nodes are overlays, registered in code on
//!   [`Graph::builder`] with two primitives: [`OverlayAt::base_from_key`]
//!   and [`OverlayAt::stack`].
//! - **Paths** are built at compile time by [`path!`]: a literal is parsed
//!   by doc-path's own parser while compiling, `{name}` captures a variable
//!   as ONE whole key (a name holding a `.` cannot split the path), and
//!   `#engine` is the const `ENGINE` in scope, so a misspelled overlay does
//!   not compile. A path a person types goes through [`Path::parse`].
//! - **Intake** ([`intake`]) builds the layers every family tool has, under
//!   standard names (`default`, `home`, `project`, `env`, `--config-set`), so
//!   an origin names its source.
//! - **Not owned here:** parsing, upcasting, schema validation, templates
//!   and rendering. A `${file:..}` string passes through untouched.

// `path!` expands to `::ply::..`, inside this crate as well.
extern crate self as ply;

mod builder;
mod decode;
mod error;
mod graph;
pub mod intake;
mod path;
mod sourced;
mod tree;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{PlyError, DOCS, EN_US};

pub use builder::{GraphBuilder, OverlayAt, OverlayBuilder};
pub use graph::{Graph, Leaf, NodeRef, Origin};
pub use path::{Overlay, Path, Segment, USED};
pub use ply_macros::path;
pub use sourced::Sourced;
