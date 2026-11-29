//! Where a code is documented: a crate's [`Docs`], beside its `EN_US`.
//!
//! A crate with codes exports, next to its catalog, where they are written
//! up, the page [`catalog::page`](crate::catalog::page) generates from the
//! catalog (one page a crate, a `## <code>` section each):
//!
//! ```ignore
//! pub const DOCS: (&str, Docs) = (
//!     env!("CARGO_PKG_NAME"),
//!     Docs::anchored(concat!(
//!         "https://example.test/docs/diagnostics/",
//!         env!("CARGO_PKG_NAME"),
//!         ".md"
//!     )),
//! );
//! ```

use crate::Diagnostic;

/// Where a crate's codes are documented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Docs {
    /// One page for every code, each at its own anchor: `{page}#{code}`.
    Anchored(&'static str),
    /// A page for each code under a base: `{base}/{code}`.
    Under(&'static str),
}

impl Docs {
    /// One `page` for every code, each at the anchor of its own name
    /// (`{page}#{code}`).
    pub const fn anchored(page: &'static str) -> Docs {
        Docs::Anchored(page)
    }

    /// A page for each code under `base` (`{base}/{code}`; a trailing slash
    /// on `base` is not doubled).
    pub const fn under(base: &'static str) -> Docs {
        Docs::Under(base)
    }

    /// Where `code` is documented.
    pub fn url(&self, code: &str) -> String {
        match self {
            Docs::Anchored(page) => format!("{page}#{code}"),
            Docs::Under(base) => format!("{}/{code}", base.trim_end_matches('/')),
        }
    }
}

/// Where `d` is documented: its own [`url`](Diagnostic::url) when it has
/// one, else the [`Docs`] of the crate its code starts with, from `docs`
/// (each crate's `DOCS`: its name and where its codes are). The crate is the
/// longest name that is a whole prefix of the code (`<name>-`).
pub fn url_for(docs: &[(&str, Docs)], d: &dyn Diagnostic) -> Option<String> {
    if let Some(own) = d.url() {
        return Some(own);
    }
    let code = d.code();
    docs.iter()
        .filter(|(name, _)| {
            code.strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('-'))
        })
        .max_by_key(|(name, _)| name.len())
        .map(|(_, docs)| docs.url(code))
}

#[cfg(test)]
#[path = "docs.test.rs"]
mod tests;
