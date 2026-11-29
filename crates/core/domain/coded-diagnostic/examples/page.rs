//! The crate's name on the first line of stdin, then its catalog source (its
//! `locales/en-US/messages.ftl`); its generated page
//! (`docs/diagnostics/<crate>.md`) on stdout. (The core's purity rules leave
//! it no arguments to read.)
//! `just regen-diagnostic-pages` runs it for every crate with codes.

use std::io::{Read, Write};
use std::process::ExitCode;

use coded_diagnostic::catalog::{page, prefixed};

fn main() -> ExitCode {
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        eprintln!("page: the input is not UTF-8 text");
        return ExitCode::from(2);
    }
    let Some((krate, source)) = input.split_once('\n') else {
        eprintln!("usage: the crate's name, a line, then its messages.ftl, on stdin");
        return ExitCode::from(2);
    };
    match page(krate, &prefixed(krate, source)) {
        Ok(text) => match std::io::stdout().write_all(text.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        },
        Err(problems) => {
            eprintln!("page: {krate}'s catalog does not parse: {problems:?}");
            ExitCode::FAILURE
        }
    }
}
