//! The graph, and reading it: [`Graph::get`], [`NodeRef`], and the walk of
//! a node's leaves with the layer each came from.
//!
//! The graph is READ-ONLY. A virtual node (`#used`, an overlay) is a view
//! computed from the layers; there is no write through it, and no write
//! at all. Overlay results are owned nodes inside the graph's own lookup:
//! there is no public `overlay()` and no public node id.

use std::marker::PhantomData;

use serde::de::DeserializeOwned;
use tidemark_files::Value;

use crate::{GraphBuilder, LayersError, Path};

/// Which layer a node, or a leaf, came from: the index of the layer, in the
/// order the builder added them (0 is the lowest). A mapping's origin is
/// the highest layer that holds that mapping; a leaf's, the layer whose
/// value won. [`Graph::layer_name`] says its name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Origin {
    pub layer: usize,
}

/// The merged layers, and the overlays registered over them. Built by
/// [`Graph::builder`]; read by [`Graph::get`].
pub struct Graph(PhantomData<()>);

/// A node of the graph: real, or virtual. Borrowed from the graph, cheap
/// to copy.
#[derive(Clone, Copy)]
pub struct NodeRef<'g>(PhantomData<&'g Graph>);

/// One leaf under a node: a scalar, an empty mapping, or a whole list
/// (a list is replaced whole by a layer, so it has one origin).
#[derive(Clone, PartialEq, Debug)]
pub struct Leaf<'g> {
    /// Where the leaf is, relative to the node walked.
    pub path: Path,
    /// What it holds.
    pub value: &'g Value,
    /// The layer whose value won.
    pub origin: Origin,
}

impl Graph {
    /// An empty builder: layers lowest first, then the overlays.
    pub fn builder() -> GraphBuilder {
        todo!()
    }

    /// The node at `path` from the root, through real and virtual
    /// segments alike. `None` where there is none: a key no layer holds,
    /// `#used` on a mapping with no `use`, an overlay that finds nothing.
    pub fn get(&self, path: &Path) -> Option<NodeRef<'_>> {
        let _ = path;
        todo!()
    }

    /// The name the layer of `origin` was added under.
    ///
    /// # Panics
    /// If `origin` is not one of this graph's.
    pub fn layer_name(&self, origin: Origin) -> &str {
        let _ = origin;
        todo!()
    }
}

impl<'g> NodeRef<'g> {
    /// The node at `relative` from this one: `graph.get(a.b)?.get(c)`
    /// and `graph.get(a.b.c)` are the same node.
    pub fn get(&self, relative: &Path) -> Option<NodeRef<'g>> {
        let _ = relative;
        todo!()
    }

    /// The layer this node came from (see [`Origin`]).
    pub fn origin(&self) -> Origin {
        todo!()
    }

    /// The path this node was reached by from the root, virtual segments
    /// as written.
    pub fn path(&self) -> &Path {
        todo!()
    }

    /// This node as a `T`: a key the type does not name is ignored, as
    /// tidemark's typed reads do.
    ///
    /// # Errors
    /// [`LayersError::DecodeFailed`] for a node that is not a `T`.
    pub fn decode<T: DeserializeOwned>(&self) -> Result<T, LayersError> {
        todo!()
    }

    /// Every leaf under this node (the node itself, when it is one), in
    /// the order the layers hold them, each with the layer it came from:
    /// what a show prints.
    pub fn leaves(&self) -> Vec<Leaf<'g>> {
        todo!()
    }
}

#[cfg(test)]
#[path = "graph.test.rs"]
mod tests;
