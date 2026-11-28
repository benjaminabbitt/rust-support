//! Load a file through a registry, and write the migration back.

use std::any::Any;
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use doc_path::DocPath;
use file_system::{Fs, Open, Perms};
use os::Mode;
use serde::de::DeserializeOwned;
use serde::Serialize;
use tidemark::{MigrateError, Migrated, Obj, Registry, Unstamped, Version};

use crate::edit::{self, Edit};
use crate::format::edit_text;
use crate::mapping::{self, SchemaVersion, Source};
use crate::{to_value, FilesError, Loader, PreservesLayout, Value};

type ReadAs<F> = fn(&F, &str) -> Result<Obj, FilesError>;
type ProjectAs<F> = fn(&F, &str) -> Result<Value, FilesError>;

fn read_as<F: Loader, V: DeserializeOwned + Any>(
    format: &F,
    text: &str,
) -> Result<Obj, FilesError> {
    format.read::<V>(text).map(|v| Box::new(v) as Obj)
}

/// The text read as a `V` and serialized: the tree of what `V` models.
fn project_as<F: Loader, V: DeserializeOwned + Serialize + Any>(
    format: &F,
    text: &str,
) -> Result<Value, FilesError> {
    to_value(&format.read::<V>(text)?)
}

/// How a kind of file is read: its format, where its version is (a
/// [`SchemaVersion`]), the type each version loads as, and the edits each
/// step makes that a diff cannot see (a rename, a move).
pub struct Layout<F> {
    format: F,
    mapping: Box<dyn SchemaVersion>,
    unstamped: Unstamped,
    loaders: BTreeMap<Version, (ReadAs<F>, ProjectAs<F>)>,
    step_edits: BTreeMap<Version, Vec<Edit>>,
}

impl<F: std::fmt::Debug> std::fmt::Debug for Layout<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layout")
            .field("format", &self.format)
            .field("version_at", &self.mapping.key())
            .field("unstamped", &self.unstamped)
            .field("versions", &self.loaders.keys().collect::<Vec<_>>())
            .field("step_edits", &self.step_edits)
            .finish()
    }
}

impl<F: Loader> Layout<F> {
    /// A layout in `format`, its version under the root key
    /// [`STAMP`](crate::STAMP) ([`mapping::Path::stamp`]), an unstamped file
    /// refused, and no version yet.
    pub fn new(format: F) -> Layout<F> {
        Layout {
            format,
            mapping: Box::new(mapping::Path::stamp()),
            unstamped: Unstamped::Refuse,
            loaders: BTreeMap::new(),
            step_edits: BTreeMap::new(),
        }
    }

    /// The version under the root key `key` instead: shorthand for
    /// [`Layout::version_at`] a [`mapping::Path`] of that one key.
    #[must_use]
    pub fn root_key(self, key: &str) -> Layout<F> {
        self.version_at(mapping::Path::new(DocPath::key(key)))
    }

    /// The version where `mapping` says, and written back there.
    #[must_use]
    pub fn version_at(mut self, mapping: impl SchemaVersion + 'static) -> Layout<F> {
        self.mapping = Box::new(mapping);
        self
    }

    /// What a file with no version is; refused unless said.
    #[must_use]
    pub fn unstamped(mut self, unstamped: Unstamped) -> Layout<F> {
        self.unstamped = unstamped;
        self
    }

    /// Text of `version` loads as a `V`.
    #[must_use]
    pub fn at<V: DeserializeOwned + Serialize + Any>(mut self, version: Version) -> Layout<F> {
        self.loaders
            .insert(version, (read_as::<F, V>, project_as::<F, V>));
        self
    }

    /// The step from `from` also makes `edits` (paths in version `from`'s
    /// document), which a write-back makes before it diffs: a rename keeps
    /// the key's place and comments, where the diff would remove it and
    /// add another at the end. An edit of what the file does not hold (an
    /// optional key it lacks) is skipped.
    #[must_use]
    pub fn step_edits(mut self, from: Version, edits: Vec<Edit>) -> Layout<F> {
        self.step_edits.insert(from, edits);
        self
    }

    /// The version `doc` says it is, never assumed: none is
    /// [`MigrateError::NoVersion`] unless the layout reads an unstamped file
    /// as an older one.
    fn version(&self, doc: &Source<'_>) -> Result<Version, FilesError> {
        match (self.mapping.locate_schema_version(doc)?, self.unstamped) {
            (Some(version), _) => Ok(version),
            (None, Unstamped::As(version)) => Ok(version),
            (None, Unstamped::Refuse) => Err(doc.migrate_error(MigrateError::NoVersion {
                key: self.mapping.key(),
            })),
        }
    }

