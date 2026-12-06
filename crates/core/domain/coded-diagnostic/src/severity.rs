//! How serious a diagnostic is.

use std::fmt;

/// How serious a diagnostic is, in OpenTelemetry's severity levels, least to
/// most severe: `Ord` follows that order, so a threshold is a comparison
/// (`d.severity() >= Severity::Warn`). Most diagnostics are errors, the
/// default. A defect in the program itself is `Fatal` (and tagged `bug`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Severity {
    Trace,
    Debug,
    /// Information that follows another diagnostic, or stands alone.
    Info,
    /// Something to look at that does not stop the work.
    Warn,
    /// A failure.
    #[default]
    Error,
    /// A defect in the program itself, not in what it was given.
    Fatal,
}

impl Severity {
    /// Every level, least severe first.
    pub const ALL: [Severity; 6] = [
        Severity::Trace,
        Severity::Debug,
        Severity::Info,
        Severity::Warn,
        Severity::Error,
        Severity::Fatal,
    ];

    /// The level's `severity_text`: OpenTelemetry's uppercase word.
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Trace => "TRACE",
            Severity::Debug => "DEBUG",
            Severity::Info => "INFO",
            Severity::Warn => "WARN",
            Severity::Error => "ERROR",
            Severity::Fatal => "FATAL",
        }
    }

    /// The level's `severity_number`: the first of OpenTelemetry's four
    /// numbers for it (TRACE 1, DEBUG 5, INFO 9, WARN 13, ERROR 17,
    /// FATAL 21).
    pub const fn number(self) -> u8 {
        match self {
            Severity::Trace => 1,
            Severity::Debug => 5,
            Severity::Info => 9,
            Severity::Warn => 13,
            Severity::Error => 17,
            Severity::Fatal => 21,
        }
    }

    /// The level whose text is `name` exactly ([`as_str`](Self::as_str)'s
    /// spelling).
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
