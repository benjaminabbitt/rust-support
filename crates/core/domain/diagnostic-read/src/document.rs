//! The document a command prints under a structured format, read: its
//! value, and the notes and the error as the lines they are.

use serde::Deserialize;
use serde_json::Value;

use crate::Read;

/// A document of the envelope's version, as written.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub(crate) struct Wire {
    pub(crate) source: String,
    #[serde(rename = "type")]
    pub(crate) type_name: Option<String>,
    #[serde(default)]
    pub(crate) value: Value,
    pub(crate) notes: Vec<Value>,
    #[serde(default)]
    pub(crate) error: Option<Value>,
}

/// What one invocation said: the program, the schema name of its value
/// (`None` when the command could not answer), the value as JSON (`null` when
/// it could not answer; an answer that also failed carries both its value and
/// its error), and each note and the error read as a diagnostic line is.
#[derive(Debug, PartialEq)]
pub struct Document {
    pub source: String,
    pub type_name: Option<String>,
    pub value: Value,
    pub notes: Vec<Read>,
    pub error: Option<Read>,
}

#[cfg(test)]
#[path = "document.test.rs"]
mod tests;
