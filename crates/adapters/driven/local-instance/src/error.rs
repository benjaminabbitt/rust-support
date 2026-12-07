//! Why the instance's files could not be named, the lock not taken or the
//! record not published; and this crate's catalog.

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};

/// Why the files of an instance cannot be had.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum InstanceError {
    /// A file name that holds a separator, is empty, or is `.` or `..`.
    BadName { name: String },
    /// The lock and the record are given the one name.
    SameName { name: String },
    /// The directory is not an absolute path.
    RelativeDir { dir: String },
    /// The record could not be written (its directory made private, its
    /// atomic write).
    Publish { path: String, ext_err_txt: String },
    /// The record file's mode is wider than `0600` (`mode`: its permission
    /// bits in octal, as `ls` and `chmod` write them): not a file this
    /// instance's owner alone could have written, so it is not read.
    RecordFileMode { path: String, mode: String },
    /// The record's directory's mode is wider than `0700` (`mode`: octal):
    /// others could have replaced the record, so it is not read.
    RecordDirMode { path: String, mode: String },
}

/// Why the single-instance lock was not taken.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unheld {
    /// Another process held it for the whole wait: another instance serves,
    /// or is starting, or is stopping.
    Held { lock: String },
    /// It could not be taken at all (its directory or its file cannot be
    /// made or locked): no instance can start here until that changes.
    Failed { lock: String, ext_err_txt: String },
}

impl fmt::Display for InstanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for InstanceError {}

impl Diagnostic for InstanceError {
    fn code(&self) -> &str {
        match self {
            InstanceError::BadName { .. } => coded_diagnostic::code!("bad-name"),
            InstanceError::SameName { .. } => coded_diagnostic::code!("same-name"),
            InstanceError::RelativeDir { .. } => coded_diagnostic::code!("relative-dir"),
            InstanceError::Publish { .. } => coded_diagnostic::code!("publish"),
            InstanceError::RecordFileMode { .. } => {
                coded_diagnostic::code!("record-file-mode")
            }
            InstanceError::RecordDirMode { .. } => coded_diagnostic::code!("record-dir-mode"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            InstanceError::BadName { name } | InstanceError::SameName { name } => {
                vec![("name", name.as_str().into())]
            }
            InstanceError::RelativeDir { dir } => vec![("dir", dir.as_str().into())],
            InstanceError::Publish { path, ext_err_txt } => vec![
                ("path", path.as_str().into()),
                ("ext_err_txt", ext_err_txt.as_str().into()),
            ],
            InstanceError::RecordFileMode { path, mode }
            | InstanceError::RecordDirMode { path, mode } => vec![
                ("path", path.as_str().into()),
                ("mode", mode.as_str().into()),
            ],
        }
    }
}

impl fmt::Display for Unheld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for Unheld {}

impl Diagnostic for Unheld {
    fn code(&self) -> &str {
        match self {
            Unheld::Held { .. } => coded_diagnostic::code!("held"),
            Unheld::Failed { .. } => coded_diagnostic::code!("failed"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Unheld::Held { lock } => vec![("lock", lock.as_str().into())],
            Unheld::Failed { lock, ext_err_txt } => vec![
                ("lock", lock.as_str().into()),
                ("ext_err_txt", ext_err_txt.as_str().into()),
            ],
        }
    }
}

/// This crate's en-US messages, its name first: what an edge's catalog
/// embeds to render its diagnostics. The text of `locales/en-US/messages.ftl`,
/// its ids under the crate's package name (`coded_diagnostic::build`).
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

/// One value of every error this crate defines, for the catalog test.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    let lock = || "/home/u/.demo/run/instance.lock".to_string();
    vec![
        Box::new(InstanceError::BadName {
            name: "../instance.lock".to_string(),
        }),
        Box::new(InstanceError::SameName {
            name: "instance".to_string(),
        }),
        Box::new(InstanceError::RelativeDir {
            dir: "run/demo".to_string(),
        }),
        Box::new(InstanceError::Publish {
            path: "/home/u/.demo/run/instance.record".to_string(),
            ext_err_txt: "Permission denied (os error 13)".to_string(),
        }),
        Box::new(InstanceError::RecordFileMode {
            path: "/home/u/.demo/run/instance.record".to_string(),
            mode: "644".to_string(),
        }),
        Box::new(InstanceError::RecordDirMode {
            path: "/home/u/.demo/run".to_string(),
            mode: "755".to_string(),
        }),
        Box::new(Unheld::Held { lock: lock() }),
        Box::new(Unheld::Failed {
            lock: lock(),
            ext_err_txt: "Not a directory (os error 20)".to_string(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
