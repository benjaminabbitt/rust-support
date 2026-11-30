//! This crate's own errors, and its catalog.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

use crate::{Format, Locales, Source};

/// This crate's en-US messages; every [`Catalog`](crate::Catalog) holds
/// them. The text of `locales/en-US/messages.ftl`, its ids under the
/// crate's package name (`coded_diagnostic::build`).
pub const EN_US: Source = (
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

/// This crate's catalogs by locale, under the same name: every
/// `locales/<locale>/messages.ftl`, from the table the build writes
/// (`coded_diagnostic::build`), so a locale added there is offered with no
/// other edit. en-US alone ships.
pub const LOCALES: Locales = (
    env!("CARGO_PKG_NAME"),
    include!(concat!(env!("OUT_DIR"), "/locales.rs")),
);

/// A `--format` that is neither `text` nor `json`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownFormat {
    pub value: String,
}

/// Why an application's [`Extension`](crate::line::Extension) was not added to
/// a line's `ext`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ExtensionRefused {
    /// Its key is one `ext` keeps for itself.
    Reserved { key: String },
    /// It does not serialize as an object, so it cannot begin with its
    /// `tidemark`.
    NotAnObject { key: String },
}

/// A crate's catalog that cannot be loaded: it does not parse, or it
/// repeats a message another catalog holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CatalogError {
    /// The catalog's crate.
    pub source: String,
    pub detail: String,
}

/// Why a diagnostic has no catalog message.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unrendered {
    /// No catalog holds its code.
    Unknown { code: String },
    /// Its message cannot be filled from its args (one is missing, say).
    Unformattable { code: String, detail: String },
}

impl fmt::Display for UnknownFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl fmt::Display for Unrendered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl fmt::Display for ExtensionRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for ExtensionRefused {}
impl std::error::Error for UnknownFormat {}
impl std::error::Error for CatalogError {}
impl std::error::Error for Unrendered {}

impl Diagnostic for UnknownFormat {
    fn code(&self) -> &str {
        code!("unknown-format")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("value", self.value.as_str().into()),
            ("known", known_formats().into()),
        ]
    }
}

impl Diagnostic for CatalogError {
    fn code(&self) -> &str {
        code!("catalog-invalid")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("source", self.source.as_str().into()),
            ("ext_err_txt", self.detail.as_str().into()),
        ]
    }
}

impl Diagnostic for Unrendered {
    fn code(&self) -> &str {
        match self {
            Unrendered::Unknown { .. } => code!("unknown-code"),
            Unrendered::Unformattable { .. } => code!("unformattable"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Unrendered::Unknown { code } => vec![("code", code.as_str().into())],
            Unrendered::Unformattable { code, detail } => vec![
                ("code", code.as_str().into()),
                ("ext_err_txt", detail.as_str().into()),
            ],
        }
    }
}

impl Diagnostic for ExtensionRefused {
    fn code(&self) -> &str {
        match self {
            ExtensionRefused::Reserved { .. } => code!("extension-reserved"),
            ExtensionRefused::NotAnObject { .. } => code!("extension-not-an-object"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            ExtensionRefused::Reserved { key } | ExtensionRefused::NotAnObject { key } => {
                vec![("key", key.as_str().into())]
            }
        }
    }
}

/// The formats of this build, as a sentence names them: `text or json`, or
/// `text, json or yaml`.
fn known_formats() -> String {
    let names = Format::names();
    match names.split_last() {
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// One value of every error this crate defines, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    vec![
        Box::new(UnknownFormat {
            value: "xml".to_string(),
        }),
        Box::new(CatalogError {
            source: "demo".to_string(),
            detail: "Expected a value".to_string(),
        }),
        Box::new(Unrendered::Unknown {
            code: "x-busy".to_string(),
        }),
        Box::new(Unrendered::Unformattable {
            code: "x-busy".to_string(),
            detail: "unknown variable: $attempts".to_string(),
        }),
        Box::new(ExtensionRefused::Reserved {
            key: "trace".to_string(),
        }),
        Box::new(ExtensionRefused::NotAnObject {
            key: "demo".to_string(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
