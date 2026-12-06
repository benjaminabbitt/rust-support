//! The one entry point a CLI says a diagnostic through: the format picks the
//! form (words on the error stream, or lines held for the one document on
//! standard output).

use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};

use coded_diagnostic::{Diagnostic, Docs, Severity};
use exit_code::Exit;
use occurrence::{Mint, Trace};
use presentation::line::{Bug, Line};
use presentation::{Catalog, Envelope, Format, Style, Typed};
use serde::Serialize;

use crate::{Failure, Usage};

/// The tag that marks a `FATAL` line as a defect in the program.
pub const BUG_TAG: &str = "bug";

/// What a program knows about itself that a bug report needs and the
/// library cannot: the version and build it was made from and the compiler
/// that made it (a build script's or `env!`'s to fill).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BugInfo {
    pub version: String,
    pub build: String,
    pub toolchain: String,
}

/// What a voice is asked to say.
#[derive(Clone, Copy, Debug)]
pub enum Said<'a> {
    /// Something noticed on the way: a warning unless the diagnostic
    /// states another severity.
    Notice(&'a dyn Diagnostic),
    /// An error, at the severity the diagnostic states.
    Error(&'a dyn Diagnostic),
    /// A command's failure: its cause, with its refusals under it, and the
    /// exit it ends with.
    Failure(&'a Failure),
    /// A command line the parser refused.
    Usage(&'a Usage),
}

/// What a voice has been told under a structured format, for the document.
#[derive(Default)]
struct Held {
    notes: Vec<Line>,
    error: Option<Line>,
}

/// Says diagnostics in a format: under text on the error stream, under a
/// structured format into the one document on standard output. `Sync`, so
/// workers share one.
pub struct Voice<'c> {
    program: String,
    format: Format,
    catalog: &'c Catalog,
    docs: Vec<(&'static str, Docs)>,
    mint: Option<Arc<dyn Mint>>,
    trace: Option<Trace>,
    bug_info: Option<BugInfo>,
    style: Style,
    stream: bool,
    held: Mutex<Held>,
}

impl<'c> Voice<'c> {
    /// A voice for `program` saying its diagnostics in `format` from
    /// `catalog` (which should hold this crate's [`EN_US`](crate::EN_US)).
    /// Its text has no colour; its docs are presentation's and this
    /// crate's.
    pub fn new(program: &str, format: Format, catalog: &'c Catalog) -> Voice<'c> {
        Voice {
            program: program.to_string(),
            format,
            catalog,
            docs: vec![presentation::DOCS, crate::DOCS],
            mint: None,
            trace: None,
            bug_info: None,
            style: Style::PLAIN,
            stream: false,
            held: Mutex::default(),
        }
    }

    /// This voice, finding the codes of `docs` (each crate's `DOCS`)
    /// documented too.
    pub fn docs(mut self, docs: &[(&'static str, Docs)]) -> Voice<'c> {
        self.docs.extend_from_slice(docs);
        self
    }

    /// This voice, giving each line it says an `id` from `mint`.
    pub fn mint(self, mint: Arc<dyn Mint>) -> Voice<'c> {
        Voice {
            mint: Some(mint),
            ..self
        }
    }

    /// This voice, putting the trace context of `trace` in each line's
    /// `ext.trace`.
    pub fn trace(self, trace: Trace) -> Voice<'c> {
        Voice {
            trace: Some(trace),
            ..self
        }
    }

    /// This voice, filling a bug's report from `info`.
    pub fn bug_info(self, info: BugInfo) -> Voice<'c> {
        Voice {
            bug_info: Some(info),
            ..self
        }
    }

    /// This voice, dressing its text form in `style`
    /// ([`Style::detect`]).
    pub fn style(self, style: Style) -> Voice<'c> {
        Voice { style, ..self }
    }

    /// The line `said` is, as this voice would write it.
    pub fn line(&self, said: Said<'_>) -> Line {
        match said {
            Said::Notice(notice) => {
                let mut line = self.catalog.line(&self.program, notice, &self.docs);
                if line.level == Severity::Error {
                    line.level = Severity::Warn;
                }
                self.stamped(line, None, None)
            }
            Said::Error(error) => {
                let line = self.catalog.line(&self.program, error, &self.docs);
                self.stamped(line, None, None)
            }
            Said::Failure(failure) => self.failure(failure),
            Said::Usage(usage) => {
                let line = self.catalog.line(&self.program, usage, &self.docs);
                self.stamped(line, Some(usage.exit()), None)
            }
        }
    }

    /// Say `said`. Under text: one entry on `err`, in one write, flushed.
    /// Under a structured format nothing is written: the line is kept for
    /// the document the command prints on standard output, a failure or a
    /// usage error as its `error` and every other as a note.
    pub fn say(&self, said: Said<'_>, err: &mut dyn Write) -> io::Result<()> {
        let line = self.line(said);
        if self.format == Format::Text {
            return presentation::write_entry_styled(err, self.format, &line, self.style);
        }
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        match said {
            Said::Failure(_) | Said::Usage(_) => held.error = Some(line),
            Said::Notice(_) | Said::Error(_) => held.notes.push(line),
        }
        Ok(())
    }

    /// This voice, writing a stream: each document is one compact line.
    pub fn stream(self) -> Voice<'c> {
        Voice {
            stream: true,
            ..self
        }
    }

    /// The command's answer. Under text it is `text`'s words on `out`. Under
    /// a structured format it is the document: `value`, and the notes said
    /// since the last document (`[]` when none).
    pub fn answer<T: Typed + Serialize>(
        &self,
        out: &mut dyn Write,
        value: &T,
        text: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.format == Format::Text {
            return text(out);
        }
        let notes = std::mem::take(
            &mut self
                .held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .notes,
        );
        self.write(out, &Envelope::answer(&self.program, value, &notes))
    }

    /// The command's answer that is also its failure (a `check` that
    /// produced its report and found problems in it). Say the failure with
    /// [`Said::Failure`] first, then this. Under text it is `text`'s words
    /// on `out`, the failure already on the error stream. Under a
    /// structured format it is one document carrying `value`, the notes
    /// said since the last document and the held failure as `error`, so
    /// [`close`](Self::close) has nothing left to write. With no failure
    /// said it is just [`answer`](Self::answer). The exit code stays the
    /// caller's.
    pub fn answer_failed<T: Typed + Serialize>(
        &self,
        out: &mut dyn Write,
        value: &T,
        text: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.format == Format::Text {
            return text(out);
        }
        let held = std::mem::take(&mut *self.held.lock().unwrap_or_else(PoisonError::into_inner));
        match held.error {
            Some(error) => self.write(
                out,
                &Envelope::answer_failed(&self.program, value, &held.notes, &error),
            ),
            None => self.write(out, &Envelope::answer(&self.program, value, &held.notes)),
        }
    }

    /// End the command. Under a structured format, if a failure was said and
    /// no answer carried it, the document that carries it as its `error`,
    /// with no value. Under
    /// text the failure was said already, and nothing is written.
    pub fn close(&self, out: &mut dyn Write) -> io::Result<()> {
        if self.format == Format::Text {
            return Ok(());
        }
        let held = std::mem::take(&mut *self.held.lock().unwrap_or_else(PoisonError::into_inner));
        match held.error {
            Some(error) => self.write(out, &Envelope::failure(&self.program, &held.notes, &error)),
            None => Ok(()),
        }
    }

    fn write(&self, out: &mut dyn Write, document: &impl Serialize) -> io::Result<()> {
        if self.stream {
            presentation::write_json_line(out, document)
        } else {
            presentation::write_json(out, document)
        }
    }

    /// A failure's line: its cause's, a bug at `FATAL` tagged `bug` (a
    /// defect leaves the program unable to trust its own state, which is
    /// what `FATAL` says; `ERROR` is a failure of the work), each refusal a
    /// child after the cause's own.
    fn failure(&self, failure: &Failure) -> Line {
        let mut line = self
            .catalog
            .line(&self.program, &*failure.cause, &self.docs);
        if failure.is_bug() {
            line.level = Severity::Fatal;
            line.tags.push(BUG_TAG.to_string());
        }
        line.children.extend(
            failure
                .refusals
                .iter()
                .map(|refusal| self.catalog.child(&**refusal)),
        );
        self.stamped(line, Some(failure.exit), failure.backtrace.as_deref())
    }

    /// `line` with what only a voice knows: its occurrence, its trace, the
    /// exit the command ends with and, for a bug, the report; sealed.
    fn stamped(&self, mut line: Line, exit: Option<Exit>, backtrace: Option<&str>) -> Line {
        line.id = self.mint.as_ref().map(|mint| mint.occurrence());
        let mut ext = std::mem::take(&mut line.ext);
        if let Some(exit) = exit {
            ext = ext.with_exit(exit.code(false));
        }
        if let Some(trace) = &self.trace {
            ext = ext.with_trace(trace);
        }
        if line.level == Severity::Fatal {
            ext = ext.with_bug(self.bug(backtrace.unwrap_or_default()));
        }
        line.ext = ext;
        line.seal()
    }

    /// The report of a defect: what the program said of itself, where it
    /// runs and `backtrace`.
    fn bug(&self, backtrace: &str) -> Bug {
        let unknown = || "unknown".to_string();
        let info = self.bug_info.clone();
        Bug {
            version: info.as_ref().map_or_else(unknown, |i| i.version.clone()),
            build: info.as_ref().map_or_else(unknown, |i| i.build.clone()),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            toolchain: info.map_or_else(unknown, |i| i.toolchain),
            backtrace: backtrace.to_string(),
        }
    }
}

#[cfg(test)]
#[path = "voice.test.rs"]
mod tests;