    /// The version of the file at `path` holding `text`, the mapping's other
    /// files read through `fs`.
    ///
    /// # Errors
    /// [`FilesError::Parse`], [`FilesError::Read`] for another file that
    /// cannot be read, and the [`MigrateError`]s `NoVersion`, `BadVersion`
    /// and `RootNotAMapping` as [`FilesError::Migrate`] naming `path`.
    pub fn detect(&self, fs: &dyn Fs, path: &Path, text: &str) -> Result<Version, FilesError> {
        let tree = self.format.tree(text)?;
        let files = read_files(fs, &self.mapping.schema_files(path))?;
        self.version(&Source {
            path,
            text,
            tree: &tree,
            files: &files,
        })
    }
}

fn migrate_error(path: &Path, cause: MigrateError) -> FilesError {
    FilesError::Migrate {
        path: path_text(path),
        cause,
    }
}

fn read_error(path: &Path, e: impl std::fmt::Display) -> FilesError {
    FilesError::Read {
        path: path_text(path),
        ext_err_txt: e.to_string(),
    }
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

/// A file read and migrated in memory: the object, and the bytes it came
/// from (and the mapping's other files'), which a write-back backs up.
#[derive(Debug)]
pub struct Loaded<C> {
    pub migrated: Migrated<C>,
    path: PathBuf,
    original: Vec<u8>,
    files: BTreeMap<PathBuf, Option<Vec<u8>>>,
}

impl<C> Loaded<C> {
    /// The file it was read from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The object at the current version.
    pub fn object(&self) -> &C {
        &self.migrated.object
    }
}

/// What a write-back did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Written {
    /// The file was current: nothing was written.
    Current,
    /// The file was replaced at the current version, its old bytes copied
    /// to `backup` first; and so was each of the mapping's other files that
    /// was there, its backup in `others`.
    Replaced {
        backup: PathBuf,
        others: Vec<PathBuf>,
    },
}

fn path_text(path: &Path) -> String {
    path.display().to_string()
}

/// Where the bytes of `path` at version `from` are kept by a write-back:
/// `<file>.pre-<from>`, beside it.
pub fn backup_path(path: &Path, from: Version) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".pre-{from}"));
    path.with_file_name(name)
}

fn utf8<'a>(path: &Path, bytes: &'a [u8]) -> Result<&'a str, FilesError> {
    std::str::from_utf8(bytes).map_err(|e| read_error(path, e))
}

/// Read `path`, detect its version, load it as that version's type and
/// migrate it in memory to the registry's current type. Nothing is written,
/// and a form that cannot write loads here as any other.
///
/// # Errors
/// [`FilesError::Read`], [`Layout::detect`]'s, [`FilesError::Migrate`] for a
/// version the registry does not read (too new, too old) or a step that
/// fails, `NoLoader` the same way for a version the layout has no type for,
/// and the format's [`FilesError::Parse`] for text that is not that version's
/// type.
pub fn load<F: Loader, C: Any>(
    fs: &dyn Fs,
    path: &Path,
    layout: &Layout<F>,
    registry: &Registry<C>,
) -> Result<Loaded<C>, FilesError> {
    let original = fs.read(path).map_err(|e| read_error(path, e))?;
    let text = utf8(path, &original)?;
    let tree = layout.format.tree(text)?;
    let files = read_files(fs, &layout.mapping.schema_files(path))?;
    let version = layout.version(&Source {
        path,
        text,
        tree: &tree,
        files: &files,
    })?;
    registry
        .readable(version)
        .map_err(|cause| migrate_error(path, cause))?;
    let (read, _) = layout
        .loaders
        .get(&version)
        .ok_or_else(|| migrate_error(path, MigrateError::NoLoader { version }))?;
    let object = read(&layout.format, text)?;
    let migrated = registry
        .migrate(object, version)
        .map_err(|cause| migrate_error(path, cause))?;
    Ok(Loaded {
        migrated,
        path: path.to_path_buf(),
        original,
        files,
    })
}

/// `tree` without the values at `paths`.
fn without(mut tree: Value, paths: &[DocPath]) -> Value {
    for path in paths {
        let _ = edit::apply_one(&mut tree, &Edit::Remove { path: path.clone() });
    }
    tree
}

