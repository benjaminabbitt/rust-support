//! A line this reader's version does not read in full, as far as it can be
//! read: rustc's own fields.

use coded_diagnostic::Severity;
use serde_json::Value;

/// A line newer than the reader (or not shaped as its version is), kept
/// whole and with the view every version of the line shares.
#[derive(Clone, PartialEq, Debug)]
pub struct Degraded {
    /// The line's `tidemark`; `None` of one that has none (rustc's own
    /// diagnostics have the view's fields and no `tidemark`).
    pub tidemark: Option<u64>,
    pub view: View,
    /// The line as it was written.
    pub raw: Value,
}

/// What a line of any version says, as rustc's diagnostics do: `message`,
/// `code`, `severity_text`, `children` and `rendered`, and the program that said it.
#[derive(Clone, PartialEq, Debug)]
pub struct View {
    pub source: Option<String>,
    pub message: String,
    /// The code, from a string or from a rustc-style `{"code": ...}`.
    pub code: Option<String>,
    /// `None` of a level word this reader does not know.
    pub level: Option<Severity>,
    pub children: Vec<View>,
    pub rendered: Option<String>,
}

impl View {
    /// The view of `value`, which must be an object with a string
    /// `message`; fields of other shapes are left out.
    pub(crate) fn of(value: &Value) -> Option<View> {
        let object = value.as_object()?;
        let message = object.get("message")?.as_str()?.to_string();
        let text = |key: &str| object.get(key)?.as_str().map(str::to_string);
        Some(View {
            source: text("source"),
            message,
            code: object.get("code").and_then(code_of),
            level: text("severity_text").and_then(|word| Severity::parse(&word)),
            children: object
                .get("children")
                .and_then(Value::as_array)
                .map(|children| children.iter().filter_map(View::of).collect())
                .unwrap_or_default(),
            rendered: text("rendered"),
        })
    }
}

/// A code: a string, or rustc's `{"code": ..., "explanation": ...}`.
fn code_of(code: &Value) -> Option<String> {
    match code {
        Value::String(code) => Some(code.clone()),
        Value::Object(object) => object.get("code")?.as_str().map(str::to_string),
        _ => None,
    }
}

#[cfg(test)]
#[path = "degraded.test.rs"]
mod tests;
