//! The neutral tree every format's document is diffed and edited through:
//! [`Value`], made from any serde type ([`to_value`]) and read from any
//! format's deserializer (`Value: Deserialize`).
//!
//! - **Scalars keep their kind:** null, a bool, an integer (signed, or
//!   unsigned beyond `i64`), a float, a string. Numbers compare by value
//!   ([`Value::same`]): `1`, `1.0` and `1e0` are one number.
//! - **Mappings keep their order** and have string keys: a key that
//!   serializes as a bool or a number is its text; one that is a sequence, a
//!   mapping or null is refused ([`FilesError::KeyNotScalar`]), as is one
//!   key twice ([`FilesError::DuplicateKey`]).
//! - **Enums** are serde's external form: a unit variant its name, any
//!   other a mapping of one key, the variant, to its content.
//! - **Nothing is null but nothing:** `None`, `()` and a unit struct are
//!   [`Value::Null`]; `Some(v)` is `v`; a field serde skips is not there.
//!
//! The serializer was raised from the strict YAML reader's encode, its
//! scalars given their kinds.

use std::fmt;

use doc_path::{DocPath, Segment};
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{self, Serialize, Serializer};

use crate::FilesError;

/// A document's tree, knowing no format.
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    /// An integer above `i64::MAX`.
    UInt(u64),
    Float(f64),
    Str(String),
    Seq(Vec<Value>),
    Map(Vec<(String, Value)>),
}

impl Value {
    /// What it is, as a word (`null`, `bool`, `int`, `float`, `string`,
    /// `list`, `mapping`).
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "bool",
            Value::Int(_) | Value::UInt(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "string",
            Value::Seq(_) => "list",
            Value::Map(_) => "mapping",
        }
    }

    /// The value of `key`, for a mapping.
    pub fn entry(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn step(&self, segment: &Segment) -> Option<&Value> {
        match (self, segment) {
            (Value::Map(_), Segment::Key(key)) => self.entry(key),
            (Value::Seq(items), Segment::Index(i)) => items.get(*i),
            _ => None,
        }
    }

    fn step_mut(&mut self, segment: &Segment) -> Option<&mut Value> {
        match (self, segment) {
            (Value::Map(entries), Segment::Key(key)) => {
                entries.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
            }
            (Value::Seq(items), Segment::Index(i)) => items.get_mut(*i),
            _ => None,
        }
    }

    /// The value at `path`, the root at the empty path.
    pub fn get(&self, path: &DocPath) -> Option<&Value> {
        path.segments()
            .iter()
            .try_fold(self, |value, segment| value.step(segment))
    }

    /// The value at `path`, to change.
    pub fn get_mut(&mut self, path: &DocPath) -> Option<&mut Value> {
        path.segments()
            .iter()
            .try_fold(self, |value, segment| value.step_mut(segment))
    }

    /// Whether the two are the same document: numbers by value, mappings
    /// whatever their order, everything else as it is.
    pub fn same(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Seq(a), Value::Seq(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same(y))
            }
            (Value::Map(a), Value::Map(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(k, v)| other.entry(k).is_some_and(|w| v.same(w)))
            }
            (a, b) => match (a.number(), b.number()) {
                (Some(x), Some(y)) => x.same(y),
                _ => a == b,
            },
        }
    }

    fn number(&self) -> Option<Number> {
        match self {
            Value::Int(i) => Some(Number::Int(i128::from(*i))),
            Value::UInt(u) => Some(Number::Int(i128::from(*u))),
            Value::Float(f) => Some(Number::Float(*f)),
            _ => None,
        }
    }

    /// A scalar as the text a comment or a sidecar file holds it as: a
    /// string itself, a number or a bool its digits or word; `None` for
    /// null and collections.
    pub fn text(&self) -> Option<String> {
        match self {
            Value::Bool(b) => Some(b.to_string()),
            Value::Int(i) => Some(i.to_string()),
            Value::UInt(u) => Some(u.to_string()),
            Value::Float(f) => Some(f.to_string()),
            Value::Str(s) => Some(s.clone()),
            Value::Null | Value::Seq(_) | Value::Map(_) => None,
        }
    }
}

/// A number, for [`Value::same`].
#[derive(Clone, Copy)]
enum Number {
    Int(i128),
    Float(f64),
}

