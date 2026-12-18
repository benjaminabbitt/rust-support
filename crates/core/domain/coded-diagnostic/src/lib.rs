//! Localizable errors.
//!
//! Every error in the crates built on this one, libraries and programs
//! alike, implements [`Diagnostic`]: a stable [`code`] that names the
//! message, and the [`args`] the message fills in. Whoever shows the error
//! renders it in the reader's language by looking the code up in a Fluent
//! catalog and passing the args by name. A library renders nothing; it ships
//! an en-US catalog per crate, which each crate with codes exports, embedded,
//! as `EN_US`: the crate's name and the catalog's text
//! (`file_system::EN_US`, `presentation::EN_US`, ...). A dependent adds
//! those to its own catalog to render their diagnostics; [`catalog::check`]
//! is each crate's test that its catalog and its errors agree. An error's
//! `Display` is its code then its args, never English:
//! [`display`] writes it, for logs; English is rendered only where
//! the error is shown, from a catalog keyed by the code.
//!
//! No crate writes its own name in its codes or its catalog: the build reads
//! it from the package (`CARGO_PKG_NAME`), so a renamed crate's codes and
//! catalog follow with no other edit. A code is written [`code!`]`("too-new")`,
//! the crate's name and a dash prefixed at compile time. The catalog's
//! source, `<crate>/locales/en-US/messages.ftl`, names each message by
//! that suffix alone; the crate's build script (`build::catalogs`, behind the
//! `build` feature) writes it to `OUT_DIR` as `en-US.ftl` with every id, and
//! every reference to one, prefixed ([`catalog::prefixed`]):
//!
//! ```ignore
//! // build.rs, coded-diagnostic a build-dependency with feature "build":
//! fn main() {
//!     coded_diagnostic::build::catalogs();
//! }
//!
//! // lib.rs:
//! pub const EN_US: (&str, &str) = (
//!     env!("CARGO_PKG_NAME"),
//!     include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
//! );
//! // Every locale's catalog, from the table the build writes beside them:
//! pub const LOCALES: (&str, &[(&str, &str)]) = (
//!     env!("CARGO_PKG_NAME"),
//!     include!(concat!(env!("OUT_DIR"), "/locales.rs")),
//! );
//! ```
//!
//! `LOCALES` lists every `locales/<locale>/messages.ftl` the crate has, so
//! a locale added there is offered with no other edit; a renderer
//! (presentation's `Catalog::for_locale`) takes it from there. Only
//! en-US ships today.
//!
//! Beside `EN_US` a crate exports `DOCS` ([`Docs`]): where its codes are
//! documented, one generated page a crate (`docs/diagnostics/<crate>.md`,
//! [`catalog::page`], a `## <code>` section each, kept current by the
//! crate's own test through [`catalog::check_page`]; `just
//! regen-diagnostic-pages` writes them) and an anchor for each code.
//! [`url_for`] gives where a diagnostic is documented: its own [`url`], else
//! its crate's. A diagnostic also answers, by default, a [`severity`]
//! ([`Severity::Error`]), [`related`] diagnostics, [`tags`] in tagma's
//! spelling (checked by tagma's own parser) and an [`identity`] (the args
//! that make it the same problem across runs); each default says nothing.
//!
//! The rules:
//!
//! - **A code is stable and never reused.** It is kebab-case, starts with the
//!   crate's name (`my-crate-too-new`, written `code!("too-new")` in
//!   my-crate), and is a valid Fluent message id. A code whose meaning
//!   changes gets a new code.
//! - **Args carry data, never English.** Numbers, ids, paths and the text
//!   that was read are args; a phrase a person reads is the catalog's. A
//!   wrapped cause is [`Arg::Nested`], rendered by the renderer in its turn;
//!   several errors that happened one after another (a failure, then the
//!   failure of its cleanup) are [`Arg::List`], in the order they happened,
//!   each rendered in its turn.
//! - **Every code has a message,** in every shipped locale, using exactly the
//!   args the error gives.
//!
//! A program's own errors implement [`Diagnostic`] the same way, with codes
//! starting with the program's name. Where a library's error carries its
//! caller's error (a migration step's, a decoder's) it holds it as a
//! [`Report`]: the code and args captured, so the error stays `Clone` and
//! `Eq`.
//!
//! A code and an arg's name are borrowed from the error that holds them,
//! never `'static`: an error whose codes are known when it is compiled
//! answers literals (`fn code(&self) -> &str` implements the
//! trait), and one that carries what another process answered (a
//! [`Report`] of a child's code) holds the text it answers, freed with it.
//!
//! [`code`]: Diagnostic::code
//! [`url`]: Diagnostic::url
//! [`severity`]: Diagnostic::severity
//! [`related`]: Diagnostic::related
//! [`tags`]: Diagnostic::tags
//! [`identity`]: Diagnostic::identity
//! [`args`]: Diagnostic::args

