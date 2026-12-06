//! A serde `Deserializer` that walks a node of the graph directly, overlays
//! and `#used` already resolved by the read that found it, so a type is read
//! without a copy through a `Value`, and a refusal knows WHERE it is: the
//! leaf's path as reached and the layer its value came from. The shape is
//! figment's (`value/de.rs`): one deserializer over the tree, a map access
//! over its keys, a sequence access over its items; the origin it can add
//! comes with [`Sourced`](crate::Sourced).
//!
//! Covered: scalars (bool, integers, floats, strings, chars), `Option`
//! (null, or an absent key by serde's own default), sequences and tuples
//! (a list is a leaf and reads as a sequence), structs and maps (unknown
//! keys ignored), newtypes, enums (a unit variant from a string, any
//! variant from a one-key mapping, externally tagged), and `Sourced<T>`.
//! Not covered: borrowed data (`&str`, `&[u8]`: the type must own what it
//! reads, which `decode`'s `DeserializeOwned` says), byte strings, and
//! internally or adjacently tagged and untagged enums beyond what serde's
//! own buffering of this deserializer's `deserialize_any` gives them.

use std::fmt;

use serde::de::value::{StrDeserializer, U64Deserializer};
use serde::de::{
    self, Deserialize, DeserializeSeed, Deserializer, EnumAccess, Expected, IntoDeserializer,
    MapAccess, SeqAccess, Unexpected, VariantAccess, Visitor,
};
use serde::forward_to_deserialize_any;
use tidemark_files::Value;

use crate::sourced;
use crate::tree::{Node, View};
use crate::{Graph, Origin, Path, PlyError};

/// A refusal, as serde sees it, and where it happened once a node has
/// claimed it: the deepest node to see it is the one that names it.
#[derive(Debug)]
pub(crate) struct DeError {
    kind: Kind,
    at: Option<(Path, Option<Origin>)>,
}

#[derive(Debug)]
enum Kind {
    Failed(String),
    SourcedNeedsLeaf(Path),
}

impl DeError {
    fn failed(message: String) -> DeError {
        DeError {
            kind: Kind::Failed(message),
            at: None,
        }
    }

    /// This refusal at `path`, a leaf of layer `origin` or a mapping with
    /// none, unless a deeper node already said where it is.
    fn located(mut self, path: &Path, origin: Option<Origin>) -> DeError {
        if self.at.is_none() {
            self.at = Some((path.clone(), origin));
        }
        self
    }

    /// The coded error, the layer named from the graph.
    pub(crate) fn into_ply(self, graph: &Graph, root: &Path) -> PlyError {
        let reason = match self.kind {
            Kind::Failed(reason) => reason,
            Kind::SourcedNeedsLeaf(path) => {
                return PlyError::SourcedNeedsLeaf {
                    path: path.to_string(),
                }
            }
        };
        match self.at {
            Some((path, Some(origin))) => PlyError::DecodeFailed {
                path: path.to_string(),
                layer: graph.layer_name(origin).to_string(),
                reason,
            },
            Some((path, None)) => PlyError::DecodeFailedAtMapping {
                path: path.to_string(),
                reason,
            },
            None => PlyError::DecodeFailedAtMapping {
                path: root.to_string(),
                reason,
            },
        }
    }
}

impl fmt::Display for DeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            Kind::Failed(message) => f.write_str(message),
            Kind::SourcedNeedsLeaf(path) => {
                write!(f, "{path} is a mapping, which has no one layer")
            }
        }
    }
}

impl std::error::Error for DeError {}

/// What a refused value is, as a phrase.
fn found(unexpected: &Unexpected<'_>) -> String {
    match unexpected {
        Unexpected::Bool(_) => "a boolean".into(),
        Unexpected::Unsigned(_) | Unexpected::Signed(_) => "an integer".into(),
        Unexpected::Float(_) => "a float".into(),
        Unexpected::Str(_) => "a string".into(),
        Unexpected::Unit | Unexpected::Option => "null".into(),
        Unexpected::Seq => "a list".into(),
        Unexpected::Map => "a map".into(),
        other => other.to_string(),
    }
}

impl de::Error for DeError {
    fn custom<T: fmt::Display>(message: T) -> DeError {
        DeError::failed(message.to_string())
    }

    fn invalid_type(unexpected: Unexpected<'_>, expected: &dyn Expected) -> DeError {
        DeError::failed(format!("expected {expected}, found {}", found(&unexpected)))
    }
}