impl Number {
    fn same(self, other: Number) -> bool {
        match (self, other) {
            (Number::Int(a), Number::Int(b)) => a == b,
            (Number::Float(a), Number::Float(b)) => a == b || (a.is_nan() && b.is_nan()),
            (Number::Int(i), Number::Float(f)) | (Number::Float(f), Number::Int(i)) => {
                // A whole float, cast: an infinity's fraction is NaN, and one
                // beyond any i128 saturates, past every i64 and u64.
                #[allow(clippy::cast_possible_truncation)]
                let whole = f as i128;
                f.fract() == 0.0 && whole == i
            }
        }
    }
}

/// `object` as a [`Value`].
///
/// # Errors
/// [`FilesError::KeyNotScalar`], [`FilesError::DuplicateKey`], and
/// [`FilesError::Encode`] for the type's own refusal.
pub fn to_value<T: Serialize + ?Sized>(object: &T) -> Result<Value, FilesError> {
    object.serialize(Encoder).map_err(|Fail(e)| e)
}

/// The serializer's error: a [`FilesError`], wrapped so `ser::Error` is not
/// the public error's.
#[derive(Debug)]
struct Fail(FilesError);

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Fail {}

impl ser::Error for Fail {
    fn custom<T: fmt::Display>(msg: T) -> Fail {
        Fail(FilesError::Encode {
            ext_err_txt: msg.to_string(),
        })
    }
}

fn wide<T: TryInto<i64> + TryInto<u64> + fmt::Display + Copy>(v: T) -> Result<Value, Fail> {
    if let Ok(i) = TryInto::<i64>::try_into(v) {
        return Ok(Value::Int(i));
    }
    match TryInto::<u64>::try_into(v) {
        Ok(u) => Ok(Value::UInt(u)),
        Err(_) => Err(ser::Error::custom(format_args!(
            "the integer {v} is beyond 64 bits"
        ))),
    }
}

/// The serializer: every method makes the value it is given.
struct Encoder;

/// A sequence being made.
struct Items {
    items: Vec<Value>,
    /// The variant it is the content of, for a tuple variant.
    variant: Option<&'static str>,
}

/// A mapping being made.
struct Entries {
    entries: Vec<(String, Value)>,
    /// The key whose value comes next ([`ser::SerializeMap`]).
    key: Option<String>,
    /// The variant it is the content of, for a struct variant.
    variant: Option<&'static str>,
}

/// `{variant: content}`, an enum's form for any but a unit variant.
fn variant_of(variant: Option<&'static str>, content: Value) -> Value {
    match variant {
        Some(name) => Value::Map(vec![(name.to_string(), content)]),
        None => content,
    }
}

impl Entries {
    fn new(variant: Option<&'static str>) -> Entries {
        Entries {
            entries: Vec::new(),
            key: None,
            variant,
        }
    }

    fn push(&mut self, key: String, value: Value) -> Result<(), Fail> {
        if self.entries.iter().any(|(k, _)| *k == key) {
            return Err(Fail(FilesError::DuplicateKey { key }));
        }
        self.entries.push((key, value));
        Ok(())
    }

    fn done(self) -> Value {
        variant_of(self.variant, Value::Map(self.entries))
    }
}

impl Serializer for Encoder {
    type Ok = Value;
    type Error = Fail;
    type SerializeSeq = Items;
    type SerializeTuple = Items;
    type SerializeTupleStruct = Items;
    type SerializeTupleVariant = Items;
    type SerializeMap = Entries;
    type SerializeStruct = Entries;
    type SerializeStructVariant = Entries;

