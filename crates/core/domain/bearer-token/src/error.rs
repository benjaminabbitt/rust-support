//! Why a text is not a bearer token or an authorization value; and this
//! crate's catalog. Neither error carries the text it was given: it may be
//! the secret.

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BearerError {
    /// A text that is not 64 lowercase hexadecimal digits. Its length only.
    MalformedToken { length: u64 },
    /// A value that is not `Bearer <token>`. Its length only.
    MalformedAuthorization { length: u64 },
}

impl fmt::Display for BearerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for BearerError {}

impl Diagnostic for BearerError {
    fn code(&self) -> &str {
        match self {
            BearerError::MalformedToken { .. } => coded_diagnostic::code!("malformed-token"),
            BearerError::MalformedAuthorization { .. } => {
                coded_diagnostic::code!("malformed-authorization")
            }
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let (BearerError::MalformedToken { length }
        | BearerError::MalformedAuthorization { length }) = self;
        vec![("length", Arg::from(*length))]
    }
}

/// This crate's en-US messages, its name first: what an edge's catalog
/// embeds to render its diagnostics. The text of `locales/en-US/messages.ftl`,
/// its ids under the crate's package name (`coded_diagnostic::build`).
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// Where this crate's codes are documented: its page, an anchor to each.
pub const DOCS: (&str, coded_diagnostic::Docs) = (
    env!("CARGO_PKG_NAME"),
    coded_diagnostic::Docs::anchored(concat!(
        "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/",
        env!("CARGO_PKG_NAME"),
        ".md"
    )),
);

/// One value of every error this crate defines, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    vec![
        Box::new(BearerError::MalformedToken { length: 63 }),
        Box::new(BearerError::MalformedAuthorization { length: 5 }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
