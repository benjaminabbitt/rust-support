//! This crate's catalog: what a program that says its diagnostics through a
//! [`Voice`](crate::Voice) adds to the catalog it loads, so a usage error
//! has its message.

#[cfg(any(test, feature = "test-support"))]
use coded_diagnostic::Diagnostic;
use coded_diagnostic::Docs;
use presentation::{Locales, Source};

#[cfg(any(test, feature = "test-support"))]
use crate::Usage;

/// This crate's en-US messages: the text of `locales/en-US/messages.ftl`, its
/// ids under the crate's package name (`coded_diagnostic::build`). A program
/// adds it to its [`Catalog`](presentation::Catalog)'s sources.
pub const EN_US: Source = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// Where this crate's codes are documented: its page, an anchor to each.
pub const DOCS: (&str, Docs) = (
    env!("CARGO_PKG_NAME"),
    Docs::anchored(concat!(
        "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/",
        env!("CARGO_PKG_NAME"),
        ".md"
    )),
);

/// This crate's catalogs by locale, under the same name. en-US alone ships.
pub const LOCALES: Locales = (
    env!("CARGO_PKG_NAME"),
    include!(concat!(env!("OUT_DIR"), "/locales.rs")),
);

/// A `-fix` message held to a sample: owned, so it can be boxed beside the
/// diagnostic it mends ([`FixOf`](presentation::FixOf) borrows that
/// diagnostic and passes all its args, where a fix names only the ones it
/// uses).
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug)]
struct SampledFix {
    code: String,
    hint: String,
}

#[cfg(any(test, feature = "test-support"))]
impl std::fmt::Display for SampledFix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Diagnostic for SampledFix {
    fn code(&self) -> &str {
        &self.code
    }

    fn args(&self) -> Vec<(&str, coded_diagnostic::Arg)> {
        vec![("hint", self.hint.as_str().into())]
    }
}

/// One value of every error this crate defines, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    let usage = Usage::new(
        "unexpected argument '--bogus' found",
        "Usage: demo [OPTIONS]",
        exit_code::Exit::REFUSED,
    );
    let fix = SampledFix {
        code: format!("{}-usage-fix", env!("CARGO_PKG_NAME")),
        hint: usage.hint().to_string(),
    };
    vec![Box::new(fix), Box::new(usage)]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
