//! Why a server could not be started or stopped; and this crate's catalog.
//! None of it holds a key or a bearer.

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ServeError {
    /// The address is not a loopback address (an unspecified one, `0.0.0.0`
    /// or `[::]`, included). Nothing was bound.
    NotLoopback { addr: String },
    /// The certificate or the key is not usable. Nothing was bound.
    Tls { ext_err_txt: String },
    /// The address could not be bound (taken, or not an address of this
    /// machine).
    Bind { addr: String, ext_err_txt: String },
    /// The server ended in error, or could not be stopped.
    Stop { addr: String, ext_err_txt: String },
}

impl fmt::Display for ServeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for ServeError {}

impl Diagnostic for ServeError {
    fn code(&self) -> &str {
        match self {
            ServeError::NotLoopback { .. } => coded_diagnostic::code!("not-loopback"),
            ServeError::Tls { .. } => coded_diagnostic::code!("tls"),
            ServeError::Bind { .. } => coded_diagnostic::code!("bind"),
            ServeError::Stop { .. } => coded_diagnostic::code!("stop"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            ServeError::NotLoopback { addr } => vec![("addr", addr.as_str().into())],
            ServeError::Tls { ext_err_txt } => vec![("ext_err_txt", ext_err_txt.as_str().into())],
            ServeError::Bind { addr, ext_err_txt } | ServeError::Stop { addr, ext_err_txt } => {
                vec![
                    ("addr", addr.as_str().into()),
                    ("ext_err_txt", ext_err_txt.as_str().into()),
                ]
            }
        }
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
        Box::new(ServeError::NotLoopback {
            addr: "0.0.0.0:0".to_string(),
        }),
        Box::new(ServeError::Tls {
            ext_err_txt: "no certificate in the PEM".to_string(),
        }),
        Box::new(ServeError::Bind {
            addr: "127.0.0.1:4242".to_string(),
            ext_err_txt: "Address already in use (os error 98)".to_string(),
        }),
        Box::new(ServeError::Stop {
            addr: "127.0.0.1:4242".to_string(),
            ext_err_txt: "the server ended in error".to_string(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