    fn serialize_bool(self, v: bool) -> Result<Value, Fail> {
        Ok(Value::Bool(v))
    }
    fn serialize_i8(self, v: i8) -> Result<Value, Fail> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_i16(self, v: i16) -> Result<Value, Fail> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_i32(self, v: i32) -> Result<Value, Fail> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_i64(self, v: i64) -> Result<Value, Fail> {
        Ok(Value::Int(v))
    }
    fn serialize_i128(self, v: i128) -> Result<Value, Fail> {
        wide(v)
    }
    fn serialize_u8(self, v: u8) -> Result<Value, Fail> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_u16(self, v: u16) -> Result<Value, Fail> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_u32(self, v: u32) -> Result<Value, Fail> {
        Ok(Value::Int(v.into()))
    }
    fn serialize_u64(self, v: u64) -> Result<Value, Fail> {
        wide(v)
    }
    fn serialize_u128(self, v: u128) -> Result<Value, Fail> {
        wide(v)
    }
    fn serialize_f32(self, v: f32) -> Result<Value, Fail> {
        // f32's own shortest text, not the f64 it widens to: 0.1, not
        // 0.10000000149011612.
        Ok(Value::Float(
            v.to_string().parse().unwrap_or_else(|_| f64::from(v)),
        ))
    }
    fn serialize_f64(self, v: f64) -> Result<Value, Fail> {
        Ok(Value::Float(v))
    }
    fn serialize_char(self, v: char) -> Result<Value, Fail> {
        Ok(Value::Str(v.to_string()))
    }
    fn serialize_str(self, v: &str) -> Result<Value, Fail> {
        Ok(Value::Str(v.to_string()))
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<Value, Fail> {
        Ok(Value::Seq(
            v.iter().map(|b| Value::Int((*b).into())).collect(),
        ))
    }
    fn serialize_none(self) -> Result<Value, Fail> {
        Ok(Value::Null)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<Value, Fail> {
        value.serialize(Encoder)
    }
    fn serialize_unit(self) -> Result<Value, Fail> {
        Ok(Value::Null)
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<Value, Fail> {
        Ok(Value::Null)
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Result<Value, Fail> {
        Ok(Value::Str(variant.to_string()))
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<Value, Fail> {
        value.serialize(Encoder)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<Value, Fail> {
        Ok(variant_of(Some(variant), value.serialize(Encoder)?))
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Items, Fail> {
        Ok(Items {
            items: Vec::with_capacity(len.unwrap_or(0)),
            variant: None,
        })
    }
    fn serialize_tuple(self, len: usize) -> Result<Items, Fail> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_struct(self, _name: &'static str, len: usize) -> Result<Items, Fail> {
        self.serialize_seq(Some(len))
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Items, Fail> {
        Ok(Items {
            items: Vec::with_capacity(len),
            variant: Some(variant),
        })
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Entries, Fail> {
        Ok(Entries::new(None))
    }
    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Entries, Fail> {
        Ok(Entries::new(None))
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        _len: usize,
    ) -> Result<Entries, Fail> {
        Ok(Entries::new(Some(variant)))
    }
}

impl Items {
    fn push<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Fail> {
        self.items.push(value.serialize(Encoder)?);
        Ok(())
    }

    fn done(self) -> Value {
        variant_of(self.variant, Value::Seq(self.items))
    }
}

impl ser::SerializeSeq for Items {
    type Ok = Value;
    type Error = Fail;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Fail> {
        self.push(value)
    }
    fn end(self) -> Result<Value, Fail> {
        Ok(self.done())
    }
}

impl ser::SerializeTuple for Items {
    type Ok = Value;
    type Error = Fail;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Fail> {
        self.push(value)
    }
    fn end(self) -> Result<Value, Fail> {
        Ok(self.done())
    }
}

impl ser::SerializeTupleStruct for Items {
    type Ok = Value;
    type Error = Fail;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Fail> {
        self.push(value)
    }
    fn end(self) -> Result<Value, Fail> {
        Ok(self.done())
    }
}

impl ser::SerializeTupleVariant for Items {
    type Ok = Value;
    type Error = Fail;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Fail> {
        self.push(value)
    }
    fn end(self) -> Result<Value, Fail> {
        Ok(self.done())
    }
}

/// A mapping key as its text: a string itself, a bool or a number its
/// text.
fn key_text(key: Value) -> Result<String, Fail> {
    match key {
        Value::Str(s) => Ok(s),
        Value::Null | Value::Seq(_) | Value::Map(_) => {
            Err(Fail(FilesError::KeyNotScalar { found: key.kind() }))
        }
        scalar => Ok(scalar.text().unwrap_or_default()),
    }
}

impl ser::SerializeMap for Entries {
    type Ok = Value;
    type Error = Fail;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Fail> {
        self.key = Some(key_text(key.serialize(Encoder)?)?);
        Ok(())
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), Fail> {
        // serde calls serialize_key first, always.
        let key = self.key.take().unwrap_or_default();
        let value = value.serialize(Encoder)?;
        self.push(key, value)
    }
    fn end(self) -> Result<Value, Fail> {
        Ok(self.done())
    }
}

impl ser::SerializeStruct for Entries {
    type Ok = Value;
    type Error = Fail;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Fail> {
        let value = value.serialize(Encoder)?;
        self.push(key.to_string(), value)
    }
    fn end(self) -> Result<Value, Fail> {
        Ok(self.done())
    }
}

impl ser::SerializeStructVariant for Entries {
    type Ok = Value;
    type Error = Fail;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Fail> {
        let value = value.serialize(Encoder)?;
        self.push(key.to_string(), value)
    }
    fn end(self) -> Result<Value, Fail> {
        Ok(self.done())
    }
}

/// A tree writes as itself, through any format's serializer.
impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use ser::{SerializeMap, SerializeSeq};
        match self {
            Value::Null => serializer.serialize_unit(),
            Value::Bool(b) => serializer.serialize_bool(*b),
            Value::Int(i) => serializer.serialize_i64(*i),
            Value::UInt(u) => serializer.serialize_u64(*u),
            Value::Float(f) => serializer.serialize_f64(*f),
            Value::Str(s) => serializer.serialize_str(s),
            Value::Seq(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            Value::Map(entries) => {
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (k, v) in entries {
                    map.serialize_entry(k, v)?;
                }
                map.end()
            }
        }
    }
}

/// A tree reads anything a format's deserializer gives untyped.
impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(Tree)
    }
}

struct Tree;

impl<'de> Visitor<'de> for Tree {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a document's value")
    }
    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
        Ok(Value::Int(v))
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
        Ok(i64::try_from(v).map_or(Value::UInt(v), Value::Int))
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
        Ok(Value::Float(v))
    }
    fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
        Ok(Value::Str(v.to_string()))
    }
    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_none<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        Value::deserialize(d)
    }
    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        Value::deserialize(d)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Value::Seq(items))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut entries: Vec<(String, Value)> = Vec::new();
        while let Some(key) = map.next_key::<Value>()? {
            let key = key_text(key).map_err(de::Error::custom)?;
            let value = map.next_value()?;
            if entries.iter().any(|(have, _)| *have == key) {
                return Err(de::Error::custom(format_args!("the key {key:?} twice")));
            }
            entries.push((key, value));
        }
        Ok(Value::Map(entries))
    }
}

