//! A diagnostic as read: the current line's fields, whichever version of the
//! line it was read from.

use std::collections::BTreeMap;

use coded_diagnostic::Severity;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};
use tidemark::Version;

use crate::extension::{read_extension, ExtRead};
use crate::Versions;

/// A diagnostic, in the shape of the current line (`tidemark` 1). A line of
/// an older version is migrated to it, with what that version did not say
/// left empty.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Diag {
    /// The program that said it; `None` of a line that did not name one.
    #[serde(default)]
    pub source: Option<String>,
    pub message: String,
    pub code: String,
    #[serde(rename = "severity_text", deserialize_with = "level")]
    pub level: Severity,
    /// Tags in tagma's spelling.
    #[serde(default)]
    pub tags: Vec<String>,
    /// This occurrence of the diagnostic.
    #[serde(default)]
    pub id: Option<String>,
    /// The same problem across runs.
    #[serde(default)]
    pub fingerprint: Option<String>,
    /// What goes with it: related diagnostics, the fix as an `INFO` child, refusals.
    #[serde(default)]
    pub children: Vec<DiagChild>,
    /// The text form the line carried, without colour.
    #[serde(default)]
    pub rendered: Option<String>,
    #[serde(default)]
    pub ext: Box<DiagExt>,
    /// The version of the line this was read from: 1 is the current line,
    /// 0 the shapes written before it, which were migrated.
    #[serde(skip)]
    pub from: Version,
}

/// A diagnostic that goes with another.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct DiagChild {
    pub message: String,
    /// `None` of a fix.
    #[serde(default)]
    pub code: Option<String>,
    #[serde(rename = "severity_text", deserialize_with = "level")]
    pub level: Severity,
    #[serde(default)]
    pub children: Vec<DiagChild>,
    #[serde(default)]
    pub rendered: Option<String>,
}

/// A line's `ext`: what rust-support's tools put there, each as written, and
/// every application's extension raw under its key.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct DiagExt {
    /// The version of `ext`'s own shape; `None` of a shape that had none.
    #[serde(default)]
    pub tidemark: Option<u64>,
    /// The diagnostic's args, a nested cause an envelope.
    #[serde(default)]
    pub args: Map<String, Value>,
    #[serde(default)]
    pub exit: Option<u8>,
    #[serde(default)]
    pub url: Option<String>,
    /// What rustc says: `message_type`, `code_explanation`, `spans`.
    #[serde(default)]
    pub rustc: Option<Value>,
    /// A defect's report.
    #[serde(default)]
    pub bug: Option<Value>,
    /// The W3C trace context of the occurrence.
    #[serde(default)]
    pub trace: Option<Value>,
    /// Every other key: the applications' extensions, as written.
    #[serde(flatten)]
    pub applications: BTreeMap<String, Value>,
}

impl Diag {
    /// The extension `key` (an application's name) says, read through that
    /// application's own `versions`: [`ExtRead::Current`] when it reads,
    /// [`ExtRead::Raw`] (the value kept, and why it was not read) when it is
    /// newer or older than the registry reads or does not decode, and
    /// [`ExtRead::Absent`] when the line has none under `key`.
    pub fn extension<E: std::any::Any>(&self, key: &str, versions: &Versions<E>) -> ExtRead<E> {
        read_extension(&self.ext, key, versions)
    }
}

/// A `severity_text` of the current line.
fn level<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Severity, D::Error> {
    let word = String::deserialize(deserializer)?;
    Severity::parse(&word).ok_or_else(|| serde::de::Error::custom(format!("severity_text {word}")))
}

#[cfg(test)]
#[path = "diag.test.rs"]
mod tests;
