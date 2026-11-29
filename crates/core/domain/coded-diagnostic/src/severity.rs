//! How serious a diagnostic is.

use std::fmt;

/// How serious a diagnostic is, least to most severe: `Ord` follows that
/// order, so a threshold is a comparison (`d.severity() >= Severity::Warning`).
/// Most diagnostics are errors, the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Severity {
    /// A suggestion that follows another diagnostic.
    Help,
    /// Information that follows another diagnostic, or stands alone.
    Note,
    /// Something to look at that does not stop the work.
    Warning,
    /// A failure.
    #[default]
    Error,
    /// A defect in the program itself, not in what it was given.
    Bug,
}

impl Severity {
    /// Every level, least severe first.
    pub const ALL: [Severity; 5] = [
        Severity::Help,
        Severity::Note,
        Severity::Warning,
        Severity::Error,
        Severity::Bug,
    ];

    /// The level's name: lowercase, as it is written on the wire.
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Help => "help",
            Severity::Note => "note",
            Severity::Warning => "warning",
            Severity::Error => "error",
            Severity::Bug => "bug",
        }
    }

    /// The level named `name` exactly ([`as_str`](Self::as_str)'s spelling).
    pub fn parse(name: &str) -> Option<Severity> {
        Severity::ALL.into_iter().find(|s| s.as_str() == name)
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
#[path = "severity.test.rs"]
mod tests;
