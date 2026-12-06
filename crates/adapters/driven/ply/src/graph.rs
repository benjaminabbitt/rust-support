//! The graph, and reading it: [`Graph::get`], [`NodeRef`], and the walk of
//! a node's leaves with the layer each came from.
//!
//! The graph is READ-ONLY. A virtual node (`#used`, an overlay) is a view
//! computed from the layers; there is no write through it, and no write
//! at all. Overlay results are owned nodes inside the graph's own lookup:
//! there is no public `overlay()` and no public node id.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use tidemark_files::Value;

use crate::decode::NodeDe;
use crate::tree::{Cursor, Node, View, EMPTY_MAP};
use crate::{GraphBuilder, Path, PlyError};

/// Which layer a leaf came from: the index of the layer, in the order the
/// builder added them (0 is the lowest), the one whose value won. Only a
/// [`Leaf`] has one: a mapping is a composite of several layers, and any one
/// label would be wrong for it. [`Graph::layer_name`] says its name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Origin {
    pub layer: usize,
}

/// The merged layers, and the overlays registered over them. Built by
/// [`Graph::builder`]; read by [`Graph::get`].
pub struct Graph {
    pub(crate) layers: Vec<String>,
    pub(crate) root: Node,
    /// The overlay results, by the real path of the node each is at and the
    /// overlay's name.
    pub(crate) overlays: HashMap<(Vec<String>, String), Node>,
}

/// A node of the graph: real, or virtual. Borrowed from the graph, cheap
/// to clone.
#[derive(Clone)]
pub struct NodeRef<'g> {
    graph: &'g Graph,
    view: View<'g>,
    real: Option<Vec<String>>,
    path: Path,
}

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
        GraphBuilder::new()
    }

    /// The node at `path` from the root, through real and virtual
    /// segments alike. `None` where there is none: a key no layer holds,
    /// `#used` on a mapping with no `use`, an overlay that finds nothing.
    pub fn get(&self, path: &Path) -> Option<NodeRef<'_>> {
        let cursor = Cursor::root(self).walk(self, path.segments())?;
        Some(NodeRef::at(self, cursor, path.clone()))
    }

    /// The name the layer of `origin` was added under.
    ///
    /// # Panics
    /// If `origin` is not one of this graph's.
    pub fn layer_name(&self, origin: Origin) -> &str {
        &self.layers[origin.layer]
    }
}

impl<'g> NodeRef<'g> {
    pub(crate) fn at(graph: &'g Graph, cursor: Cursor<'g>, path: Path) -> NodeRef<'g> {
        NodeRef {
            graph,
            view: cursor.view,
            real: cursor.real,
            path,
        }
    }

    /// The node at `relative` from this one: `graph.get(a.b)?.get(c)`
    /// and `graph.get(a.b.c)` are the same node.
    pub fn get(&self, relative: &Path) -> Option<NodeRef<'g>> {
        let cursor = Cursor {
            view: self.view,
            real: self.real.clone(),
        }
        .walk(self.graph, relative.segments())?;
        Some(NodeRef::at(self.graph, cursor, self.path.joined(relative)))
    }

    /// The path this node was reached by from the root, virtual segments
    /// as written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// This node as a `T`, read straight from the graph (overlays and
    /// `#used` included) by a serde deserializer that walks it: a key the
    /// type does not name is ignored, a `Sourced<T>` field is the value with
    /// its layer.
    ///
    /// # Errors
    /// [`PlyError::DecodeFailed`] for a leaf that is not what the type asks,
    /// with the leaf's path as reached and the name of its layer
    /// (`agents.batch.#env.KEY: expected a map, found a string (layer
    /// project)`); [`PlyError::DecodeFailedAtMapping`] for a mapping that
    /// is not (a missing field), which has no one layer;
    /// [`PlyError::SourcedNeedsLeaf`] for a `Sourced` asked of a mapping.
    pub fn decode<T: DeserializeOwned>(&self) -> Result<T, PlyError> {
        T::deserialize(NodeDe::new(self.view, self.path.clone()))
            .map_err(|e| e.into_ply(self.graph, &self.path))
    }

    /// Every leaf under this node (the node itself, when it is one), in
    /// the order the layers hold them, each with the layer it came from:
    /// what a show prints.
    pub fn leaves(&self) -> Vec<Leaf<'g>> {
        let mut out = Vec::new();
        match self.view {
            View::Node(node) => node_leaves(node, &Path::root(), &mut out),
            View::Value(value, origin) => value_leaves(value, origin, &Path::root(), &mut out),
        }
        out
    }

    /// The highest layer any leaf under this node came from.
    pub(crate) fn top_layer(&self) -> Origin {
        match self.view {
            View::Node(node) => node.top_layer(),
            View::Value(_, origin) => origin,
        }
    }
}

fn node_leaves<'g>(node: &'g Node, at: &Path, out: &mut Vec<Leaf<'g>>) {
    match node {
        Node::Leaf { value, origin } => out.push(Leaf {
            path: at.clone(),
            value,
            origin: *origin,
        }),
        Node::Map { entries, origin } if entries.is_empty() => out.push(Leaf {
            path: at.clone(),
            value: &EMPTY_MAP,
            origin: *origin,
        }),
        Node::Map { entries, .. } => {
            for (key, child) in entries {
                node_leaves(child, &at.clone().key(key), out);
            }
        }
    }
}

fn value_leaves<'g>(value: &'g Value, origin: Origin, at: &Path, out: &mut Vec<Leaf<'g>>) {
    match value {
        Value::Map(entries) if !entries.is_empty() => {
            for (key, child) in entries {
                value_leaves(child, origin, &at.clone().key(key), out);
            }
        }
        other => out.push(Leaf {
            path: at.clone(),
            value: other,
            origin,
        }),
    }
}

#[cfg(test)]
#[path = "graph.test.rs"]
mod tests;

#[cfg(test)]
#[path = "decode.test.rs"]
mod decode_tests;
