//! What a command noticed, said on the error stream: a warning, and what to
//! do about it (Go's `clidiag.Warn`).

use std::io::Write;

use coded_diagnostic::Diagnostic;
pub use presentation::FixOf;
use presentation::{write_json, write_json_line, Catalog, Format};
use serde::Serialize;

#[derive(Serialize)]
struct Warning<'a> {
    prog: &'a str,
    /// The notice's own code, so a reader tells notices apart without
    /// matching their words.
    code: &'a str,
    warning: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    remedy: &'a str,
}

/// The remedy of `d` in `catalog`, where it has the `<code>-fix` id.
pub(crate) fn fix_of(catalog: &Catalog, d: &dyn Diagnostic) -> Option<String> {
    catalog.render(&FixOf(d, format!("{}-fix", d.code()))).ok()
}

/// Say each notice on `err`: a json line under json (`prog`, the notice's
/// `code`, `warning` and, when there is one, `remedy`), `prog: warning: ...`
/// and its `  fix: ...` under text.
pub fn say_notices<N: Diagnostic>(
    notices: &[N],
    program: &str,
    format: Format,
    catalog: &Catalog,
    err: &mut dyn Write,
) {
    for notice in notices {
        let message = catalog.message(notice);
        let remedy = fix_of(catalog, notice).unwrap_or_default();
        let _ = match format {
            Format::Text => {
                let head = writeln!(err, "{program}: warning: {message}");
                if remedy.is_empty() {
                    head
                } else {
                    head.and_then(|()| writeln!(err, "  fix: {remedy}"))
                }
            }
            _ => write_json_line(
                err,
                &Warning {
                    prog: program,
                    code: notice.code(),
                    warning: &message,
                    remedy: &remedy,
                },
            ),
        };
    }
}

/// Say `notice` on `err` in `format` and carry on: a warning, not an error.
/// Json is the diagnostic's envelope; text is `program: message`.
pub fn say_warning(
    notice: &dyn Diagnostic,
    program: &str,
    format: Format,
    catalog: &Catalog,
    err: &mut dyn Write,
) {
    let _ = match format {
        Format::Text => writeln!(err, "{program}: {}", catalog.message(notice)),
        _ => write_json(err, &catalog.envelope(notice)),
    };
}
