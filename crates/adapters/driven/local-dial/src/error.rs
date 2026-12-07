//! Why a channel could not be made; and this crate's catalog. None of it
//! holds a bearer.

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};
use local_record::EndpointError;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DialError {
    /// The endpoint is not an `https://<host>:<port>` URL (a plaintext one
    /// included: there is no downgrade). Nothing was dialed.
    Endpoint { cause: EndpointError },
    /// The certificate cannot be a trust root.
    Tls { ext_err_txt: String },
    /// The connection or its TLS handshake failed or timed out: nobody
    /// serves at the endpoint, or what serves there does not present the
    /// pinned certificate for the host dialed.
    Connect { endpoint: String, kind: ConnectKind },
}

/// Why a connection failed, as far as the transport says: a bounded set,
/// never the transport's own text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConnectKind {
    /// Nothing accepts connections at the endpoint.
    Refused,
    /// The connection was closed before the handshake finished.
    Closed,
    /// The operating system gave up on the connection.
    TimedOut,
    /// The handshake was refused: what serves there did not present the
    /// pinned certificate for the host dialed.
    Rejected,
    /// The connection or its handshake did not complete, and the transport
    /// does not say how (a handshake that outran its timeout is this).
    Unfinished,
}

impl ConnectKind {
    /// The word the diagnostic's `kind` argument holds.
    pub fn word(self) -> &'static str {
        match self {
            ConnectKind::Refused => "refused",
            ConnectKind::Closed => "closed",
            ConnectKind::TimedOut => "timed-out",
            ConnectKind::Rejected => "rejected",
            ConnectKind::Unfinished => "unfinished",
        }
    }
}

impl fmt::Display for DialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for DialError {}

impl Diagnostic for DialError {
    fn code(&self) -> &str {
        match self {
            DialError::Endpoint { .. } => coded_diagnostic::code!("endpoint"),
            DialError::Tls { .. } => coded_diagnostic::code!("tls"),
            DialError::Connect { .. } => coded_diagnostic::code!("connect"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            DialError::Endpoint { cause } => vec![("cause", cause.to_string().into())],
            DialError::Tls { ext_err_txt } => vec![("ext_err_txt", ext_err_txt.as_str().into())],
            DialError::Connect { endpoint, kind } => vec![
                ("endpoint", endpoint.as_str().into()),
                ("kind", kind.word().into()),
            ],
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
        Box::new(DialError::Endpoint {
            cause: EndpointError::Plaintext {
                endpoint: "http://127.0.0.1:9".to_string(),
            },
        }),
        Box::new(DialError::Tls {
            ext_err_txt: "no certificate in the PEM".to_string(),
        }),
        Box::new(DialError::Connect {
            endpoint: "https://127.0.0.1:9".to_string(),
            kind: ConnectKind::Refused,
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
