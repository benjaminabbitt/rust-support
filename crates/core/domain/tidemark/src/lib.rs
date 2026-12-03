//! The suite's migration registry for anything on disk. Pure: it reads no
//! file, no clock, no environment; the forms that load and store (files,
//! protobuf, databases) are adapters over it.
//!
//! # The rule
//!
//! Every on-disk artifact carries a monotonically increasing integer
//! [`Version`], **detected** by its form (at the root of a document, under a
//! root key; in a stamp beside a database row). A document with no version
//! is version 0 ([`UNSTAMPED`]): there is no choice about it. Whether 0 is
//! then readable is the registry's ordinary judgement, so a registry whose
//! oldest version is above 0 refuses it as too old. A stamp that is present
//! but is no version is still a typed error. The document is migrated **in memory first**: the
//! form loads it as its own version's object, the registry carries it up to
//! the current one, and it is used. Storing it back is a separate, explicit
//! step, with a backup taken first, and only a form that has a writer can.
//!
//! # The registry
//!
//! A [`Registry`] is two maps keyed on the detected version, `forward[v]`
//! stepping `v` to `v + 1` and `back[v]` stepping `v` to `v - 1`
//! ([`BTreeMap`](std::collections::BTreeMap)s, so iteration is
//! deterministic). Each version is a type of its own and a step is the
//! `TryFrom` between two of them ([`Builder::forward`], [`Builder::back`]),
//! stored as a plain `fn` pointer: pure, no captured state. Chained single
//! steps only: 1 to 2 to 3, never 1 to 3, one forward step per version.
//! Forward is required for every version from the oldest to the current;
//! back is optional, and where present must round-trip
//! ([`Registry::round_trip`]). [`Builder::build`] refuses a registry that
//! breaks any of that, the types that do not line up included.
//!
//! The registry knows no format: each form is a crate of its own
//! (`tidemark-prost`, the protobuf form; `tidemark-files` and its formats).

mod error;
mod registry;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Direction, MigrateError, RegistryError, DOCS, EN_US};
pub use registry::{Builder, Migrated, Obj, Registry, RoundTrip, Step};

/// A document's version: an integer that only ever increases.
pub type Version = u32;

/// A document with no version is this one.
pub const UNSTAMPED: Version = 0;