/// A `T` read from `tree`, as any deserializer would give it: a scalar as
/// its kind (a string field takes only a string, never a number's text),
/// `null` as `None`, an enum as its name or a one-key mapping. For a form
/// whose own reader cannot read the type (a YAML stream's documents, read
/// one tree each).
///
/// # Errors
/// [`FilesError::Parse`] in `format`'s name, with serde's words, for a tree
/// that is not a `T`.
pub fn from_value<T: de::DeserializeOwned>(format: &str, tree: Value) -> Result<T, FilesError> {
    T::deserialize(tree).map_err(|e: de::value::Error| FilesError::parse(format, e))
}

impl<'de> de::IntoDeserializer<'de, de::value::Error> for Value {
    type Deserializer = Value;

    fn into_deserializer(self) -> Value {
        self
    }
}

impl<'de> Deserializer<'de> for Value {
    type Error = de::value::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Value::Null => visitor.visit_unit(),
            Value::Bool(b) => visitor.visit_bool(b),
            Value::Int(i) => visitor.visit_i64(i),
            Value::UInt(u) => visitor.visit_u64(u),
            Value::Float(f) => visitor.visit_f64(f),
            Value::Str(s) => visitor.visit_string(s),
            Value::Seq(items) => {
                visitor.visit_seq(de::value::SeqDeserializer::new(items.into_iter()))
            }
            Value::Map(entries) => {
                visitor.visit_map(de::value::MapDeserializer::new(entries.into_iter()))
            }
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        match self {
            Value::Null => visitor.visit_none(),
            some => visitor.visit_some(some),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match self {
            Value::Str(name) => visitor.visit_enum(de::IntoDeserializer::into_deserializer(name)),
            Value::Map(entries) if entries.len() == 1 => {
                visitor.visit_enum(de::value::MapAccessDeserializer::new(
                    de::value::MapDeserializer::new(entries.into_iter()),
                ))
            }
            other => Err(de::Error::invalid_type(
                de::Unexpected::Other(other.kind()),
                &visitor,
            )),
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct seq tuple tuple_struct map struct
        identifier ignored_any
    }
}

#[cfg(test)]
#[path = "value.test.rs"]
mod tests;
