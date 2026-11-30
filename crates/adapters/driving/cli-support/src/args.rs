//! Reading arguments and writing answers.

use std::io::{self, Write};

use clap::{Arg, ArgAction, ArgMatches};
use presentation::{write_json, Format};
use serde::Serialize;

use crate::Failure;

/// Write `value` as json, or `text` as words, by `format`.
pub fn emit<T: Serialize>(
    format: Format,
    out: &mut dyn Write,
    value: &T,
    text: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    match format {
        Format::Text => text(out),
        // Every structured format is written as JSON here: this function
        // writes content, which `Render` and `write_entry` give other forms.
        _ => write_json(out, value),
    }
}

/// [`emit`], with a write that fails made into the [`Failure`] `fault` says.
pub fn emit_or<T: Serialize>(
    format: Format,
    out: &mut dyn Write,
    value: &T,
    text: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    fault: impl FnOnce(io::Error) -> Failure,
) -> Result<(), Failure> {
    emit(format, out, value, text).map_err(fault)
}

/// Whether the flag `name` was given (false for a name the command lacks).
pub fn flag(matches: &ArgMatches, name: &str) -> bool {
    matches
        .try_get_one::<bool>(name)
        .ok()
        .flatten()
        .copied()
        .unwrap_or(false)
}

/// The one value of `name`, if it has one.
pub fn one(matches: &ArgMatches, name: &str) -> Option<String> {
    matches.try_get_one::<String>(name).ok().flatten().cloned()
}

/// Every value of `name`.
pub fn many(matches: &ArgMatches, name: &str) -> Vec<String> {
    matches
        .try_get_many::<String>(name)
        .ok()
        .flatten()
        .map(|values| values.cloned().collect())
        .unwrap_or_default()
}

/// The name of the global flag that asks for every success as its code in
/// 16-31 instead of 0 ([`Exit::code`](crate::Exit::code)).
pub const DETAILED_EXITCODE: &str = "detailed-exitcode";

/// The global `--detailed-exitcode` flag, for a program's top command.
pub fn detailed_exitcode_arg() -> Arg {
    Arg::new(DETAILED_EXITCODE)
        .long(DETAILED_EXITCODE)
        .action(ArgAction::SetTrue)
        .global(true)
        .help("Exit 16-31 for every success (16: ok, 17: would change something); without it every success exits 0")
}

/// Whether the line asked for `--detailed-exitcode`, read at any depth.
pub fn detailed_exitcode(matches: &ArgMatches) -> bool {
    flag(matches, DETAILED_EXITCODE)
}

/// The line's [`ExitStatuses`](crate::ExitStatuses): its `--detailed-exitcode`
/// flag, read once and bound, for the edge to turn every exit into a status.
pub fn exit_statuses(matches: &ArgMatches) -> crate::ExitStatuses {
    crate::ExitStatuses::new(detailed_exitcode(matches))
}