use std::borrow::Cow;
use std::fmt;

#[cfg(feature = "build")]
pub mod build;
pub mod catalog;
mod docs;
mod prefix;
mod severity;

pub use docs::{url_for, Docs};
pub use severity::Severity;

/// A code of the crate this is written in: its package name
/// (`CARGO_PKG_NAME`), a dash and `suffix`, as one `&'static str` literal,
/// so it serves in a `const` and in `concat!`. The name is read when the
/// calling crate compiles: a renamed crate's codes follow it, and no code
/// spells its crate's name.
///
/// ```
/// use coded_diagnostic::code;
///
/// const TOO_NEW: &str = code!("too-new");
/// assert_eq!(TOO_NEW, concat!(env!("CARGO_PKG_NAME"), "-too-new"));
/// assert_eq!(concat!(code!("gap"), " from=1"), format!("{}-gap from=1", env!("CARGO_PKG_NAME")));
/// ```
#[macro_export]
macro_rules! code {
    ($suffix:literal) => {
        concat!(env!("CARGO_PKG_NAME"), "-", $suffix)
    };
}

/// An error a person may read: a stable code and its named data. `Display`
/// is the code then the args ([`display`]), never English.
pub trait Diagnostic: fmt::Debug + fmt::Display {
    /// The message id: kebab-case, starting with the crate's name, never
    /// reused.
    fn code(&self) -> &str;

    /// The message's arguments, by name. The same names every time for a
    /// given code.
    fn args(&self) -> Vec<(&str, Arg)>;

    /// How serious it is: an error unless it says otherwise.
    fn severity(&self) -> Severity {
        Severity::Error
    }

    /// Where this one is documented, when it is not where its crate's
    /// [`Docs`] puts it; `None` leaves that to the crate's.
    fn url(&self) -> Option<String> {
        None
    }

    /// Other diagnostics that go with this one (each held as it is, and
    /// checked as a nested cause is).
    fn related(&self) -> Vec<&dyn Diagnostic> {
        Vec::new()
    }

    /// Tags in tagma's spelling (`(namespace:)key(=value)`, e.g.
    /// `deprecated`), for a query to select it by; [`catalog::check`] holds
    /// each to tagma's own parser.
    fn tags(&self) -> Vec<&str> {
        Vec::new()
    }

    /// The names of the args that make this "the same problem" across runs
    /// (the fingerprint's input); `None`, the default, has no fingerprint.
    fn identity(&self) -> Option<Vec<&str>> {
        None
    }
}

/// What cannot fail has nothing to say: for a domain that never rejects,
/// say.
impl Diagnostic for std::convert::Infallible {
    fn code(&self) -> &str {
        match *self {}
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match *self {}
    }
}

/// One argument to a message.
#[derive(Debug)]
pub enum Arg {
    Int(i64),
    /// A count, a length, a sequence number: anything that may exceed
    /// `i64`.
    Uint(u64),
    /// An id, a path, a key or the text that was read: never prose to
    /// translate.
    Str(String),
    /// A wrapped cause, rendered in its own right.
    Nested(Box<dyn Diagnostic>),
    /// Several errors, in the order they happened (the first the one that
    /// started it), each a diagnostic rendered in its own right, as a
    /// [`Nested`](Arg::Nested) cause is. Never a single error and the one
    /// before it: every error that happened, none replacing another.
    List(Vec<Box<dyn Diagnostic>>),
}

impl Arg {
    /// A wrapped cause, cloned into the arg.
    pub fn nested<D: Diagnostic + Clone + 'static>(cause: &D) -> Arg {
        Arg::Nested(Box::new(cause.clone()))
    }

    /// Several errors, cloned into the arg in the order given.
    pub fn list<D: Diagnostic + Clone + 'static>(errors: &[D]) -> Arg {
        Arg::List(
            errors
                .iter()
                .map(|e| Box::new(e.clone()) as Box<dyn Diagnostic>)
                .collect(),
        )
    }
}

macro_rules! from_int {
    ($variant:ident, $wide:ty: $($t:ty),*) => {
        $(impl From<$t> for Arg {
            fn from(n: $t) -> Arg {
                Arg::$variant(<$wide>::from(n))
            }
        })*
    };
}

