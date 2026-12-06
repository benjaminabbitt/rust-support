//! The shapes the tools wrote before the line, and the step that makes a
//! [`Diag`] of them.

use coded_diagnostic::Severity;
use serde::Deserialize;
use serde_json::{Map, Value};
use tidemark::MigrateError;

use crate::{Diag, DiagChild, DiagExt};

/// What a tool said before the line, by its shape.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(untagged)]
pub enum V0 {
    /// `{prog, code, warning, remedy?}`: a notice.
    Notice(Notice),
    /// `{code, args, message, fix?, refusals?}`: an envelope, which is also
    /// what a failure is.
    Envelope(Envelope),
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Notice {
    pub prog: String,
    pub code: String,
    pub warning: String,
    #[serde(default)]
    pub remedy: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Envelope {
    pub code: String,
    #[serde(default)]
    pub args: Map<String, Value>,
    pub message: String,
    #[serde(default)]
    pub fix: Option<String>,
    #[serde(default)]
    pub refusals: Vec<Envelope>,
}

/// The step from the shapes before the line to the line: a notice is a
/// warning said by its program; an envelope names no level and is an error
/// (so a notice sent as an envelope is read as one: a known loss); a fix
/// or a remedy is an `INFO` child without a code, and a refusal an error
/// child under it, with its own fix.
impl TryFrom<V0> for Diag {
    type Error = MigrateError;

    fn try_from(old: V0) -> Result<Diag, MigrateError> {
        Ok(match old {
            V0::Notice(notice) => from_notice(notice),
            V0::Envelope(envelope) => from_envelope(envelope),
        })
    }
}

fn from_notice(notice: Notice) -> Diag {
    Diag {
        source: Some(notice.prog),
        message: notice.warning,
        code: notice.code,
        level: Severity::Warn,
        children: children_of(notice.remedy, Vec::new()),
        ..bare()
    }
}

fn from_envelope(envelope: Envelope) -> Diag {
    Diag {
        message: envelope.message,
        code: envelope.code,
        level: Severity::Error,
        children: children_of(envelope.fix, envelope.refusals),
        ext: Box::new(DiagExt {
            args: envelope.args,
            ..DiagExt::default()
        }),
        ..bare()
    }
}

/// A diagnostic that says nothing yet, at version 0.
fn bare() -> Diag {
    Diag {
        source: None,
        message: String::new(),
        code: String::new(),
        level: Severity::Error,
        tags: Vec::new(),
        id: None,
        fingerprint: None,
        children: Vec::new(),
        rendered: None,
        ext: Box::default(),
        from: 0,
    }
}

/// The fix as an `INFO` child, then each refusal as an error.
fn children_of(fix: Option<String>, refusals: Vec<Envelope>) -> Vec<DiagChild> {
    let help = fix.filter(|fix| !fix.is_empty()).map(|message| DiagChild {
        message,
        code: None,
        level: Severity::Info,
        children: Vec::new(),
        rendered: None,
    });
    help.into_iter()
        .chain(refusals.into_iter().map(refusal))
        .collect()
}

fn refusal(envelope: Envelope) -> DiagChild {
    DiagChild {
        message: envelope.message,
        code: Some(envelope.code),
        level: Severity::Error,
        children: children_of(envelope.fix, envelope.refusals),
        rendered: None,
    }
}

#[cfg(test)]
#[path = "v0.test.rs"]
mod tests;
