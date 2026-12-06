//! Building a [`Graph`]: layers in, overlays registered in code, one
//! fluent chain, one refusal point ([`GraphBuilder::build`]).
//!
//! ```ignore
//! pub const ENGINE: Overlay = Overlay::new("engine");
//! pub const ENV: Overlay = Overlay::new("env");
//!
//! let graph = Graph::builder()
//!     .layer("user", user)
//!     .layer("project", project)
//!     // base = engines.<my `engine` value>; I overlay it, per key
//!     .overlay(ENGINE).at(path!("agents.*")).base_from_key(path!("engine"), path!("engines"))
//!     // merge in order, later wins per key
//!     .overlay(ENV).at(path!("agents.*")).stack([path!("#engine.env"), path!("#engine.auth.#used.env")])
//!     .build()?;
//! ```

use std::marker::PhantomData;

use tidemark_files::Value;

use crate::{Graph, LayersError, NodeRef, Overlay, Path};

/// A graph being assembled: its layers, lowest first, and its overlays.
/// Made by [`Graph::builder`].
#[must_use]
pub struct GraphBuilder(PhantomData<()>);

/// An overlay named, not yet placed: [`OverlayBuilder::at`] says where.
#[must_use]
pub struct OverlayBuilder(PhantomData<()>);

/// An overlay placed, not yet defined: one of [`OverlayAt::base_from_key`],
/// [`OverlayAt::stack`] and [`OverlayAt::resolve`] says what it is.
#[must_use]
pub struct OverlayAt(PhantomData<()>);

impl GraphBuilder {
    /// A layer on top of those added before it: `name` is what a show
    /// prints for a value from it, `tree` is its document, already upcast
    /// (this crate parses, upcasts, validates and renders nothing: a
    /// `${file:..}` string stays that string). Layers merge per key at
    /// every depth; where both hold a list, the higher layer's list
    /// replaces the lower whole; where one holds a mapping and the other
    /// anything else, the higher layer's value wins.
    pub fn layer(self, name: impl Into<String>, tree: Value) -> GraphBuilder {
        let _ = (name, tree);
        todo!()
    }

    /// Register `overlay`: a virtual `#name` node that exists below every
    /// node [`OverlayBuilder::at`] places it at. The built-in
    /// [`USED`](crate::USED) is never registered.
    pub fn overlay(self, overlay: Overlay) -> OverlayBuilder {
        let _ = overlay;
        todo!()
    }

    /// The graph.
    ///
    /// # Errors
    /// [`LayersError::UnregisteredOverlay`] for a stack path that names an
    /// overlay no one registered (and is not `#used`);
    /// [`LayersError::DuplicateOverlay`] for an overlay registered twice;
    /// [`LayersError::BadAt`] for an `at` with a segment that is neither a
    /// key nor `*`.
    pub fn build(self) -> Result<Graph, LayersError> {
        todo!()
    }
}

impl OverlayBuilder {
    /// Where the overlay exists: below each node this path matches. A
    /// `*` segment matches exactly one key at its depth, and is the only
    /// pattern there is: `agents.*` is every agent, never `agents` itself
    /// nor anything deeper. An index or a virtual segment is refused at
    /// [`GraphBuilder::build`].
    pub fn at(self, path: Path) -> OverlayAt {
        let _ = path;
        todo!()
    }
}

impl OverlayAt {
    /// The overlay is the node's own mapping laid over a base: the
    /// sibling block the node's `key` value names. `key` is read from the
    /// node (a `path!("engine")` is the node's own `engine` key), and
    /// `siblings` is the path from the ROOT of the mapping that holds the
    /// blocks. For `base_from_key(path!("engine"), path!("engines"))` at
    /// `agents.*`, the overlay of `agents.batch`, whose `engine` is
    /// `claude`, is `agents.batch` laid over `engines.claude`, per key at
    /// every depth, the node's keys winning. A node with no such `key`, or
    /// whose value is not text, or naming no sibling, has the node's own
    /// mapping as its overlay.
    pub fn base_from_key(self, key: Path, siblings: Path) -> GraphBuilder {
        let _ = (key, siblings);
        todo!()
    }

    /// The overlay is these paths' nodes merged in order, a later one
    /// winning per key at every depth (a list replacing whole), each read
    /// relative to the node the overlay is at. The paths may read through
    /// other overlays (`#engine.env`) and through `#used`; a path that
    /// finds nothing contributes nothing.
    pub fn stack(self, paths: impl IntoIterator<Item = Path>) -> GraphBuilder {
        let _ = paths;
        todo!()
    }

    /// The escape hatch, used by nothing yet: the overlay is whatever `f`
    /// computes from the node it is at, or no node where it returns
    /// `None`. Every leaf of what it returns is attributed to the layer of
    /// the node it was computed from.
    pub fn resolve(
        self,
        f: impl Fn(NodeRef<'_>) -> Option<Value> + Send + Sync + 'static,
    ) -> GraphBuilder {
        let _ = f;
        todo!()
    }
}

#[cfg(test)]
#[path = "builder.test.rs"]
mod tests;
