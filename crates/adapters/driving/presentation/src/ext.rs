//! What a line's `ext` holds: the keys this crate owns, and an
//! application's own under its name.

use coded_diagnostic::Severity;
use occurrence::Trace;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use crate::args::Args;
use crate::ExtensionRefused;

/// The keys of `ext` this crate owns, which no application's
/// [`Extension`] may take.
pub const RESERVED: [&str; 7] = ["tidemark", "args", "exit", "url", "rustc", "bug", "trace"];

/// An application's part of a line's `ext`: written under its [`KEY`]
/// (the application's name) as an object that begins with its own
/// `tidemark` ([`TIDEMARK`]), so the application evolves what it adds
/// without bumping the line's version. Its other fields follow in
/// alphabetical order.
///
/// [`KEY`]: Extension::KEY
/// [`TIDEMARK`]: Extension::TIDEMARK
pub trait Extension: Serialize {
    /// The key under `ext`: the application's name, not one of
    /// [`RESERVED`].
    const KEY: &'static str;
    /// The version of this extension's own shape.
    const TIDEMARK: u32;
}

/// A line's `ext`: its own `tidemark`, then `args`, `exit`, `url`, `rustc`,
/// `bug` and `trace` (each left out when absent but `args`), then each
/// application's extension in the order added.
#[derive(Clone, Debug, Default)]
pub struct Ext {
    pub(crate) args: Args,
    exit: Option<u8>,
    url: Option<String>,
    rustc: Option<Rustc>,
    bug: Option<Bug>,
    trace: Option<TraceContext>,
    applications: Vec<Application>,
}

/// An application's extension as it is written: its key, its own
/// tidemark and its fields in alphabetical order.
#[derive(Clone, Debug)]
struct Application {
    key: String,
    tidemark: u32,
    fields: Vec<(String, serde_json::Value)>,
}

impl Ext {
    /// The version of `ext`'s own shape.
    pub const TIDEMARK: u32 = 1;

    /// An `ext` holding `args`.
    pub(crate) fn of(args: Args) -> Ext {
        Ext {
            args,
            ..Ext::default()
        }
    }

    /// The report of a defect, if the line has one.
    pub(crate) fn bug(&self) -> Option<&Bug> {
        self.bug.as_ref()
    }

    /// This `ext` with the exit status the command ends with.
    pub fn with_exit(self, exit: u8) -> Ext {
        Ext {
            exit: Some(exit),
            ..self
        }
    }

    /// This `ext` with where the diagnostic is documented.
    pub fn with_url(self, url: impl Into<String>) -> Ext {
        Ext {
            url: Some(url.into()),
            ..self
        }
    }

    /// This `ext` with what rustc says of a diagnostic that points into
    /// source.
    pub fn with_rustc(self, rustc: Rustc) -> Ext {
        Ext {
            rustc: Some(rustc),
            ..self
        }
    }

    /// This `ext` with the report of a defect in the program.
    pub fn with_bug(self, bug: Bug) -> Ext {
        Ext {
            bug: Some(bug),
            ..self
        }
    }

    /// This `ext` with the trace context of the occurrence.
    pub fn with_trace(self, trace: &Trace) -> Ext {
        Ext {
            trace: Some(TraceContext {
                trace_id: trace.trace_id().to_string(),
                span_id: trace.span_id().to_string(),
                parent_id: trace.parent_id().map(|parent| parent.to_string()),
                trace_flags: trace.flags().to_string(),
            }),
            ..self
        }
    }

    /// This `ext` with an application's extension; refused when its key is
    /// [reserved](RESERVED) or it does not serialize as an object. An
    /// extension of a key already added replaces it, where it was.
    pub fn with_extension<E: Extension>(mut self, extension: &E) -> Result<Ext, ExtensionRefused> {
        let key = E::KEY.to_string();
        if RESERVED.contains(&E::KEY) {
            return Err(ExtensionRefused::Reserved { key });
        }
        let Ok(serde_json::Value::Object(object)) = serde_json::to_value(extension) else {
            return Err(ExtensionRefused::NotAnObject { key });
        };
        let mut fields: Vec<(String, serde_json::Value)> = object
            .into_iter()
            .filter(|(name, _)| name != "tidemark")
            .collect();
        fields.sort_by(|a, b| a.0.cmp(&b.0));
        let added = Application {
            key,
            tidemark: E::TIDEMARK,
            fields,
        };
        match self.applications.iter_mut().find(|a| a.key == added.key) {
            Some(held) => *held = added,
            None => self.applications.push(added),
        }
        Ok(self)
    }
}

impl Serialize for Ext {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.write(serializer, None)
    }
}

/// An `ext` written for a line of `level`: `ext.rustc` then says the rustc
/// level that severity maps back to.
pub(crate) struct ExtAt<'a>(pub(crate) &'a Ext, pub(crate) Severity);

