//! The path layer: the one place a file is opened, backed up or replaced.
//! [`load`] reads the file at a path through a [`Layout`], [`save`] writes
//! an [`Opened`] back to it; every format and layout concern is the
//! layout's, over streams ([`Layout::read_from`], [`Layout::write`]).

use std::any::Any;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use file_system::{Fs, Open, Perms};
use os::Mode;
use serde::de::DeserializeOwned;
use serde::Serialize;
use tidemark::{Registry, Version};

use crate::layout::Rendered;
use crate::mapping::Origin;
use crate::{FilesError, Layout, Loader, Opened, PreservesLayout, Writer};

/// What a save did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Saved {
    /// What would be written is what is there: nothing was written.
    Unchanged,
    /// The file was replaced, atomically. When the document was carried to
    /// the current version, its old bytes were first copied to `backup`
    /// (`<file>.pre-<from>`), and so was each of the mapping's other files
    /// that was there, its backup in `others`; a document already current
    /// loses no version, so none is made.
    Replaced {
        backup: Option<PathBuf>,
        others: Vec<PathBuf>,
    },
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

fn read_error(path: &Path, e: impl std::fmt::Display) -> FilesError {
    FilesError::Read {
        path: path_text(path),
        ext_err_txt: e.to_string(),
    }
}

/// `error`, from a stream that was the file at `path`, naming the file.
fn named(path: &Path, error: FilesError) -> FilesError {
    match error {
        FilesError::Input { ext_err_txt } | FilesError::NotUtf8 { ext_err_txt } => {
            FilesError::Read {
                path: path_text(path),
                ext_err_txt,
            }
        }
        other => other,
    }
}

/// Where the bytes of `path` at version `from` are kept by a save:
/// `<file>.pre-<from>`, beside it.
pub fn backup_path(path: &Path, from: Version) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".pre-{from}"));
    path.with_file_name(name)
}

/// Each of `paths` and its bytes, `None` for one that is not there.
fn read_files(
    fs: &dyn Fs,
    paths: &[PathBuf],
) -> Result<BTreeMap<PathBuf, Option<Vec<u8>>>, FilesError> {
    let mut files = BTreeMap::new();
    for path in paths {
        let bytes = match fs.read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(read_error(path, e)),
        };
        files.insert(path.clone(), bytes);
    }
    Ok(files)
}

/// Read the file at `path` through `layout`: detect its version, load it as
/// that version's type and migrate it in memory to the registry's current
/// type. The file is opened, read once and closed; nothing is written, and a
/// form that cannot write loads here as any other. A file with no version
/// is [`UNSTAMPED`](tidemark::UNSTAMPED); one edited as it is
/// ([`Layout::unversioned`]) is read as its type.
///
/// # Errors
/// [`FilesError::Read`] for a file (or a mapping's other file) that cannot
/// be read or is not UTF-8, and [`Layout::read`]'s.
pub fn load<F: Loader, C: Any>(
    fs: &dyn Fs,
    path: &Path,
    layout: &Layout<F>,
    registry: &Registry<C>,
) -> Result<Opened<C>, FilesError> {
    let mut file = fs.open(path, Open::Read).map_err(|e| read_error(path, e))?;
    let files = read_files(fs, &layout.schema_files(path))?;
    layout
        .read_from(&mut file, Origin::new(path, files), registry)
        .map_err(|e| named(path, e))
}

/// Refuse `path` when it is no longer `bytes`.
fn unchanged_since_read(fs: &dyn Fs, path: &Path, bytes: &[u8]) -> Result<(), FilesError> {
    let now = fs.read(path).map_err(|e| read_error(path, e))?;
    if now != bytes {
        return Err(FilesError::ChangedSinceRead {
            path: path_text(path),
        });
    }
    Ok(())
}

