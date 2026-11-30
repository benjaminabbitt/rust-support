//! A command line the parser refused, and what it answered instead.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};
use exit_code::Exit;

use crate::ExitClass;

/// A usage error, as a diagnostic: the parser's complaint, and its hint
/// (the usage and what to try next) as its fix, the `cli-support-usage-fix`
/// message. Both messages are in this crate's catalog
/// ([`EN_US`](crate::EN_US)).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Usage {
    message: String,
    hint: String,
    exit: Exit,
}

impl Usage {
    /// A usage error: `message` is what is wrong, as the parser words it
    /// (without its `error:` prefix); `hint` the parser's usage and
    /// suggestion, empty when it gave none; `exit` how the command ends
    /// ([`usage_exit`](crate::usage_exit)).
    pub fn new(message: impl Into<String>, hint: impl Into<String>, exit: Exit) -> Usage {
        Usage {
            message: message.into(),
            hint: hint.into(),
            exit,
        }
    }

    /// What is wrong.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The usage and hint; empty when the parser gave none.
    pub fn hint(&self) -> &str {
        &self.hint
    }

    /// How the command ends.
    pub fn exit(&self) -> Exit {
        self.exit
    }
}

/// What the parser's error amounts to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Parsed {
    /// A request for help or the version: its text, for standard output,
    /// and the command ends well ([`Exit::OK`]).
    Answer(String),
    /// A line that cannot be run.
    Usage(Usage),
}

/// Read the parser's `error`: help and version are [`Parsed::Answer`]s, and
/// anything else is a [`Parsed::Usage`] whose message is the first
/// paragraph of the parser's words and whose hint is the rest.
pub fn parse_failure(error: &clap::Error) -> Parsed {
    let text = error.to_string();
    if !error.use_stderr() {
        return Parsed::Answer(text);
    }
    let body = text.strip_prefix("error: ").unwrap_or(&text);
    let (message, hint) = body.split_once("\n\n").unwrap_or((body, ""));
    Parsed::Usage(Usage::new(
        message.trim(),
        hint.trim(),
        crate::usage_exit(error),
    ))
}

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for Usage {}

impl Diagnostic for Usage {
    fn code(&self) -> &str {
        code!("usage")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("ext_err_txt", self.message.as_str().into()),
            ("hint", self.hint.as_str().into()),
        ]
    }
}

impl ExitClass for Usage {
    fn exit(&self) -> Exit {
        self.exit
    }
}

#[cfg(test)]
#[path = "usage.test.rs"]
mod tests;