from_int!(Int, i64: i8, i16, i32, i64);
from_int!(Uint, u64: u8, u16, u32, u64);

impl From<usize> for Arg {
    fn from(n: usize) -> Arg {
        Arg::Uint(n as u64)
    }
}

impl From<String> for Arg {
    fn from(s: String) -> Arg {
        Arg::Str(s)
    }
}

impl From<&str> for Arg {
    fn from(s: &str) -> Arg {
        Arg::Str(s.to_string())
    }
}

impl From<char> for Arg {
    fn from(c: char) -> Arg {
        Arg::Str(c.to_string())
    }
}

/// A diagnostic captured as data: its code and its args. How a library's
/// error holds its caller's error, keeping the holder `Clone` and `Eq`. Also
/// a quick way for a program to raise one without an error type of its own:
///
/// ```
/// use coded_diagnostic::{Diagnostic, Report};
///
/// let e = Report::new("my-app-unknown-unit").arg("unit", "ogre");
/// assert_eq!(e.code(), "my-app-unknown-unit");
/// assert_eq!(e.to_string(), "my-app-unknown-unit unit=ogre");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    code: Cow<'static, str>,
    args: Vec<(Cow<'static, str>, Held)>,
    // Boxed: a Report is held in other errors' variants, and the rest of
    // what it captures would make every `Result` carrying one large.
    meta: Box<Meta>,
}

/// What a [`Report`] captures beside its code and args.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Meta {
    severity: Severity,
    url: Option<String>,
    tags: Vec<String>,
    identity: Option<Vec<String>>,
    related: Vec<Report>,
}

/// An [`Arg`], owned and comparable.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Held {
    Int(i64),
    Uint(u64),
    Str(String),
    Nested(Box<Report>),
    List(Vec<Report>),
}

impl Held {
    fn of(arg: Arg) -> Held {
        match arg {
            Arg::Int(n) => Held::Int(n),
            Arg::Uint(n) => Held::Uint(n),
            Arg::Str(s) => Held::Str(s),
            Arg::Nested(d) => Held::Nested(Box::new(Report::of(&*d))),
            Arg::List(ds) => Held::List(ds.iter().map(|d| Report::of(&**d)).collect()),
        }
    }

    fn arg(&self) -> Arg {
        match self {
            Held::Int(n) => Arg::Int(*n),
            Held::Uint(n) => Arg::Uint(*n),
            Held::Str(s) => Arg::Str(s.clone()),
            Held::Nested(r) => Arg::Nested(r.clone()),
            Held::List(rs) => Arg::List(
                rs.iter()
                    .map(|r| Box::new(r.clone()) as Box<dyn Diagnostic>)
                    .collect(),
            ),
        }
    }
}

impl Report {
    /// A diagnostic with no args yet: its code a literal, or text another
    /// process answered, held as long as the report.
    pub fn new(code: impl Into<Cow<'static, str>>) -> Report {
        Report {
            code: code.into(),
            args: Vec::new(),
            meta: Box::default(),
        }
    }

    /// Set how serious it is.
    pub fn with_severity(mut self, severity: Severity) -> Report {
        self.meta.severity = severity;
        self
    }

    /// Set where it is documented ([`Diagnostic::url`]).
    pub fn with_url(mut self, url: impl Into<String>) -> Report {
        self.meta.url = Some(url.into());
        self
    }

    /// Add a tag, in tagma's spelling ([`Diagnostic::tags`]).
    pub fn with_tag(mut self, tag: impl Into<String>) -> Report {
        self.meta.tags.push(tag.into());
        self
    }

    /// Set the names of the args that identify the problem
    /// ([`Diagnostic::identity`]).
    pub fn with_identity<I, S>(mut self, names: I) -> Report
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.meta.identity = Some(names.into_iter().map(Into::into).collect());
        self
    }

    /// Add a related diagnostic, captured with its own related ones.
    pub fn with_related(mut self, related: &dyn Diagnostic) -> Report {
        self.meta.related.push(Report::of(related));
        self
    }

    /// Add an arg, its name a literal or held text.
    pub fn arg(mut self, name: impl Into<Cow<'static, str>>, value: impl Into<Arg>) -> Report {
        self.args.push((name.into(), Held::of(value.into())));
        self
    }

    /// Capture any diagnostic, nested causes and all.
    pub fn of(d: &dyn Diagnostic) -> Report {
        Report {
            code: Cow::Owned(d.code().to_string()),
            args: d
                .args()
                .into_iter()
                .map(|(name, arg)| (Cow::Owned(name.to_string()), Held::of(arg)))
                .collect(),
            meta: Box::new(Meta {
                severity: d.severity(),
                url: d.url(),
                tags: d.tags().into_iter().map(str::to_string).collect(),
                identity: d
                    .identity()
                    .map(|names| names.into_iter().map(str::to_string).collect()),
                related: d.related().into_iter().map(Report::of).collect(),
            }),
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        display(self, f)
    }
}

