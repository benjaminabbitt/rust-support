//! A file edited as it is: no version read, none written, no migration. The
//! common case of a file another tool owns (a `package.json`, a
//! `Cargo.toml`, a `Chart.yaml`) whose one field a program changes:
//! [`open`] reads it as a type, the caller changes the object, [`save`]
//! writes back only what changed. Stamping and migration
//! ([`Layout`](crate::Layout)) are a layer over this, never required by it.

use std::any::Any;
use std::path::{Path, PathBuf};

use file_system::Fs;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::files::{replace, unchanged_since_read};
use crate::{FilesError, Loader, PreservesLayout};

/// A file read as a `T`, and the bytes it came from.
#[derive(Clone, Debug)]
pub struct Opened<T> {
    pub object: T,
    path: PathBuf,
    original: String,
}

impl<T> Opened<T> {
    /// The file it was read from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The text that was read.
    pub fn original(&self) -> &str {
        &self.original
    }
}

/// What a save did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Saved {
    /// The object is what was read: nothing was written.
    Unchanged,
    /// The file was replaced.
    Replaced,
}

/// Read the file at `path` as a `T`. A key the type does not model is
/// ignored, and kept by a [`save`].
///
/// # Errors
/// [`FilesError::Read`], and the format's for text that is not a `T`.
pub fn open<F: Loader, T: DeserializeOwned + Any>(
    fs: &dyn Fs,
    format: &F,
    path: &Path,
) -> Result<Opened<T>, FilesError> {
    let read_error = |e: &dyn std::fmt::Display| FilesError::Read {
        path: path.display().to_string(),
        ext_err_txt: e.to_string(),
    };
    let bytes = fs.read(path).map_err(|e| read_error(&e))?;
    let original = String::from_utf8(bytes).map_err(|e| read_error(&e))?;
    let object = format.read::<T>(&original)?;
    Ok(Opened {
        object,
        path: path.to_path_buf(),
        original,
    })
}

/// Write `opened`'s object back to its file: only what changed from what
/// was read ([`Writer::write_back`](crate::Writer::write_back)), every other
/// byte kept, a key the type does not model included. No backup is made (no
/// version is lost: the text changes only where the caller changed the
/// object); a file written by someone else since the read is refused; a
/// text that would not read back as the object is not written.
///
/// # Errors
/// The writer's, [`FilesError::NotRoundTrip`],
/// [`FilesError::ChangedSinceRead`] and [`FilesError::Write`]; on any of them
/// the file is as it was.
pub fn save<F, T>(fs: &dyn Fs, format: &F, opened: &Opened<T>) -> Result<Saved, FilesError>
where
    F: PreservesLayout,
    T: Serialize + DeserializeOwned + Any + PartialEq,
{
    let text = format.write_back(&opened.original, &opened.object)?;
    if text == opened.original {
        return Ok(Saved::Unchanged);
    }
    if format.read::<T>(&text)? != opened.object {
        return Err(FilesError::NotRoundTrip {
            format: format.name().into(),
        });
    }
    unchanged_since_read(fs, &opened.path, opened.original.as_bytes())?;
    replace(fs, &opened.path, text.as_bytes())?;
    Ok(Saved::Replaced)
}

#[cfg(test)]
#[path = "document.test.rs"]
mod tests;