/// The parts of a node a deserializer needs.
enum Shape<'g> {
    Scalar(&'g Value, Origin),
    List(&'g [Value], Origin),
    Map(Entries<'g>, Origin),
}

#[derive(Clone, Copy)]
enum Entries<'g> {
    Nodes(&'g [(String, Node)]),
    Values(&'g [(String, Value)], Origin),
}

impl<'g> Entries<'g> {
    fn len(self) -> usize {
        match self {
            Entries::Nodes(e) => e.len(),
            Entries::Values(e, _) => e.len(),
        }
    }

    fn get(self, at: usize) -> (&'g str, View<'g>) {
        match self {
            Entries::Nodes(e) => (e[at].0.as_str(), View::Node(&e[at].1)),
            Entries::Values(e, origin) => (e[at].0.as_str(), View::Value(&e[at].1, origin)),
        }
    }
}

fn shape(view: View<'_>) -> Shape<'_> {
    match view {
        View::Node(Node::Map { entries, origin }) => Shape::Map(Entries::Nodes(entries), *origin),
        View::Node(Node::Leaf { value, origin }) => of_value(value, *origin),
        View::Value(value, origin) => of_value(value, origin),
    }
}

fn of_value(value: &Value, origin: Origin) -> Shape<'_> {
    match value {
        Value::Seq(items) => Shape::List(items, origin),
        Value::Map(entries) => Shape::Map(Entries::Values(entries, origin), origin),
        scalar => Shape::Scalar(scalar, origin),
    }
}

/// The deserializer of one node.
#[derive(Clone)]
pub(crate) struct NodeDe<'g> {
    view: View<'g>,
    path: Path,
}

impl<'g> NodeDe<'g> {
    pub(crate) fn new(view: View<'g>, path: Path) -> NodeDe<'g> {
        NodeDe { view, path }
    }

    /// The layer of this node, if it is a leaf (an empty mapping is one).
    fn leaf_origin(&self) -> Option<Origin> {
        match shape(self.view) {
            Shape::Scalar(_, o) | Shape::List(_, o) => Some(o),
            Shape::Map(entries, o) => (entries.len() == 0).then_some(o),
        }
    }

    fn locate<T>(&self, result: Result<T, DeError>) -> Result<T, DeError> {
        result.map_err(|e| e.located(&self.path, self.leaf_origin()))
    }

    fn visit<'de, V: Visitor<'de>>(&self, visitor: V) -> Result<V::Value, DeError> {
        let result = match shape(self.view) {
            Shape::Scalar(value, _) => match value {
                Value::Null => visitor.visit_unit(),
                Value::Bool(b) => visitor.visit_bool(*b),
                Value::Int(i) => visitor.visit_i64(*i),
                Value::UInt(u) => visitor.visit_u64(*u),
                Value::Float(f) => visitor.visit_f64(*f),
                Value::Str(s) => visitor.visit_str(s),
                Value::Seq(_) | Value::Map(_) => {
                    Err(DeError::failed("a container is no scalar".into()))
                }
            },
            Shape::List(items, origin) => visitor.visit_seq(Items {
                items,
                origin,
                at: 0,
                path: &self.path,
            }),
            Shape::Map(entries, _) => visitor.visit_map(Fields {
                entries,
                at: 0,
                pending: None,
                path: &self.path,
            }),
        };
        self.locate(result)
    }

    /// `Sourced`: the origin of the leaf, then the leaf.
    fn visit_sourced<'de, V: Visitor<'de>>(&self, visitor: V) -> Result<V::Value, DeError> {
        let Some(origin) = self.leaf_origin() else {
            return Err(DeError {
                kind: Kind::SourcedNeedsLeaf(self.path.clone()),
                at: None,
            });
        };
        let result = visitor.visit_map(SourcedFields {
            origin,
            node: self.clone(),
            at: 0,
        });
        self.locate(result)
    }
}

impl<'de> Deserializer<'de> for NodeDe<'_> {
    type Error = DeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DeError> {
        self.visit(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DeError> {
        if matches!(shape(self.view), Shape::Scalar(Value::Null, _)) {
            let result = visitor.visit_none();
            return self.locate(result);
        }
        let result = visitor.visit_some(self.clone());
        self.locate(result)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, DeError> {
        let result = visitor.visit_newtype_struct(self.clone());
        self.locate(result)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DeError> {
        if name == sourced::NAME {
            return self.visit_sourced(visitor);
        }
        self.visit(visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DeError> {
        let result = match shape(self.view) {
            Shape::Scalar(Value::Str(s), _) => visitor.visit_enum(s.as_str().into_deserializer()),
            Shape::Map(entries, _) if entries.len() == 1 => {
                let (variant, view) = entries.get(0);
                visitor.visit_enum(Variant {
                    name: variant,
                    content: NodeDe::new(view, self.path.clone().key(variant)),
                })
            }
            _ => Err(de::Error::invalid_type(
                self.unexpected(),
                &"a string or a one-key map naming a variant",
            )),
        };
        self.locate(result)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, DeError> {
        visitor.visit_unit()
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map identifier
    }
}

impl NodeDe<'_> {
    fn unexpected(&self) -> Unexpected<'_> {
        match shape(self.view) {
            Shape::Scalar(Value::Null, _) => Unexpected::Unit,
            Shape::Scalar(Value::Bool(b), _) => Unexpected::Bool(*b),
            Shape::Scalar(Value::Int(i), _) => Unexpected::Signed(*i),
            Shape::Scalar(Value::UInt(u), _) => Unexpected::Unsigned(*u),
            Shape::Scalar(Value::Float(f), _) => Unexpected::Float(*f),
            Shape::Scalar(Value::Str(s), _) => Unexpected::Str(s),
            Shape::Scalar(..) => Unexpected::Other("a container"),
            Shape::List(..) => Unexpected::Seq,
            Shape::Map(..) => Unexpected::Map,
        }
    }
}

/// The items of a list: each a value of the leaf, with the leaf's layer.
struct Items<'a> {
    items: &'a [Value],
    origin: Origin,
    at: usize,
    path: &'a Path,
}

impl<'de> SeqAccess<'de> for Items<'_> {
    type Error = DeError;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, DeError> {
        let Some(item) = self.items.get(self.at) else {
            return Ok(None);
        };
        let path = self.path.clone().index(self.at);
        self.at += 1;
        seed.deserialize(NodeDe::new(View::Value(item, self.origin), path))
            .map(Some)
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.items.len() - self.at)
    }
}

/// The keys of a mapping, each with its node.
struct Fields<'a, 'g> {
    entries: Entries<'g>,
    at: usize,
    pending: Option<(&'g str, View<'g>)>,
    path: &'a Path,
}

impl<'de, 'g> MapAccess<'de> for Fields<'_, 'g> {
    type Error = DeError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, DeError> {
        if self.at >= self.entries.len() {
            return Ok(None);
        }
        let (key, view) = self.entries.get(self.at);
        self.at += 1;
        self.pending = Some((key, view));
        seed.deserialize(StrDeserializer::<DeError>::new(key))
            .map(Some)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, DeError> {
        let (key, view) = self
            .pending
            .take()
            .ok_or_else(|| DeError::failed("a value before its key".into()))?;
        seed.deserialize(NodeDe::new(view, self.path.clone().key(key)))
    }

    fn size_hint(&self) -> Option<usize> {
        Some(self.entries.len() - self.at)
    }
}

/// What a `Sourced` is asked for: its layer, then its value.
struct SourcedFields<'g> {
    origin: Origin,
    node: NodeDe<'g>,
    at: usize,
}

impl<'de> MapAccess<'de> for SourcedFields<'_> {
    type Error = DeError;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, DeError> {
        let Some(field) = sourced::FIELDS.get(self.at) else {
            return Ok(None);
        };
        seed.deserialize(StrDeserializer::<DeError>::new(field))
            .map(Some)
    }

    fn next_value_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, DeError> {
        let first = self.at == 0;
        self.at += 1;
        if first {
            let layer = u64::try_from(self.origin.layer).unwrap_or(u64::MAX);
            return seed.deserialize(U64Deserializer::<DeError>::new(layer));
        }
        seed.deserialize(self.node.clone())
    }
}

/// An externally tagged variant: its name, then its content.
struct Variant<'g> {
    name: &'g str,
    content: NodeDe<'g>,
}

impl<'de, 'g> EnumAccess<'de> for Variant<'g> {
    type Error = DeError;
    type Variant = NodeDe<'g>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, NodeDe<'g>), DeError> {
        let name = seed.deserialize(StrDeserializer::<DeError>::new(self.name))?;
        Ok((name, self.content))
    }
}

impl<'de> VariantAccess<'de> for NodeDe<'_> {
    type Error = DeError;

    fn unit_variant(self) -> Result<(), DeError> {
        <()>::deserialize(self)
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, DeError> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _len: usize, visitor: V) -> Result<V::Value, DeError> {
        self.deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, DeError> {
        self.deserialize_any(visitor)
    }
}
