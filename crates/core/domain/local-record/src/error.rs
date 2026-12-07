//! Why a text is not an endpoint URL or a certificate; and this crate's
//! catalog. A record that cannot be read is no error: it reads as none
//! ([`crate::Record::decode`]).

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};

/// Why an endpoint text is not a listener's URL.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EndpointError {
    /// Not `<scheme>://<host>:<port>`.
    Malformed { endpoint: String },
    /// A well-formed scheme other than `http` and `https`.
    Scheme { scheme: String },
    /// An `http://` endpoint: the transport is TLS only, there is no
    /// downgrade.
    Plaintext { endpoint: String },
    /// Port 0: a request to bind, never a place to dial.
    PortZero { endpoint: String },
}

/// Why a value is not a certificate. The value is not echoed: its length is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CertError {
    /// Not base64 of a DER certificate (a DER SEQUENCE).
    Malformed { length: u64 },
}

impl fmt::Display for EndpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for EndpointError {}

impl Diagnostic for EndpointError {
    fn code(&self) -> &str {
        match self {
            EndpointError::Malformed { .. } => coded_diagnostic::code!("endpoint-malformed"),
            EndpointError::Scheme { .. } => coded_diagnostic::code!("endpoint-scheme"),
            EndpointError::Plaintext { .. } => coded_diagnostic::code!("endpoint-plaintext"),
            EndpointError::PortZero { .. } => coded_diagnostic::code!("endpoint-port-zero"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            EndpointError::Malformed { endpoint }
            | EndpointError::Plaintext { endpoint }
            | EndpointError::PortZero { endpoint } => vec![("endpoint", endpoint.as_str().into())],
            EndpointError::Scheme { scheme } => vec![("scheme", scheme.as_str().into())],
        }
    }
}

impl fmt::Display for CertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for CertError {}

impl Diagnostic for CertError {
    fn code(&self) -> &str {
        coded_diagnostic::code!("cert-malformed")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let CertError::Malformed { length } = self;
        vec![("length", (*length).into())]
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
        Box::new(EndpointError::Malformed {
            endpoint: "127.0.0.1".to_string(),
        }),
        Box::new(EndpointError::Scheme {
            scheme: "ftp".to_string(),
        }),
        Box::new(EndpointError::Plaintext {
            endpoint: "http://127.0.0.1:9".to_string(),
        }),
        Box::new(EndpointError::PortZero {
            endpoint: "https://127.0.0.1:0".to_string(),
        }),
        Box::new(CertError::Malformed { length: 3 }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