impl Serialize for ExtAt<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.write(serializer, Some(self.1))
    }
}

/// The rustc level a severity maps back to: rustc has no trace or debug and
/// an internal compiler error is its word for a defect.
fn rustc_level(level: Severity) -> &'static str {
    match level {
        Severity::Warn => "warning",
        Severity::Fatal => "error: internal compiler error",
        Severity::Error => "error",
        _ => "note",
    }
}

impl Ext {
    fn write<S: Serializer>(
        &self,
        serializer: S,
        level: Option<Severity>,
    ) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("tidemark", &Ext::TIDEMARK)?;
        map.serialize_entry("args", &self.args)?;
        if let Some(exit) = &self.exit {
            map.serialize_entry("exit", exit)?;
        }
        if let Some(url) = &self.url {
            map.serialize_entry("url", url)?;
        }
        if let Some(rustc) = &self.rustc {
            map.serialize_entry("rustc", &RustcAt(rustc, level))?;
        }
        if let Some(bug) = &self.bug {
            map.serialize_entry("bug", bug)?;
        }
        if let Some(trace) = &self.trace {
            map.serialize_entry("trace", trace)?;
        }
        for application in &self.applications {
            map.serialize_entry(&application.key, application)?;
        }
        map.end()
    }
}

impl Serialize for Application {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("tidemark", &self.tidemark)?;
        for (name, value) in &self.fields {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

/// What rustc says of a diagnostic, under `ext.rustc`: rustc's own
/// `$message_type` and `code.explanation`, and the spans, which are
/// compiler-shaped and so live nowhere else in a line.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Rustc {
    /// What `rustc --explain` says of the code, when the code is rustc's.
    pub code_explanation: Option<String>,
    /// Where in source the diagnostic points.
    pub spans: Vec<Span>,
}

/// A place in source, in rustc's span shape. Its compiler-only fields
/// (`expansion`, `suggested_replacement`, `suggestion_applicability`) are
/// always `null`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Span {
    pub file_name: String,
    pub byte_start: u32,
    pub byte_end: u32,
    /// Lines and columns count from 1.
    pub line_start: u32,
    pub line_end: u32,
    pub column_start: u32,
    pub column_end: u32,
    pub is_primary: bool,
    /// The source lines the span covers.
    pub text: Vec<SpanText>,
    pub label: Option<String>,
}

impl Serialize for Rustc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        RustcAt(self, None).serialize(serializer)
    }
}

/// `rustc`, with the rustc `level` of `level` where the line's is known.
struct RustcAt<'a>(&'a Rustc, Option<Severity>);

impl Serialize for RustcAt<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Rustc {
            code_explanation,
            spans,
        } = self.0;
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("message_type", "diagnostic")?;
        if let Some(level) = self.1 {
            map.serialize_entry("level", rustc_level(level))?;
        }
        map.serialize_entry("code_explanation", code_explanation)?;
        map.serialize_entry("spans", spans)?;
        map.end()
    }
}

/// A span as rustc writes it, its compiler-only fields `null`.
#[derive(Serialize)]
struct SpanWire<'a> {
    file_name: &'a str,
    byte_start: u32,
    byte_end: u32,
    line_start: u32,
    line_end: u32,
    column_start: u32,
    column_end: u32,
    is_primary: bool,
    text: &'a [SpanText],
    label: Option<&'a str>,
    suggested_replacement: Option<()>,
    suggestion_applicability: Option<()>,
    expansion: Option<()>,
}

impl Serialize for Span {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SpanWire {
            file_name: &self.file_name,
            byte_start: self.byte_start,
            byte_end: self.byte_end,
            line_start: self.line_start,
            line_end: self.line_end,
            column_start: self.column_start,
            column_end: self.column_end,
            is_primary: self.is_primary,
            text: &self.text,
            label: self.label.as_deref(),
            suggested_replacement: None,
            suggestion_applicability: None,
            expansion: None,
        }
        .serialize(serializer)
    }
}

/// One source line of a span, and which of its columns the span covers.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct SpanText {
    pub text: String,
    pub highlight_start: u32,
    pub highlight_end: u32,
}

/// What a bug report needs: written under `ext.bug` for a diagnostic whose
/// level is `bug`.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
pub struct Bug {
    /// The program's version.
    pub version: String,
    /// What it was built from: a commit, a profile.
    pub build: String,
    pub os: String,
    pub arch: String,
    /// The compiler that built it.
    pub toolchain: String,
    /// Where it happened; empty when none was captured.
    pub backtrace: String,
}

/// The W3C trace context of an occurrence, as `ext.trace` writes it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct TraceContext {
    pub trace_id: String,
    pub span_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub trace_flags: String,
}

#[cfg(test)]
#[path = "ext.test.rs"]
mod tests;