/// `d` as every error displays itself: its code,
/// then ` name=value` for each arg in order, a wrapped cause as its code
/// under the arg's name and each of its own args under `<name>.<arg>`, as
/// a cause is flattened on the wire, a list in brackets under the arg's
/// name, its errors in order with `, ` between, each written as this
/// writes an error (its code then its args, a list inside it bracketed in
/// turn: `errors=[first at=3, then errors=[a, b]]`), a text value quoted
/// where it would not parse back ([`quote`]). Never English: an error's
/// `Display` calls this.
pub fn display(d: &dyn Diagnostic, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(d.code())?;
    write_args(d, "", f)
}

/// `d`'s args, each name after `prefix`.
fn write_args(d: &dyn Diagnostic, prefix: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (name, arg) in d.args() {
        match arg {
            Arg::Int(n) => write!(f, " {prefix}{name}={n}")?,
            Arg::Uint(n) => write!(f, " {prefix}{name}={n}")?,
            Arg::Str(s) => write!(f, " {prefix}{name}={}", quote(&s))?,
            Arg::Nested(cause) => write_cause(cause.as_ref(), &format!("{prefix}{name}"), f)?,
            Arg::List(errors) => {
                write!(f, " {prefix}{name}=")?;
                write_list(&errors, f)?;
            }
        }
    }
    Ok(())
}

/// A wrapped cause under the arg `name`: its code, then its args under
/// `<name>.`.
fn write_cause(cause: &dyn Diagnostic, name: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, " {name}={}", cause.code())?;
    write_args(cause, &format!("{name}."), f)
}

/// A list's errors in brackets, in order, `, ` between, each displayed in
/// its own right.
fn write_list(errors: &[Box<dyn Diagnostic>], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("[")?;
    for (i, error) in errors.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        display(error.as_ref(), f)?;
    }
    f.write_str("]")
}

/// `value` as a code-plus-args display writes it: bare,
/// unless it would not parse back (empty, holding whitespace, `=`, `"` or
/// `\`, or brackets that would read as a list: starting with `[`, or a
/// bracket left unmatched), then double-quoted with its `"` and `\`
/// backslash-escaped. Balanced brackets inside a value (`a.b[0].c`) stay
/// bare.
pub fn quote(value: &str) -> std::borrow::Cow<'_, str> {
    let ambiguous = value.is_empty()
        || value
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '=' | '"' | '\\'))
        || reads_as_a_list(value);
    if !ambiguous {
        return std::borrow::Cow::Borrowed(value);
    }
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for c in value.chars() {
        if matches!(c, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    std::borrow::Cow::Owned(quoted)
}

/// Whether `value`'s brackets would be read as a list's: it starts with
/// `[`, or a `]` closes nothing, or a `[` is never closed.
fn reads_as_a_list(value: &str) -> bool {
    if value.starts_with('[') {
        return true;
    }
    let mut depth = 0usize;
    for c in value.chars() {
        match c {
            '[' => depth += 1,
            ']' => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return true,
            },
            _ => {}
        }
    }
    depth != 0
}

impl std::error::Error for Report {}

impl Diagnostic for Report {
    fn code(&self) -> &str {
        &self.code
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        self.args
            .iter()
            .map(|(name, held)| (name.as_ref(), held.arg()))
            .collect()
    }

    fn severity(&self) -> Severity {
        self.meta.severity
    }

    fn url(&self) -> Option<String> {
        self.meta.url.clone()
    }

    fn related(&self) -> Vec<&dyn Diagnostic> {
        self.meta
            .related
            .iter()
            .map(|r| r as &dyn Diagnostic)
            .collect()
    }

    fn tags(&self) -> Vec<&str> {
        self.meta.tags.iter().map(String::as_str).collect()
    }

    fn identity(&self) -> Option<Vec<&str>> {
        self.meta
            .identity
            .as_ref()
            .map(|names| names.iter().map(String::as_str).collect())
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
