//! Why a graph is not built, or a node not read: one code each, the data in
//! its args.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// What the builder refuses, and what a read refuses.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LayersError {
    /// A stack path names `#named`, and no registered overlay (nor the
    /// built-in `#used`) has that name.
    UnregisteredOverlay { overlay: String, named: String },
    /// Two registrations of the same overlay.
    DuplicateOverlay { overlay: String },
    /// An overlay placed at a path with a segment other than a key or the
    /// one-segment `*`: an index, or a virtual segment.
    BadAt {
        overlay: String,
        at: String,
        segment: String,
    },
    /// Text that is not a path: doc-path's grammar refuses it. `cause` is
    /// doc-path's code for why, `at` the byte it refuses at.
    BadPath {
        path: String,
        at: usize,
        cause: String,
    },
    /// A `#` with no name after it: `a.#`, `#.b`.
    EmptyVirtual { path: String, at: usize },
    /// A node that does not decode as the type asked for.
    DecodeFailed { path: String, reason: String },
}

impl fmt::Display for LayersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for LayersError {}

impl Diagnostic for LayersError {
    fn code(&self) -> &str {
        match self {
            Self::UnregisteredOverlay { .. } => code!("unregistered-overlay"),
            Self::DuplicateOverlay { .. } => code!("duplicate-overlay"),
            Self::BadAt { .. } => code!("bad-at"),
            Self::DecodeFailed { .. } => code!("decode-failed"),
            Self::BadPath { .. } => code!("bad-path"),
            Self::EmptyVirtual { .. } => code!("empty-virtual"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Self::UnregisteredOverlay { overlay, named } => {
                vec![
                    ("overlay", overlay.as_str().into()),
                    ("named", named.as_str().into()),
                ]
            }
            Self::DuplicateOverlay { overlay } => vec![("overlay", overlay.as_str().into())],
            Self::BadAt {
                overlay,
                at,
                segment,
            } => vec![
                ("overlay", overlay.as_str().into()),
                ("at", at.as_str().into()),
                ("segment", segment.as_str().into()),
            ],
            Self::BadPath { path, at, cause } => vec![
                ("path", path.as_str().into()),
                ("at", Arg::from(*at)),
                ("cause", cause.as_str().into()),
            ],
            Self::EmptyVirtual { path, at } => {
                vec![("path", path.as_str().into()), ("at", Arg::from(*at))]
            }
            Self::DecodeFailed { path, reason } => vec![
                ("path", path.as_str().into()),
                ("reason", reason.as_str().into()),
            ],
        }
    }
}

/// This crate's en-US messages, its name first.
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

/// One value of every error, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    vec![
        Box::new(LayersError::UnregisteredOverlay {
            overlay: "env".into(),
            named: "engine".into(),
        }),
        Box::new(LayersError::DuplicateOverlay {
            overlay: "env".into(),
        }),
        Box::new(LayersError::BadAt {
            overlay: "env".into(),
            at: "agents[0]".into(),
            segment: "[0]".into(),
        }),
        Box::new(LayersError::BadPath {
            path: "a..b".into(),
            at: 2,
            cause: "doc-path-empty-key".into(),
        }),
        Box::new(LayersError::EmptyVirtual {
            path: "a.#".into(),
            at: 2,
        }),
        Box::new(LayersError::DecodeFailed {
            path: "agents.batch".into(),
            reason: "missing field".into(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
