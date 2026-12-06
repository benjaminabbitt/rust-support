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

use std::collections::HashMap;
use std::sync::Arc;

use tidemark_files::Value;

use crate::tree::{placements, Cursor, Node, View};
use crate::{Graph, NodeRef, Origin, Overlay, Path, PlyError, Segment};

/// What an overlay is.
#[derive(Clone)]
enum Kind {
    Base { key: Path, siblings: Path },
    Stack(Vec<Path>),
    Resolve(Arc<dyn Fn(NodeRef<'_>) -> Option<Value> + Send + Sync>),
}

/// An overlay registered: its name, where it is, what it is.
#[derive(Clone)]
struct Def {
    overlay: Overlay,
    at: Path,
    kind: Kind,
}

/// A graph being assembled: its layers, lowest first, and its overlays.
/// Made by [`Graph::builder`].
#[must_use]
pub struct GraphBuilder {
    layers: Vec<(String, Value)>,
    defs: Vec<Def>,
}

/// An overlay named, not yet placed: [`OverlayBuilder::at`] says where.
#[must_use]
pub struct OverlayBuilder {
    builder: GraphBuilder,
    overlay: Overlay,
}

/// An overlay placed, not yet defined: one of [`OverlayAt::base_from_key`],
/// [`OverlayAt::stack`] and [`OverlayAt::resolve`] says what it is.
#[must_use]
pub struct OverlayAt {
    builder: GraphBuilder,
    overlay: Overlay,
    at: Path,
}

impl GraphBuilder {
    pub(crate) fn new() -> GraphBuilder {
        GraphBuilder {
            layers: Vec::new(),
            defs: Vec::new(),
        }
    }

    /// A layer on top of those added before it: `name` is what a show
    /// prints for a value from it, `tree` is its document, already upcast
    /// (this crate parses, upcasts, validates and renders nothing: a
    /// `${file:..}` string stays that string). Layers merge per key at
    /// every depth; where both hold a list, the higher layer's list
    /// replaces the lower whole; where one holds a mapping and the other
    /// anything else, the higher layer's value wins.
    pub fn layer(mut self, name: impl Into<String>, tree: Value) -> GraphBuilder {
        self.layers.push((name.into(), tree));
        self
    }

    /// Register `overlay`: a virtual `#name` node that exists below every
    /// node [`OverlayBuilder::at`] places it at. The built-in
    /// [`USED`](crate::USED) is never registered. Overlays are computed in
    /// the order they are registered, so a stack may read the overlays
    /// registered before its own; one naming a later overlay, or its own, is
    /// refused at [`GraphBuilder::build`] (order-independent resolution was not chosen: it
    /// needs a cycle check this order gets for free).
    pub fn overlay(self, overlay: Overlay) -> OverlayBuilder {
        OverlayBuilder {
            builder: self,
            overlay,
        }
    }

    /// The graph.
    ///
    /// # Errors
    /// [`PlyError::UnregisteredOverlay`] for a stack path that names an
    /// overlay no one registered (and is not `#used`);
    /// [`PlyError::OverlayRegisteredLater`] for a stack path that names an
    /// overlay registered after the stack's own, or its own;
    /// [`PlyError::DuplicateOverlay`] for an overlay registered twice
    /// (or `used`, which is built in);
    /// [`PlyError::BadAt`] for an `at` with a segment that is neither a
    /// key nor `*`.
    pub fn build(self) -> Result<Graph, PlyError> {
        self.check()?;
        let mut root: Option<Node> = None;
        for (layer, (_, tree)) in self.layers.iter().enumerate() {
            let node = Node::from_value(layer, tree);
            root = Some(match root {
                Some(low) => Node::merge(low, node),
                None => node,
            });
        }
        let mut graph = Graph {
            layers: self.layers.into_iter().map(|(name, _)| name).collect(),
            root: root.unwrap_or(Node::Map {
                entries: Vec::new(),
                origin: Origin { layer: 0 },
            }),
            overlays: HashMap::new(),
        };
        for def in &self.defs {
            let made = def.compute(&graph);
            for (at, node) in made {
                graph
                    .overlays
                    .insert((at, def.overlay.name().to_string()), node);
            }
        }
        Ok(graph)
    }

    /// The refusals that need no graph.
    fn check(&self) -> Result<(), PlyError> {
        let mut seen = vec![crate::USED.name()];
        for def in &self.defs {
            let name = def.overlay.name();
            if seen.contains(&name) {
                return Err(PlyError::DuplicateOverlay {
                    overlay: name.to_string(),
                });
            }
            seen.push(name);
        }
        for (at, def) in self.defs.iter().enumerate() {
            if let Some(bad) = def
                .at
                .segments()
                .iter()
                .find(|s| !matches!(s, Segment::Key(_) | Segment::Wildcard))
            {
                return Err(PlyError::BadAt {
                    overlay: def.overlay.name().to_string(),
                    at: def.at.to_string(),
                    segment: bad.to_string(),
                });
            }
            let Kind::Stack(paths) = &def.kind else {
                continue;
            };
            for path in paths {
                for segment in path.segments() {
                    match segment {
                        Segment::Virtual(named) if !seen.contains(&named.as_str()) => {
                            return Err(PlyError::UnregisteredOverlay {
                                overlay: def.overlay.name().to_string(),
                                named: named.clone(),
                            });
                        }
                        Segment::Virtual(named)
                            if !crate::USED.name().eq(named)
                                && !self.defs[..at].iter().any(|d| d.overlay.name() == named) =>
                        {
                            return Err(PlyError::OverlayRegisteredLater {
                                overlay: def.overlay.name().to_string(),
                                named: named.clone(),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }
}

impl Def {
    /// The overlay at each node it is placed at, by the node's path of keys.
    fn compute(&self, graph: &Graph) -> Vec<(Vec<String>, Node)> {
        placements(&graph.root, self.at.segments())
            .into_iter()
            .filter_map(|(at, node)| {
                let cursor = Cursor {
                    view: View::Node(node),
                    real: Some(at.clone()),
                };
                Some((at, self.make(graph, cursor)?))
            })
            .collect()
    }

    fn make(&self, graph: &Graph, at: Cursor<'_>) -> Option<Node> {
        match &self.kind {
            Kind::Base { key, siblings } => {
                let own = at.view.to_node();
                let base = || {
                    let named = at.clone().walk(graph, key.segments())?;
                    let View::Node(Node::Leaf {
                        value: Value::Str(name),
                        ..
                    }) = named.view
                    else {
                        return None;
                    };
                    let found = Cursor::root(graph)
                        .walk(graph, siblings.segments())?
                        .step(graph, &Segment::Key(name.clone()))?;
                    Some(found.view.to_node())
                };
                Some(match base() {
                    Some(base) => Node::merge(base, own),
                    None => own,
                })
            }
            Kind::Stack(paths) => paths
                .iter()
                .filter_map(|path| Some(at.clone().walk(graph, path.segments())?.view.to_node()))
                .reduce(Node::merge),
            Kind::Resolve(f) => {
                let node = NodeRef::at(graph, at, Path::root());
                let origin = node.top_layer();
                let value = f(node)?;
                Some(Node::from_value(origin.layer, &value))
            }
        }
    }
}

impl OverlayBuilder {
    /// Where the overlay exists: below each node this path matches. A
    /// `*` segment matches exactly one key at its depth, and is the only
    /// pattern there is: `agents.*` is every agent, never `agents` itself
    /// nor anything deeper. An index or a virtual segment is refused at
    /// [`GraphBuilder::build`].
    pub fn at(self, path: Path) -> OverlayAt {
        OverlayAt {
            builder: self.builder,
            overlay: self.overlay,
            at: path,
        }
    }
}

impl OverlayAt {
    fn define(mut self, kind: Kind) -> GraphBuilder {
        self.builder.defs.push(Def {
            overlay: self.overlay,
            at: self.at,
            kind,
        });
        self.builder
    }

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
        self.define(Kind::Base { key, siblings })
    }

    /// The overlay is these paths' nodes merged in order, a later one
    /// winning per key at every depth (a list replacing whole), each read
    /// relative to the node the overlay is at. The paths may read through
    /// other overlays (`#engine.env`) and through `#used`; a path that
    /// finds nothing contributes nothing.
    pub fn stack(self, paths: impl IntoIterator<Item = Path>) -> GraphBuilder {
        self.define(Kind::Stack(paths.into_iter().collect()))
    }

    /// The escape hatch, used by nothing yet: the overlay is whatever `f`
    /// computes from the node it is at, or no node where it returns
    /// `None`. Every leaf of what it returns is attributed to the highest
    /// layer any leaf of the node it was computed from came from.
    pub fn resolve(
        self,
        f: impl Fn(NodeRef<'_>) -> Option<Value> + Send + Sync + 'static,
    ) -> GraphBuilder {
        self.define(Kind::Resolve(Arc::new(f)))
    }
}

#[cfg(test)]
#[path = "builder.test.rs"]
mod tests;