fn make_backup(fs: &dyn Fs, backup: &Path, bytes: &[u8]) -> Result<(), FilesError> {
    let failed = |e: std::io::Error| FilesError::Backup {
        path: path_text(backup),
        ext_err_txt: e.to_string(),
    };
    match fs.open(backup, Open::CreateNew(Mode::PRIVATE_FILE)) {
        Ok(mut file) => {
            file.write_all(bytes).map_err(failed)?;
            file.sync_all().map_err(failed)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(FilesError::BackupExists {
            path: path_text(backup),
        }),
        Err(e) => Err(failed(e)),
    }
}

/// Replace `path` with `bytes`, atomically, its mode kept.
fn replace(fs: &dyn Fs, path: &Path, bytes: &[u8]) -> Result<(), FilesError> {
    fs.write_atomic(path, bytes, Perms::KeepOr(Mode::PRIVATE_FILE))
        .map_err(|e| FilesError::Write {
            path: path_text(path),
            ext_err_txt: e.to_string(),
        })
}

/// Write `opened` back to the file at `path`: the whole document at the
/// registry's current version ([`Layout::write`]), replacing the file
/// atomically, a backup of the bytes that were read first when the document
/// was carried to the current version. Nothing is written when what would be
/// is what is there. A file (or a mapping's other file) written by someone
/// else since the read is refused, and so is a text that would not read back
/// as the object.
///
/// # Errors
/// [`Layout::write`]'s, [`FilesError::ChangedSinceRead`],
/// [`FilesError::BackupExists`], [`FilesError::Backup`] and
/// [`FilesError::Write`]; on any of them before the replace, the file is as
/// it was.
pub fn save<F, C>(
    fs: &dyn Fs,
    path: &Path,
    layout: &Layout<F>,
    opened: &Opened<C>,
    registry: &Registry<C>,
) -> Result<Saved, FilesError>
where
    F: PreservesLayout,
    C: Any + Serialize + DeserializeOwned + PartialEq,
{
    let Rendered { text, others } = layout.render(opened, registry)?;
    let origin = opened.source().origin();
    let files = origin.map(Origin::files);
    let others: Vec<_> = others
        .into_iter()
        .filter(|(other, bytes)| {
            files.and_then(|f| f.get(other)).and_then(Option::as_ref) != Some(bytes)
        })
        .collect();
    if text == opened.original() && others.is_empty() {
        return Ok(Saved::Unchanged);
    }
    unchanged_since_read(fs, path, opened.original().as_bytes())?;
    for (other, bytes) in files.into_iter().flatten() {
        match bytes {
            Some(bytes) => unchanged_since_read(fs, other, bytes)?,
            None if fs.exists(other).unwrap_or(false) => {
                return Err(FilesError::ChangedSinceRead {
                    path: path_text(other),
                })
            }
            None => {}
        }
    }
    let mut backup = None;
    let mut backups = Vec::new();
    if opened.migrated() {
        let from = opened.from();
        let made = backup_path(path, from);
        make_backup(fs, &made, opened.original().as_bytes())?;
        backup = Some(made);
        for (other, bytes) in files.into_iter().flatten() {
            if let Some(bytes) = bytes {
                let other_backup = backup_path(other, from);
                make_backup(fs, &other_backup, bytes)?;
                backups.push(other_backup);
            }
        }
    }
    if text != opened.original() {
        replace(fs, path, text.as_bytes())?;
    }
    for (other, bytes) in &others {
        replace(fs, other, bytes)?;
    }
    Ok(Saved::Replaced {
        backup,
        others: backups,
    })
}

/// What a create made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Created {
    /// The mapping's other files made with the document (a sidecar), the
    /// document itself not among them.
    pub others: Vec<PathBuf>,
}

/// The sibling `path` is written as before it is put in place.
fn pending_path(path: &Path) -> PathBuf {
    let mut name = std::ffi::OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(".creating");
    path.with_file_name(name)
}

fn write_error(path: &Path, e: &std::io::Error) -> FilesError {
    FilesError::Write {
        path: path_text(path),
        ext_err_txt: e.to_string(),
    }
}

/// Put `bytes` at `path`, which must not be there: written and synced to a
/// sibling first, then renamed into place only if nothing is there by then,
/// so a reader sees all of it or none, and a file made in the meantime is
/// never replaced. No sibling is left behind.
fn place_new(fs: &dyn Fs, path: &Path, bytes: &[u8]) -> Result<(), FilesError> {
    let pending = pending_path(path);
    let taken = |e: &std::io::Error| {
        (e.kind() == std::io::ErrorKind::AlreadyExists).then(|| FilesError::Exists {
            path: path_text(path),
        })
    };
    let written = (|| {
        let mut file = fs.open(&pending, Open::CreateNew(Mode::PRIVATE_FILE))?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(e) = written {
        // A sibling already there is another create under way: it is not
        // ours to remove.
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            let _ = fs.remove_file(&pending);
        }
        return Err(taken(&e).unwrap_or_else(|| write_error(path, &e)));
    }
    let placed = fs
        .rename_noreplace(&pending, path)
        .and_then(|()| path.parent().map_or(Ok(()), |dir| fs.sync_dir(dir)));
    placed.map_err(|e| {
        let _ = fs.remove_file(&pending);
        taken(&e).unwrap_or_else(|| write_error(path, &e))
    })
}

/// Create the file at `path` holding `object`, which is not there yet: the
/// whole document at the registry's current version, the version stamped
/// where the mapping keeps it ([`Layout::create`]), and each of the mapping's
/// other files (a sidecar) made with it. Each file is written whole to a
/// sibling and renamed into place only if nothing is there, so a reader sees
/// a file entire or not at all and one that is there is never replaced
/// ([`FilesError::Exists`], the file and every other it would make
/// checked before any is made). The document is put in place last: where it
/// is, the create is done. The directory must exist. A failure after the
/// first file is placed removes the files made.
///
/// # Errors
/// [`Layout::create`]'s, [`FilesError::Exists`] and [`FilesError::Write`];
/// on any of them nothing is left.
pub fn create<F, C>(
    fs: &dyn Fs,
    path: &Path,
    layout: &Layout<F>,
    object: &C,
    registry: &Registry<C>,
) -> Result<Created, FilesError>
where
    F: Writer,
    C: Any + Serialize + DeserializeOwned + PartialEq,
{
    let Rendered { text, others } = layout.render_new(object, Some(path), registry)?;
    let mut files = others;
    files.push((path.to_path_buf(), text.into_bytes()));
    for (file, _) in &files {
        if fs.exists(file).map_err(|e| read_error(file, e))? {
            return Err(FilesError::Exists {
                path: path_text(file),
            });
        }
    }
    let mut placed: Vec<&Path> = Vec::new();
    for (file, bytes) in &files {
        if let Err(e) = place_new(fs, file, bytes) {
            for made in placed {
                let _ = fs.remove_file(made);
            }
            return Err(e);
        }
        placed.push(file);
    }
    files.pop();
    Ok(Created {
        others: files.into_iter().map(|(file, _)| file).collect(),
    })
}

#[cfg(test)]
#[path = "files.test.rs"]
mod tests;
