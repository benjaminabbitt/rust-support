//! The merged tree, and the one walk that reads it: layers merged per key,
//! views of nodes (real, virtual, or inside a list), and the step from a
//! node by one segment.

use tidemark_files::Value;

use crate::{Graph, Origin, Segment};

/// What a mapping with no keys is, as a leaf.
pub(crate) static EMPTY_MAP: Value = Value::Map(Vec::new());

/// A node of the merged tree: a leaf (a scalar, or a list whole) with the
/// layer whose value won, or a mapping of nodes.
#[derive(Clone, Debug)]
pub(crate) enum Node {
    Leaf {
        value: Value,
        origin: Origin,
    },
    /// `origin` is the highest layer that holds the mapping: only an empty
    /// mapping, which is a leaf, ever shows it.
    Map {
        entries: Vec<(String, Node)>,
        origin: Origin,
    },
}

impl Node {
    /// A layer's document as nodes, every leaf from layer `layer`.
    pub(crate) fn from_value(layer: usize, value: &Value) -> Node {
        let origin = Origin { layer };
        match value {
            Value::Map(entries) => Node::Map {
                entries: entries
                    .iter()
                    .map(|(k, v)| (k.clone(), Node::from_value(layer, v)))
                    .collect(),
                origin,
            },
            other => Node::Leaf {
                value: other.clone(),
                origin,
            },
        }
    }

    /// The document these nodes hold.
    pub(crate) fn to_value(&self) -> Value {
        match self {
            Node::Leaf { value, .. } => value.clone(),
            Node::Map { entries, .. } => Value::Map(
                entries
                    .iter()
                    .map(|(k, n)| (k.clone(), n.to_value()))
                    .collect(),
            ),
        }
    }

    /// `high` laid over `low`: per key at every depth, a list or a scalar
    /// of `high` replacing whole, a mapping of `high` over anything but a
    /// mapping replacing it.
    pub(crate) fn merge(low: Node, high: Node) -> Node {
        match (low, high) {
            (
                Node::Map {
                    mut entries,
                    origin: low_origin,
                },
                Node::Map {
                    entries: over,
                    origin: high_origin,
                },
            ) => {
                for (key, node) in over {
                    match entries.iter().position(|(k, _)| *k == key) {
                        Some(at) => {
                            let held = std::mem::replace(
                                &mut entries[at].1,
                                Node::Leaf {
                                    value: Value::Null,
                                    origin: low_origin,
                                },
                            );
                            entries[at].1 = Node::merge(held, node);
                        }
                        None => entries.push((key, node)),
                    }
                }
                Node::Map {
                    entries,
                    origin: low_origin.max(high_origin),
                }
            }
            (_, high) => high,
        }
    }

    /// The highest layer any leaf below holds.
    pub(crate) fn top_layer(&self) -> Origin {
        match self {
            Node::Leaf { origin, .. } => *origin,
            Node::Map { entries, origin } => entries
                .iter()
                .map(|(_, n)| n.top_layer())
                .max()
                .unwrap_or(*origin),
        }
    }
}

/// A place in the graph: a node of the merged tree or of an overlay, or a
/// value inside a list (which is a leaf whole, so its parts have its origin).
#[derive(Clone, Copy, Debug)]
pub(crate) enum View<'g> {
    Node(&'g Node),
    Value(&'g Value, Origin),
}

impl View<'_> {
    /// The text this is, if it is a string.
    fn text(self) -> Option<String> {
        match self {
            View::Node(Node::Leaf {
                value: Value::Str(s),
                ..
            })
            | View::Value(Value::Str(s), _) => Some(s.clone()),
            _ => None,
        }
    }

    /// This as owned nodes.
    pub(crate) fn to_node(self) -> Node {
        match self {
            View::Node(n) => n.clone(),
            View::Value(v, origin) => Node::from_value(origin.layer, v),
        }
    }
}

/// A view, and the path of real keys it was reached by, while it has one:
/// overlays are placed at real paths only.
#[derive(Clone, Debug)]
pub(crate) struct Cursor<'g> {
    pub(crate) view: View<'g>,
    pub(crate) real: Option<Vec<String>>,
}

impl<'g> Cursor<'g> {
    pub(crate) fn root(graph: &'g Graph) -> Cursor<'g> {
        Cursor {
            view: View::Node(&graph.root),
            real: Some(Vec::new()),
        }
    }

    /// The cursor `segments` lead to from this one.
    pub(crate) fn walk(self, graph: &'g Graph, segments: &[Segment]) -> Option<Cursor<'g>> {
        segments
            .iter()
            .try_fold(self, |cursor, segment| cursor.step(graph, segment))
    }

    /// One segment on.
    pub(crate) fn step(self, graph: &'g Graph, segment: &Segment) -> Option<Cursor<'g>> {
        match segment {
            Segment::Key(key) => self.key(key),
            Segment::Index(i) => {
                let (items, origin) = match self.view {
                    View::Node(Node::Leaf {
                        value: Value::Seq(items),
                        origin,
                    }) => (items, *origin),
                    View::Value(Value::Seq(items), origin) => (items, origin),
                    _ => return None,
                };
                Some(Cursor {
                    view: View::Value(items.get(*i)?, origin),
                    real: None,
                })
            }
            Segment::Virtual(name) if name == crate::USED.name() => {
                let selected = self.clone().key("use")?.view.text()?;
                self.key(&selected)
            }
            Segment::Virtual(name) => {
                let at = self.real?;
                let node = graph.overlays.get(&(at, name.clone()))?;
                Some(Cursor {
                    view: View::Node(node),
                    real: None,
                })
            }
            Segment::Wildcard => None,
        }
    }

    fn key(self, key: &str) -> Option<Cursor<'g>> {
        let view = match self.view {
            View::Node(Node::Map { entries, .. }) => {
                View::Node(&entries.iter().find(|(k, _)| k == key)?.1)
            }
            View::Value(Value::Map(entries), origin) => {
                View::Value(&entries.iter().find(|(k, _)| k == key)?.1, origin)
            }
            _ => return None,
        };
        let real = self.real.map(|mut path| {
            path.push(key.to_string());
            path
        });
        Some(Cursor { view, real })
    }
}

/// The real nodes `at` places an overlay at, each with its path of keys: a
/// key is that key, a wildcard is every key at its depth.
pub(crate) fn placements<'g>(root: &'g Node, at: &[Segment]) -> Vec<(Vec<String>, &'g Node)> {
    let mut found = vec![(Vec::new(), root)];
    for segment in at {
        let mut next = Vec::new();
        for (path, node) in found {
            let Node::Map { entries, .. } = node else {
                continue;
            };
            for (key, child) in entries {
                if matches!(segment, Segment::Wildcard) || *segment == Segment::Key(key.clone()) {
                    let mut at = path.clone();
                    at.push(key.clone());
                    next.push((at, child));
                }
            }
        }
        found = next;
    }
    found
}
