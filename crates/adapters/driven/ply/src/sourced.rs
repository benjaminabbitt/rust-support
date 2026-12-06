//! [`Sourced`]: a value read from the graph with the layer it came from.

use std::fmt;
use std::marker::PhantomData;
use std::ops::Deref;

use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};

use crate::Origin;

/// The name of the pseudo-struct a [`Sourced`] deserializes as, which the
/// graph's deserializer recognises in `deserialize_struct` and answers with
/// the origin and the value. The technique is figment's `Tagged` (its
/// `value/magic.rs`): a reserved struct name and field names stand in for
/// a request no serde type can make.
pub(crate) const NAME: &str = "___ply_sourced";
pub(crate) const FIELDS: [&str; 2] = ["___ply_sourced_layer", "___ply_sourced_value"];

/// A `T` and the layer it came from, for a field of a type read with
/// [`NodeRef::decode`](crate::NodeRef::decode):
///
/// ```ignore
/// #[derive(Deserialize)]
/// struct Env {
///     #[serde(rename = "ANTHROPIC_API_KEY")]
///     key: Sourced<String>,
/// }
/// // env.key.origin(), and *env.key is the String
/// ```
///
/// It is a LEAF's origin, so `T` must come from a leaf: a scalar, or a
/// list (a list is replaced whole by a layer, so it has one). Asked of a
/// mapping, which is made of several layers and has no one to say, the
/// decode is refused with `ply-sourced-needs-leaf`.
///
/// Only the graph's deserializer can answer for the origin. Read through any
/// other serde deserializer (JSON, say), a `Sourced<T>` is NOT `T`: it fails
/// with serde's own "invalid type, expected a value read from a ply graph",
/// never a made-up origin. Read a plain `T` there.
#[derive(Clone, Debug)]
pub struct Sourced<T> {
    origin: Origin,
    value: T,
}

impl<T> Sourced<T> {
    /// The layer the value came from; its name is
    /// [`Graph::layer_name`](crate::Graph::layer_name).
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// The value, the origin dropped.
    pub fn into_inner(self) -> T {
        self.value
    }
}

impl<T> Deref for Sourced<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: PartialEq> PartialEq for Sourced<T> {
    /// By value: where two values came from is no part of what they are.
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

struct SourcedVisitor<T>(PhantomData<T>);

impl<'de, T: Deserialize<'de>> Visitor<'de> for SourcedVisitor<T> {
    type Value = Sourced<T>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value read from a ply graph")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Sourced<T>, A::Error> {
        let key = |map: &mut A, field: &'static str| match map.next_key::<String>()? {
            Some(k) if k == field => Ok(()),
            _ => Err(de::Error::missing_field(field)),
        };
        key(&mut map, FIELDS[0])?;
        let layer = usize::try_from(map.next_value::<u64>()?)
            .map_err(|_| de::Error::custom("a layer index past usize"))?;
        key(&mut map, FIELDS[1])?;
        let value = map.next_value()?;
        Ok(Sourced {
            origin: Origin { layer },
            value,
        })
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Sourced<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Sourced<T>, D::Error> {
        deserializer.deserialize_struct(NAME, &FIELDS, SourcedVisitor(PhantomData))
    }
}
