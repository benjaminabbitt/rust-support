//! Why a file does not load or write back: one code each.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic, Report};
use tidemark::{MigrateError, Version};

/// Why a file does not load, or does not write back.
#[derive(Clone, PartialEq, Debug)]
pub enum FilesError {
    /// The text is not `format`; the parser's words ride as `ext_err_txt`.
    Parse { format: String, ext_err_txt: String },
    /// The `format` document does not read (or the object does not write
    /// as one) for a reason its reader says with its own code and args (a
    /// line, a key path): `cause`.
    Document { format: String, cause: Report },
    /// The document, written as `format`, does not read back as itself.
    NotRoundTrip { format: String },
    /// The object, written, would be read as another version than the
    /// current: its type does not carry its version as the layout reads it.
    StampMismatch {
        format: String,
        found: Version,
        current: Version,
    },
    /// The input stream could not be read; the stream's own words ride as
    /// `ext_err_txt`.
    Input { ext_err_txt: String },
    /// The input stream is not UTF-8 text, which every form reads.
    NotUtf8 { ext_err_txt: String },
    /// The output stream could not be written.
    Output { ext_err_txt: String },
    /// The schema version is kept in `key`, a file beside the document, and
    /// the document is a stream with no file.
    NeedsFile { key: String },
    /// The file could not be read.
    Read { path: String, ext_err_txt: String },
    /// The file could not be replaced.
    Write { path: String, ext_err_txt: String },
    /// The file `path` is already there: a create never replaces one.
    Exists { path: String },
    /// A backup is already there: one is never overwritten.
    BackupExists { path: String },
    /// The backup could not be made; the file was not touched.
    Backup { path: String, ext_err_txt: String },
    /// The file is not the bytes that were migrated: someone wrote it
    /// since; nothing was written.
    ChangedSinceRead { path: String },
    /// The document does not migrate.
    Migrate { path: String, cause: MigrateError },
    /// An object's mapping key that is no scalar: `found` is what it is
    /// (`list`, `mapping`, `null`).
    KeyNotScalar { found: &'static str },
    /// An object with one key twice in a mapping.
    DuplicateKey { key: String },
    /// An object's own refusal to serialize, its words kept.
    Encode { ext_err_txt: String },
    /// An edit (its word, `edit`) names a place the document does not hold.
    NoSuchPath { edit: String, path: String },
    /// An edit puts a key where the document already has it.
    PathTaken { edit: String, path: String },
    /// The `format` form cannot make the edit `edit` at `path`.
    Unsupported {
        format: String,
        edit: String,
        path: String,
    },
    /// The node at `path` is the anchor `anchor`, which an alias repeats:
    /// an edit of it would change every alias too, so it is refused.
    AliasedAnchor {
        format: String,
        path: String,
        anchor: String,
    },
}

impl FilesError {
    /// [`FilesError::Parse`]: the text is not `format`, in its parser's
    /// words, `e`.
    pub fn parse(format: &str, e: impl fmt::Display) -> FilesError {
        FilesError::Parse {
            format: format.into(),
            ext_err_txt: e.to_string(),
        }
    }
}

impl fmt::Display for FilesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for FilesError {}

impl Diagnostic for FilesError {
    fn code(&self) -> &str {
        match self {
            Self::Parse { .. } => code!("parse"),
            Self::Document { .. } => code!("document"),
            Self::NotRoundTrip { .. } => code!("not-round-trip"),
            Self::StampMismatch { .. } => code!("stamp-mismatch"),
            Self::Input { .. } => code!("input"),
            Self::NotUtf8 { .. } => code!("not-utf8"),
            Self::Output { .. } => code!("output"),
            Self::NeedsFile { .. } => code!("needs-file"),
            Self::Read { .. } => code!("read"),
            Self::Write { .. } => code!("write"),
            Self::Exists { .. } => code!("exists"),
            Self::BackupExists { .. } => code!("backup-exists"),
            Self::Backup { .. } => code!("backup"),
            Self::ChangedSinceRead { .. } => code!("changed-since-read"),
            Self::Migrate { .. } => code!("migrate"),
            Self::KeyNotScalar { .. } => code!("key-not-scalar"),
            Self::DuplicateKey { .. } => code!("duplicate-key"),
            Self::Encode { .. } => code!("encode"),
            Self::NoSuchPath { .. } => code!("no-such-path"),
            Self::PathTaken { .. } => code!("path-taken"),
            Self::Unsupported { .. } => code!("unsupported"),
            Self::AliasedAnchor { .. } => code!("aliased-anchor"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let s = |v: &String| Arg::from(v.as_str());
        match self {
            Self::Parse {
                format,
                ext_err_txt,
            } => {
                vec![("format", s(format)), ("ext_err_txt", s(ext_err_txt))]
            }
            Self::Document { format, cause } => {
                vec![("format", s(format)), ("cause", Arg::nested(cause))]
            }
            Self::NotRoundTrip { format } => vec![("format", s(format))],
            Self::StampMismatch {
                format,
                found,
                current,
            } => vec![
                ("format", s(format)),
                ("found", (*found).into()),
                ("current", (*current).into()),
            ],
            Self::Input { ext_err_txt }
            | Self::NotUtf8 { ext_err_txt }
            | Self::Output { ext_err_txt }
            | Self::Encode { ext_err_txt } => vec![("ext_err_txt", s(ext_err_txt))],
            Self::NeedsFile { key } => vec![("key", s(key))],
            Self::Read { path, ext_err_txt }
            | Self::Write { path, ext_err_txt }
            | Self::Backup { path, ext_err_txt } => {
                vec![("path", s(path)), ("ext_err_txt", s(ext_err_txt))]
            }
            Self::Exists { path }
            | Self::BackupExists { path }
            | Self::ChangedSinceRead { path } => {
                vec![("path", s(path))]
            }
            Self::Migrate { path, cause } => {
                vec![("path", s(path)), ("cause", Arg::nested(cause))]
            }
            Self::KeyNotScalar { found } => vec![("found", (*found).into())],
            Self::DuplicateKey { key } => vec![("key", s(key))],
            Self::NoSuchPath { edit, path } | Self::PathTaken { edit, path } => {
                vec![("edit", s(edit)), ("path", s(path))]
            }
            Self::Unsupported { format, edit, path } => {
                vec![("format", s(format)), ("edit", s(edit)), ("path", s(path))]
            }
            Self::AliasedAnchor {
                format,
                path,
                anchor,
            } => vec![
                ("format", s(format)),
                ("path", s(path)),
                ("anchor", s(anchor)),
            ],
        }
    }
}

/// This crate's en-US messages, its name first.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// Where this crate's codes are documented: its page, an anchor to each.
pub const DOCS: (&str, coded_diagnostic::Docs) = (
    env!("CARGO_PKG_NAME"),
    coded_diagnostic::Docs::anchored(concat!(
        "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/",
        env!("CARGO_PKG_NAME"),
        ".md"
    )),
);

/// One value of every error, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    let s = |v: &str| v.to_string();
    vec![
        Box::new(FilesError::Parse {
            format: s("json"),
            ext_err_txt: s("expected value at line 1"),
        }),
        Box::new(FilesError::Document {
            format: s("demo"),
            cause: Report::new("demo-tab-indent").arg("line", 3_u32),
        }),
        Box::new(FilesError::NotRoundTrip { format: s("toml") }),
        Box::new(FilesError::StampMismatch {
            format: s("toml"),
            found: 1,
            current: 2,
        }),
        Box::new(FilesError::Input {
            ext_err_txt: s("connection reset by peer (os error 104)"),
        }),
        Box::new(FilesError::NotUtf8 {
            ext_err_txt: s("invalid utf-8 sequence of 1 bytes from index 0"),
        }),
        Box::new(FilesError::Output {
            ext_err_txt: s("broken pipe (os error 32)"),
        }),
        Box::new(FilesError::NeedsFile {
            key: s("p.version"),
        }),
        Box::new(FilesError::Read {
            path: s("/a/b"),
            ext_err_txt: s("No such file or directory (os error 2)"),
        }),
        Box::new(FilesError::Write {
            path: s("/a/b"),
            ext_err_txt: s("Permission denied (os error 13)"),
        }),
        Box::new(FilesError::Exists { path: s("/a/b") }),
        Box::new(FilesError::BackupExists {
            path: s("/a/b.pre-1"),
        }),
        Box::new(FilesError::Backup {
            path: s("/a/b.pre-1"),
            ext_err_txt: s("Permission denied (os error 13)"),
        }),
        Box::new(FilesError::ChangedSinceRead { path: s("/a/b") }),
        Box::new(FilesError::Migrate {
            path: s("/a/b"),
            cause: MigrateError::TooNew {
                found: 3,
                current: 2,
            },
        }),
        Box::new(FilesError::KeyNotScalar { found: "list" }),
        Box::new(FilesError::DuplicateKey { key: s("a") }),
        Box::new(FilesError::Encode {
            ext_err_txt: s("path contains invalid UTF-8 characters"),
        }),
        Box::new(FilesError::NoSuchPath {
            edit: s("set"),
            path: s("a.b[0]"),
        }),
        Box::new(FilesError::PathTaken {
            edit: s("rename"),
            path: s("a.c"),
        }),
        Box::new(FilesError::Unsupported {
            format: s("toml"),
            edit: s("set"),
            path: s(""),
        }),
        Box::new(FilesError::AliasedAnchor {
            format: s("yaml"),
            path: s("defaults.timeout"),
            anchor: s("defaults"),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
