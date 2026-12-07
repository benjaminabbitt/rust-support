//! Why a certificate could not be minted; and this crate's catalog. None of
//! it holds a key.

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MintError {
    /// The instant and lifetime give a validity date no certificate can hold
    /// (past year 9999, before the epoch's representable range).
    Window { now: i64, lifetime: u64 },
    /// A DNS name the certificate cannot carry.
    Name { name: String, ext_err_txt: String },
    /// The generator failed.
    Generate { ext_err_txt: String },
}

impl fmt::Display for MintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for MintError {}

impl Diagnostic for MintError {
    fn code(&self) -> &str {
        match self {
            MintError::Window { .. } => coded_diagnostic::code!("window"),
            MintError::Name { .. } => coded_diagnostic::code!("name"),
            MintError::Generate { .. } => coded_diagnostic::code!("generate"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            MintError::Window { now, lifetime } => {
                vec![("now", (*now).into()), ("lifetime", (*lifetime).into())]
            }
            MintError::Name { name, ext_err_txt } => vec![
                ("name", name.as_str().into()),
                ("ext_err_txt", ext_err_txt.as_str().into()),
            ],
            MintError::Generate { ext_err_txt } => {
                vec![("ext_err_txt", ext_err_txt.as_str().into())]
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
        Box::new(MintError::Window {
            now: 1_893_456_000,
            lifetime: 315_360_000_000,
        }),
        Box::new(MintError::Name {
            name: "a b".to_string(),
            ext_err_txt: "not a dns name".to_string(),
        }),
        Box::new(MintError::Generate {
            ext_err_txt: "the random source failed".to_string(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
