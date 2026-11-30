//! The call a command is run with and the failure it ends in.

use std::backtrace::Backtrace;
use std::io::{self, Write};

use clap::ArgMatches;
use coded_diagnostic::Diagnostic;
use presentation::{Catalog, Format};

use crate::{Exit, ExitClass, Said, Voice};

/// One command, as an adapter is asked to run it. `G` is what the
/// application adds to every call (its global flags): `()` when it adds
/// none.
pub struct Call<'a, G = ()> {
    /// The matches of the whole command line: the adapter reads its noun's
    /// arguments from them.
    pub matches: &'a ArgMatches,
    /// The `--format` the line gave, if it gave one.
    pub explicit_format: Option<Format>,
    /// What the terminal gives when none was asked for: text on a terminal,
    /// json off one.
    pub default_format: Format,
    /// Whether stdout is a terminal.
    pub stdout_is_terminal: bool,
    /// The application's own global flags.
    pub globals: G,
}

impl<'a> Call<'a, ()> {
    /// A call with no globals and stdout not a terminal.
    pub fn new(
        matches: &'a ArgMatches,
        explicit_format: Option<Format>,
        default_format: Format,
    ) -> Self {
        Call::with_globals(matches, explicit_format, default_format, ())
    }
}

impl<'a, G> Call<'a, G> {
    /// A call carrying `globals`, with stdout not a terminal.
    pub fn with_globals(
        matches: &'a ArgMatches,
        explicit_format: Option<Format>,
        default_format: Format,
        globals: G,
    ) -> Self {
        Call {
            matches,
            explicit_format,
            default_format,
            stdout_is_terminal: false,
            globals,
        }
    }

    /// The format to answer in: the one asked for, else the terminal's.
    pub fn format(&self) -> Format {
        self.explicit_format.unwrap_or(self.default_format)
    }
}

/// Why a command did not complete: its own diagnostic, the [`Exit`] it ends
/// with (its class and code), and the refusals
/// it gathered, in order, when it refuses for several reasons at once (none
/// by default).
///
/// It is `#[non_exhaustive]`: it is built by [`of`](Failure::of),
/// [`new`](Failure::new), [`boxed`](Failure::boxed) and
/// [`bug`](Failure::bug), with [`with_refusal`](Failure::with_refusal) and
/// [`with_refusals`](Failure::with_refusals) after them, so a field added
/// later breaks no caller. Its fields stay readable.
///
/// ```compile_fail,E0639
/// use cli_support::{Exit, Failure};
/// use coded_diagnostic::Report;
///
/// let _ = Failure {
///     cause: Box::new(Report::new("demo-broke")),
///     exit: Exit::FAILED,
///     refusals: Vec::new(),
///     backtrace: None,
/// };
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub struct Failure {
    pub cause: Box<dyn Diagnostic>,
    pub exit: Exit,
    /// Each reason the command was refused, in the order said; each is
    /// reported as a failure alone would be ([`say_failure`](crate::say_failure)).
    pub refusals: Vec<Box<dyn Diagnostic>>,
    /// Where it happened, when the failure is a defect in the program
    /// itself ([`Failure::bug`]).
    pub backtrace: Option<String>,
}

impl Failure {
    /// `cause`, ending the command with the exit it says of itself
    /// ([`ExitClass`]).
    pub fn of(cause: impl Diagnostic + ExitClass + 'static) -> Failure {
        let exit = cause.exit();
        Failure::new(cause, exit)
    }

    /// `cause`, ending the command with `exit`.
    pub fn new(cause: impl Diagnostic + 'static, exit: Exit) -> Failure {
        Failure::boxed(Box::new(cause), exit)
    }

    /// `cause`, already boxed, ending the command with `exit`.
    pub fn boxed(cause: Box<dyn Diagnostic>, exit: Exit) -> Failure {
        Failure {
            cause,
            exit,
            refusals: Vec::new(),
            backtrace: None,
        }
    }

    /// `cause` as a defect in the program: it ends the command broken
    /// ([`Exit::BROKEN`]), carries a backtrace of where this was called,
    /// and is said at the `bug` level.
    pub fn bug(cause: impl Diagnostic + 'static) -> Failure {
        Failure {
            backtrace: Some(Backtrace::force_capture().to_string()),
            ..Failure::new(cause, Exit::BROKEN)
        }
    }

    /// Whether this failure is a defect in the program ([`Failure::bug`]).
    pub fn is_bug(&self) -> bool {
        self.backtrace.is_some()
    }

    /// This failure with `refusal` after the refusals it has.
    pub fn with_refusal(self, refusal: impl Diagnostic + 'static) -> Failure {
        self.with_refusals([Box::new(refusal) as Box<dyn Diagnostic>])
    }

    /// This failure with `refusals`, in order, after the refusals it has.
    pub fn with_refusals(
        mut self,
        refusals: impl IntoIterator<Item = Box<dyn Diagnostic>>,
    ) -> Failure {
        self.refusals.extend(refusals);
        self
    }

    /// Say this failure on `err` in `format`, as a [`Voice`] says it
    /// ([`Said::Failure`]): one entry, its cause with its refusals under
    /// it. The exit code is the caller's to return ([`Exit::code`]).
    pub fn say(
        &self,
        program: &str,
        format: Format,
        catalog: &Catalog,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        Voice::new(program, format, catalog).say(Said::Failure(self), err)
    }
}
