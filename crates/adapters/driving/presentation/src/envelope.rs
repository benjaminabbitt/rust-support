//! The one document a command prints under a structured format.

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::line::Line;

/// A value that says what it is: the name of its schema, written as the
/// envelope's `type`. A message of a protobuf schema answers its full name
/// (`acme.v2.Trust`); a plain struct a declared, versioned one
/// (`acme.cli.v1.CleanReport`).
pub trait Typed {
    const TYPE: &'static str;
}

/// The value a command that could not answer has not got.
pub enum NoValue {}

impl Serialize for NoValue {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        match *self {}
    }
}

/// Everything one invocation says, as one document, its fields in this
/// order: `tidemark` ([`Envelope::TIDEMARK`], the version of this shape),
/// `source` (the program), `type` (the value's [`Typed::TYPE`], `null` when
/// there is no value), `value` (`null` only when the command could not
/// produce an answer at all), `notes` (a [`Line`] each, always present,
/// `[]` when there are none) and `error` (`null`, or the [`Line`] the
/// command ends with, its fix and refusals its children).
///
/// `value` and `error` are independent. A command that produced its full
/// report and ends non-zero because the report holds problems (a `check`)
/// says both, in this one document ([`Envelope::answer_failed`]); it does
/// not print a second document or demote its error to a note.
///
/// A preview is an answer with a note: an `INFO` line coded
/// `<program>-previewed` with the arg `apply_command`. The code belongs to
/// the program's own catalog, so none is spelled here.
pub struct Envelope<'a, T> {
    source: &'a str,
    type_name: Option<&'static str>,
    value: Option<&'a T>,
    notes: &'a [Line],
    error: Option<&'a Line>,
}

impl<T> Envelope<'_, T> {
    /// The version of the envelope's own shape, written as `tidemark`.
    pub const TIDEMARK: tidemark::Version = 1;
}

impl<'a, T: Typed> Envelope<'a, T> {
    /// An answer: `value`, with the `notes` said on the way.
    pub fn answer(source: &'a str, value: &'a T, notes: &'a [Line]) -> Envelope<'a, T> {
        Envelope {
            source,
            type_name: Some(T::TYPE),
            value: Some(value),
            notes,
            error: None,
        }
    }
}

impl<'a, T: Typed> Envelope<'a, T> {
    /// An answer that is also a failure: `value`, the report the command
    /// produced, and `error`, the line summarising why it ends non-zero.
    pub fn answer_failed(
        source: &'a str,
        value: &'a T,
        notes: &'a [Line],
        error: &'a Line,
    ) -> Envelope<'a, T> {
        Envelope {
            source,
            type_name: Some(T::TYPE),
            value: Some(value),
            notes,
            error: Some(error),
        }
    }
}

impl<'a> Envelope<'a, NoValue> {
    /// A failure that produced no answer: no value and no type, the `notes` said on the way and
    /// `error`, the line the command ends with.
    pub fn failure(source: &'a str, notes: &'a [Line], error: &'a Line) -> Envelope<'a, NoValue> {
        Envelope {
            source,
            type_name: None,
            value: None,
            notes,
            error: Some(error),
        }
    }
}

impl<T: Serialize> Serialize for Envelope<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(6))?;
        map.serialize_entry("tidemark", &Envelope::<T>::TIDEMARK)?;
        map.serialize_entry("source", self.source)?;
        map.serialize_entry("type", &self.type_name)?;
        map.serialize_entry("value", &self.value)?;
        map.serialize_entry("notes", self.notes)?;
        map.serialize_entry("error", &self.error)?;
        map.end()
    }
}

#[cfg(test)]
#[path = "envelope.test.rs"]
mod tests;
