//! Why a text is not a path: one code each, the path and the byte offset
//! in its args.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// Why a text is not a [`DocPath`](crate::DocPath).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PathError {
    /// A bare key with nothing in it: `a..b`, `a.`, `.a`.
    EmptyKey { path: String, at: usize },
    /// A quote opened at `at` and never closed.
    UnclosedQuote { path: String, at: usize },
    /// An escape in a quoted key other than `\"` and `\\`.
    BadEscape {
        path: String,
        found: String,
        at: usize,
    },
    /// An index that is not decimal digits, or not closed: `[x]`, `[]`, `[1`.
    BadIndex {
        path: String,
        found: String,
        at: usize,
    },
    /// Something other than `.` or `[` after a segment: `a]`, `"a"b`.
    Unexpected {
        path: String,
        found: String,
        at: usize,
    },
}

impl PathError {
    /// The byte of the text the refusal is at.
    pub fn at(&self) -> usize {
        match self {
            Self::EmptyKey { at, .. }
            | Self::UnclosedQuote { at, .. }
            | Self::BadEscape { at, .. }
            | Self::BadIndex { at, .. }
            | Self::Unexpected { at, .. } => *at,
        }
    }
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for PathError {}

impl Diagnostic for PathError {
    fn code(&self) -> &str {
        match self {
            Self::EmptyKey { .. } => code!("empty-key"),
            Self::UnclosedQuote { .. } => code!("unclosed-quote"),
            Self::BadEscape { .. } => code!("bad-escape"),
            Self::BadIndex { .. } => code!("bad-index"),
            Self::Unexpected { .. } => code!("unexpected"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let at = |n: &usize| Arg::from(*n);
        match self {
            Self::EmptyKey { path, at: n } | Self::UnclosedQuote { path, at: n } => {
                vec![("path", path.as_str().into()), ("at", at(n))]
            }
            Self::BadEscape { path, found, at: n }
            | Self::BadIndex { path, found, at: n }
            | Self::Unexpected { path, found, at: n } => vec![
                ("path", path.as_str().into()),
                ("found", found.as_str().into()),
                ("at", at(n)),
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
    let path = || "a.b".to_string();
    vec![
        Box::new(PathError::EmptyKey {
            path: path(),
            at: 2,
        }),
        Box::new(PathError::UnclosedQuote {
            path: path(),
            at: 2,
        }),
        Box::new(PathError::BadEscape {
            path: path(),
            found: "n".into(),
            at: 3,
        }),
        Box::new(PathError::BadIndex {
            path: path(),
            found: "x".into(),
            at: 1,
        }),
        Box::new(PathError::Unexpected {
            path: path(),
            found: "]".into(),
            at: 1,
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