/// The edits a write-back makes: the steps' own (those the old object
/// holds), then the diff of the old object, so edited, against the new, the
/// stamp's place left out of both, then the stamp's.
fn edits_for<F: Loader, C: Serialize>(
    layout: &Layout<F>,
    loaded: &Loaded<C>,
    doc: &Source<'_>,
    current: Version,
) -> Result<(Vec<Edit>, Value), FilesError> {
    let from = loaded.migrated.from;
    let (_, project) = layout
        .loaders
        .get(&from)
        .ok_or_else(|| migrate_error(&loaded.path, MigrateError::NoLoader { version: from }))?;
    let stamps = layout.mapping.restamp_paths();
    let mut old = project(&layout.format, doc.text)?;
    let mut edits = Vec::new();
    for edit in loaded
        .migrated
        .applied
        .iter()
        .filter_map(|v| layout.step_edits.get(v))
        .flatten()
    {
        if old.get(edit.path()).is_some() {
            edit::apply_one(&mut old, edit)?;
            edits.push(edit.clone());
        }
    }
    let new = to_value(loaded.object())?;
    edits.extend(edit::diff(
        &without(old, &stamps),
        &without(new.clone(), &stamps),
    ));
    edits.extend(layout.mapping.restamp_edits(doc, current)?);
    Ok((edits, new))
}

/// Replace the file `loaded` came from with its migrated object, after a
/// backup of the bytes that were read. Only what changed is written: the
/// steps' own edits ([`Layout::step_edits`]), the diff of the old object
/// against the new (so a key no type models is never touched), and the
/// version restamped where the layout's mapping keeps it. Nothing happens
/// unless the object was migrated; the file is not touched unless the
/// backup was made; a file written by someone else since the read is
/// refused; and a text that would not read back as the object, at the
/// current version, is not written. The mapping's other files (a sidecar)
/// are backed up and replaced after the file. Only a form that keeps a
/// file's layout can be written back here ([`PreservesLayout`]).
///
/// # Errors
/// The writer's, [`FilesError::StampMismatch`], [`FilesError::NotRoundTrip`],
/// [`FilesError::ChangedSinceRead`], [`FilesError::BackupExists`],
/// [`FilesError::Backup`] and [`FilesError::Write`]; on any of them before
/// the replace, the file is as it was.
pub fn write_back<F, C>(
    fs: &dyn Fs,
    layout: &Layout<F>,
    registry: &Registry<C>,
    loaded: &Loaded<C>,
) -> Result<Written, FilesError>
where
    F: PreservesLayout,
    C: Any + Serialize + DeserializeOwned + PartialEq,
{
    if !loaded.migrated.changed() {
        return Ok(Written::Current);
    }
    let path = loaded.path.as_path();
    let format = layout.format.name().to_string();
    let original = utf8(path, &loaded.original)?;
    let tree = layout.format.tree(original)?;
    let doc = Source {
        path,
        text: original,
        tree: &tree,
        files: &loaded.files,
    };
    let current = registry.current();
    let (edits, new) = edits_for(layout, loaded, &doc, current)?;
    let text = edit_text(&layout.format, original, &new, edits)?;
    let text = layout.mapping.restamp_text(&text, current)?;
    let others = layout.mapping.restamp_files(&doc, current)?;
    let mut files_now = loaded.files.clone();
    for (other, bytes) in &others {
        files_now.insert(other.clone(), Some(bytes.clone()));
    }
    let written_tree = layout.format.tree(&text)?;
    let found = layout.version(&Source {
        path,
        text: &text,
        tree: &written_tree,
        files: &files_now,
    })?;
    if found != current {
        return Err(FilesError::StampMismatch {
            format,
            found,
            current,
        });
    }
    if layout.format.read::<C>(&text)? != *loaded.object() {
        return Err(FilesError::NotRoundTrip { format });
    }
    unchanged_since_read(fs, path, &loaded.original)?;
    for (other, bytes) in &loaded.files {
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
    let from = loaded.migrated.from;
    let backup = backup_path(path, from);
    make_backup(fs, &backup, &loaded.original)?;
    let mut backups = Vec::new();
    for (other, bytes) in &loaded.files {
        if let Some(bytes) = bytes {
            let other_backup = backup_path(other, from);
            make_backup(fs, &other_backup, bytes)?;
            backups.push(other_backup);
        }
    }
    replace(fs, path, text.as_bytes())?;
    for (other, bytes) in &others {
        replace(fs, other, bytes)?;
    }
    Ok(Written::Replaced {
        backup,
        others: backups,
    })
}

/// Refuse `path` when it is no longer `bytes`.
pub(crate) fn unchanged_since_read(
    fs: &dyn Fs,
    path: &Path,
    bytes: &[u8],
) -> Result<(), FilesError> {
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
pub(crate) fn replace(fs: &dyn Fs, path: &Path, bytes: &[u8]) -> Result<(), FilesError> {
    fs.write_atomic(path, bytes, Perms::KeepOr(Mode::PRIVATE_FILE))
        .map_err(|e| FilesError::Write {
            path: path_text(path),
            ext_err_txt: e.to_string(),
        })
}

#[cfg(test)]
#[path = "files.test.rs"]
mod tests;
