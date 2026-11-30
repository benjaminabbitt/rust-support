//! What every driving CLI adapter shares, so none writes it again: the
//! [`Call`] a command is run with, the [`Failure`] it ends in, the notices
//! printer, the failure reporter, the [`Exit`] a command ends with (the
//! exit-code [`convention`]), and the helpers that read arguments and write
//! answers.
//!
//! A diagnostic is said through a [`Voice`]: `say(Said::Notice | Error |
//! Failure | Usage, err)` writes one entry on the error stream in the
//! selected format (words under text, one compact line under JSON, one
//! document under YAML) and never on standard output. `say_failure`,
//! `report_failure`, `say_notices` and `say_warning` are the older shapes,
//! kept until their callers move. A program adds [`EN_US`] to the sources of
//! its catalog, for the usage error's message.
//!
//! It is a presentation crate: domain-free, and linking no use case. What an
//! application adds to every call (its global flags) rides in the call's
//! `globals`, a type of the application's own.

mod args;
mod call;
mod error;
mod exit;
mod notices;
mod report;
mod usage;
mod voice;

pub use args::{
    detailed_exitcode, detailed_exitcode_arg, emit, emit_or, exit_statuses, flag, many, one,
    DETAILED_EXITCODE,
};
pub use call::{Call, Failure};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{DOCS, EN_US, LOCALES};
pub use exit::{convention, usage_exit, Class, Exit, ExitClass, ExitStatuses};
pub use notices::{say_notices, say_warning, FixOf};
pub use report::{report_failure, say_failure, ReportText, Reported};
pub use usage::{parse_failure, Parsed, Usage};
pub use voice::{BugInfo, Said, Voice};

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
