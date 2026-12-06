//! What every driving CLI adapter shares, so none writes it again: the
//! [`Call`] a command is run with, the [`Failure`] it ends in, the [`Exit`]
//! a command ends with (the exit-code [`convention`]), and the helpers that
//! read arguments.
//!
//! A diagnostic is said through a [`Voice`]: `say(Said::Notice | Error |
//! Failure | Usage, err)`. Under text it writes the words on the error
//! stream; under a structured format it collects the line into the one
//! document the command prints on standard output: [`Voice::answer`] (the
//! value), [`Voice::answer_failed`] (an answer that is also a failure: one
//! document with both the value and the error) and [`Voice::close`] (a
//! failure, or the notes alone). A program adds [`EN_US`] to the sources of
//! its catalog, for the usage error's message.
//!
//! It is a presentation crate: domain-free, and linking no use case. What an
//! application adds to every call (its global flags) rides in the call's
//! `globals`, a type of the application's own.

mod args;
mod call;
mod error;
mod exit;
mod usage;
mod voice;

pub use args::{
    detailed_exitcode, detailed_exitcode_arg, exit_statuses, flag, many, one, DETAILED_EXITCODE,
};
pub use call::{Call, Failure};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{DOCS, EN_US, LOCALES};
pub use exit::{convention, usage_exit, Class, Exit, ExitClass, ExitStatuses};
pub use presentation::FixOf;
pub use usage::{parse_failure, Parsed, Usage};
pub use voice::{BugInfo, Said, Voice};

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
