//! An application's extension of a line, read through its own registry.

use std::any::Any;

use serde_json::Value;
use tidemark::{MigrateError, Migrated};

use crate::versions::{stamp, Stamp, STAMP};
use crate::{DiagExt, Versions};

/// What an application's extension (`ext.<app>`) says.
#[derive(Debug, PartialEq)]
pub enum ExtRead<E> {
    /// Read through the application's registry, migrated to its current
    /// version.
    Current(Migrated<E>),
    /// Kept as written: the registry does not read it (a newer version, or
    /// one older than it still reads) or it is not that version's shape;
    /// `why` says which.
    Raw { value: Value, why: MigrateError },
    /// The line carries no extension under that key.
    Absent,
}

/// The extension under `key` of `ext`, read through `versions`.
pub(crate) fn read_extension<E: Any>(
    ext: &DiagExt,
    key: &str,
    versions: &Versions<E>,
) -> ExtRead<E> {
    let Some(value) = ext.applications.get(key) else {
        return ExtRead::Absent;
    };
    let raw = |why| ExtRead::Raw {
        value: value.clone(),
        why,
    };
    match stamp(value) {
        Stamp::Version(version) => match versions.read(version, value) {
            Ok(read) => ExtRead::Current(read),
            Err(why) => raw(why),
        },
        Stamp::None => raw(MigrateError::NoVersion {
            key: STAMP.to_string(),
        }),
        Stamp::Bad(found) => raw(MigrateError::BadVersion {
            key: STAMP.to_string(),
            found,
        }),
    }
}

#[cfg(test)]
#[path = "extension.test.rs"]
mod tests;
