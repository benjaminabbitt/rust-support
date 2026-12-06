//! Why a graph is not built, or a node not read: one code each, the data in
//! its args.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// What the builder refuses, and what a read refuses.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PlyError {
    /// A stack path names `#named`, and no registered overlay (nor the
    /// built-in `#used`) has that name.
    UnregisteredOverlay { overlay: String, named: String },
    /// A stack path names `#named`, an overlay registered after the stack's
    /// own, or the stack's own: overlays are computed in the order they are
    /// registered, so a stack reads only those before it.
    OverlayRegisteredLater { overlay: String, named: String },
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
    /// A node that does not decode as the type asked for, at a LEAF:
    /// `path` is the leaf's, from the root as reached (virtual segments as
    /// written), `layer` the name of the layer its value came from.
    DecodeFailed {
        path: String,
        layer: String,
        reason: String,
    },
    /// A node that does not decode as the type asked for, at a mapping (a
    /// missing field, an unknown variant): a mapping is made of several
    /// layers and has no one, so there is none to name.
    DecodeFailedAtMapping { path: String, reason: String },
    /// A [`Sourced`](crate::Sourced) asked of a mapping, which has no one
    /// layer to say: only a leaf (a scalar, or a list whole) has one.
    SourcedNeedsLeaf { path: String },
}

impl fmt::Display for PlyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for PlyError {}

impl Diagnostic for PlyError {
    fn code(&self) -> &str {
        match self {
            Self::UnregisteredOverlay { .. } => code!("unregistered-overlay"),
            Self::DuplicateOverlay { .. } => code!("duplicate-overlay"),
            Self::OverlayRegisteredLater { .. } => code!("overlay-registered-later"),
            Self::BadAt { .. } => code!("bad-at"),
            Self::DecodeFailed { .. } => code!("decode-failed"),
            Self::DecodeFailedAtMapping { .. } => code!("decode-failed-at-mapping"),
            Self::SourcedNeedsLeaf { .. } => code!("sourced-needs-leaf"),
            Self::BadPath { .. } => code!("bad-path"),
            Self::EmptyVirtual { .. } => code!("empty-virtual"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Self::UnregisteredOverlay { overlay, named }
            | Self::OverlayRegisteredLater { overlay, named } => {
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
            Self::DecodeFailed {
                path,
                layer,
                reason,
            } => vec![
                ("path", path.as_str().into()),
                ("layer", layer.as_str().into()),
                ("reason", reason.as_str().into()),
            ],
            Self::DecodeFailedAtMapping { path, reason } => vec![
                ("path", path.as_str().into()),
                ("reason", reason.as_str().into()),
            ],
            Self::SourcedNeedsLeaf { path } => vec![("path", path.as_str().into())],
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
    let mut samples: Vec<Box<dyn Diagnostic>> = vec![
        Box::new(PlyError::UnregisteredOverlay {
            overlay: "env".into(),
            named: "engine".into(),
        }),
        Box::new(PlyError::OverlayRegisteredLater {
            overlay: "env".into(),
            named: "engine".into(),
        }),
        Box::new(PlyError::DuplicateOverlay {
            overlay: "env".into(),
        }),
        Box::new(PlyError::BadAt {
            overlay: "env".into(),
            at: "agents[0]".into(),
            segment: "[0]".into(),
        }),
        Box::new(PlyError::BadPath {
            path: "a..b".into(),
            at: 2,
            cause: "doc-path-empty-key".into(),
        }),
        Box::new(PlyError::EmptyVirtual {
            path: "a.#".into(),
            at: 2,
        }),
        Box::new(PlyError::DecodeFailed {
            path: "agents.batch.#env.KEY".into(),
            layer: "project".into(),
            reason: "expected a string, found a map".into(),
        }),
        Box::new(PlyError::DecodeFailedAtMapping {
            path: "agents.batch".into(),
            reason: "missing field `engine`".into(),
        }),
        Box::new(PlyError::SourcedNeedsLeaf {
            path: "agents.batch.auth".into(),
        }),
    ];
    samples.extend(crate::intake::diagnostic_samples());
    samples
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
