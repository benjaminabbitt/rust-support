//! A diagnostic's remedy, as the catalog words it.

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};

/// The remedy of a diagnostic: its code with `-fix`, and its args.
pub struct FixOf<'a>(pub &'a dyn Diagnostic, pub String);

impl fmt::Debug for FixOf<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FixOf({})", self.1)
    }
}

impl fmt::Display for FixOf<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for FixOf<'_> {
    fn code(&self) -> &str {
        &self.1
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        self.0.args()
    }
}
