//! A kind of file as a layout, with no I/O: [`Layout::read`] takes a stream
//! and gives an [`Opened`], [`Layout::write`] takes an [`Opened`] and writes
//! the whole document to a stream. The files that hold the streams are the
//! path layer's ([`load`](crate::load), [`save`](crate::save)).

use std::any::Any;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use doc_path::DocPath;
use serde::de::DeserializeOwned;
use serde::Serialize;
use tidemark::{MigrateError, Obj, Registry, Version, UNSTAMPED};

use crate::edit::{self, Edit};
use crate::format::edit_source;
use crate::mapping::{self, Origin, SchemaVersion, Source};
use crate::stream::write_text;
use crate::{to_value, FilesError, Loader, PreservesLayout, Value, Writer};

type ReadAs<F> = fn(&F, &Source) -> Result<Obj, FilesError>;
type ProjectAs<F> = fn(&F, &Source) -> Result<Value, FilesError>;

fn read_as<F: Loader, V: DeserializeOwned + Any>(
    format: &F,
    source: &Source,
) -> Result<Obj, FilesError> {
    format.typed::<V>(source).map(|v| Box::new(v) as Obj)
}

/// The document read as a `V` and serialized: the tree of what `V` models.
fn project_as<F: Loader, V: DeserializeOwned + Serialize + Any>(
    format: &F,
    source: &Source,
) -> Result<Value, FilesError> {
    to_value(&format.typed::<V>(source)?)
}

/// How a kind of file is read: its format, where its version is (a
/// [`SchemaVersion`]), the type each version loads as, and the edits each
/// step makes that a diff cannot see (a rename, a move).
pub struct Layout<F> {
    format: F,
    mapping: Box<dyn SchemaVersion>,
    loaders: BTreeMap<Version, (ReadAs<F>, ProjectAs<F>)>,
    step_edits: BTreeMap<Version, Vec<Edit>>,
}

impl<F: std::fmt::Debug> std::fmt::Debug for Layout<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Layout")
            .field("format", &self.format)
            .field("version_at", &self.mapping.key())
            .field("versions", &self.loaders.keys().collect::<Vec<_>>())
            .field("step_edits", &self.step_edits)
            .finish()
    }
}

/// A document read through a layout: the object, at the registry's current
/// version, and what a write needs to put it back: the document as it was
/// read, the version it was at and the steps that carried it.
#[derive(Debug)]
pub struct Opened<C> {
    /// The object at the current version: what a caller changes.
    pub object: C,
    from: Version,
    to: Version,
    applied: Vec<Version>,
    source: Source,
}

impl<C> Opened<C> {
    /// The version the document was at.
    pub fn from(&self) -> Version {
        self.from
    }

    /// The version the object is at: the registry's current.
    pub fn to(&self) -> Version {
        self.to
    }

    /// The version each step that ran started from, in order.
    pub fn applied(&self) -> &[Version] {
        &self.applied
    }

    /// Whether a migration step ran (not whether the value differs).
    pub fn migrated(&self) -> bool {
        !self.applied.is_empty()
    }

    /// The document as it was read.
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// The text that was read.
    pub fn original(&self) -> &str {
        self.source.text()
    }

    /// The file it was read from; `None` for a stream.
    pub fn path(&self) -> Option<&Path> {
        self.source.origin().map(Origin::path)
    }
}

/// Whether what a write wrote differs from what was read: a caller skips a
/// write that would change nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Changed {
    /// The output is the bytes that were read.
    No,
    /// The output differs from what was read.
    Yes,
}

impl Changed {
    /// Whether the output differs.
    pub fn yes(self) -> bool {
        self == Changed::Yes
    }
}

/// What a write rendered: the document's text, and the mapping's other
/// files as they are with the version stamped (each path and its bytes).
pub(crate) struct Rendered {
    pub(crate) text: String,
    pub(crate) others: Vec<(PathBuf, Vec<u8>)>,
}

impl<F: Loader> Layout<F> {
    /// A layout in `format`, its version under the root key
    /// [`STAMP`](crate::STAMP) ([`mapping::Path::stamp`]), an unstamped file
    /// read as [`UNSTAMPED`], and no version yet.
    pub fn new(format: F) -> Layout<F> {
        Layout {
            format,
            mapping: Box::new(mapping::Path::stamp()),
            loaders: BTreeMap::new(),
            step_edits: BTreeMap::new(),
        }
    }

    /// A file edited as it is: no version read, none written, no migration.
    /// The common case of a file another tool owns (a `package.json`, a
    /// `Cargo.toml`, a `Chart.yaml`) whose one field a program changes: it
    /// reads as a `T` (version [`UNSTAMPED`], the registry's only one) and a
    /// write puts back only what changed. The registry that goes with it is
    /// returned.
    ///
    /// # Panics
    /// Never: a registry of one version has no step to disagree.
    pub fn unversioned<T: DeserializeOwned + Serialize + Any>(
        format: F,
    ) -> (Layout<F>, Registry<T>) {
        let layout = Layout::new(format)
            .version_at(|_: &Source| Ok(None))
            .at::<T>(UNSTAMPED);
        let registry = Registry::<T>::builder(UNSTAMPED, UNSTAMPED)
            .build()
            .expect("a registry of one version has no step to check");
        (layout, registry)
    }

    /// The format.
    pub fn format(&self) -> &F {
        &self.format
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

    /// Text of `version` loads as a `V`.
    #[must_use]
    pub fn at<V: DeserializeOwned + Serialize + Any>(mut self, version: Version) -> Layout<F> {
        self.loaders
            .insert(version, (read_as::<F, V>, project_as::<F, V>));
        self
    }

    /// The step from `from` also makes `edits` (paths in version `from`'s
    /// document), which a write makes before it diffs: a rename keeps
    /// the key's place and comments, where the diff would remove it and
    /// add another at the end. An edit of what the file does not hold (an
    /// optional key it lacks) is skipped.
    #[must_use]
    pub fn step_edits(mut self, from: Version, edits: Vec<Edit>) -> Layout<F> {
        self.step_edits.insert(from, edits);
        self
    }

    /// The version `doc` says it is; [`UNSTAMPED`] when it holds none.
    fn version(&self, doc: &Source) -> Result<Version, FilesError> {
        Ok(self
            .mapping
            .locate_schema_version(doc)?
            .unwrap_or(UNSTAMPED))
    }

    /// The files besides the document at `document` that hold its schema
    /// version: the path layer reads them with it.
    pub(crate) fn schema_files(&self, document: &Path) -> Vec<PathBuf> {
        self.mapping.schema_files(document)
    }

    /// The version of the document `input` holds.
    ///
    /// # Errors
    /// The stream's and the format's ([`Loader::read`]), and the
    /// [`MigrateError`]s `BadVersion` and `RootNotAMapping` as
    /// [`FilesError::Migrate`], [`FilesError::NeedsFile`] for a mapping that
    /// keeps the version in another file.
    pub fn detect(&self, input: &mut dyn Read) -> Result<Version, FilesError> {
        self.version(&self.format.read(input)?)
    }

    /// Read the document `input` holds, once, detect its version, load it
    /// as that version's type and migrate it in memory to the registry's
    /// current type. Nothing is written, and a form that cannot write reads
    /// here as any other. A mapping that keeps the version in another file
    /// ([`mapping::Sidecar`]) needs the file's origin: [`Layout::read_from`].
    ///
    /// # Errors
    /// [`Layout::detect`]'s, [`FilesError::Migrate`] for a version the
    /// registry does not read (too new, too old) or a step that fails,
    /// `NoLoader` the same way for a version the layout has no type for, and
    /// the format's [`FilesError::Parse`] for text that is not that
    /// version's type.
    pub fn read<C: Any>(
        &self,
        input: &mut dyn Read,
        registry: &Registry<C>,
    ) -> Result<Opened<C>, FilesError> {
        self.opened(self.format.read(input)?, registry)
    }

    /// [`Layout::read`] of the file `origin` names, read as `input`: its
    /// path in an error, and the mapping's other files as the path layer
    /// read them.
    ///
    /// # Errors
    /// As [`Layout::read`].
    pub fn read_from<C: Any>(
        &self,
        input: &mut dyn Read,
        origin: Origin,
        registry: &Registry<C>,
    ) -> Result<Opened<C>, FilesError> {
        self.opened(self.format.read(input)?.with_origin(origin), registry)
    }

    /// `text`, and the mapping's other files `others`, read back (the
    /// document's `origin` made to hold them): the version they say must be
    /// `current`.
    fn stamped(
        &self,
        text: &str,
        origin: Option<&Origin>,
        others: &[(PathBuf, Vec<u8>)],
        current: Version,
    ) -> Result<Source, FilesError> {
        let mut written = self.format.read(&mut text.as_bytes())?;
        if let Some(origin) = origin {
            let mut files = origin.files().clone();
            for (other, bytes) in others {
                files.insert(other.clone(), Some(bytes.clone()));
            }
            written = written.with_origin(Origin::new(origin.path(), files));
        }
        let found = self.version(&written)?;
        if found != current {
            return Err(FilesError::StampMismatch {
                format: self.format.name().to_string(),
                found,
                current,
            });
        }
        Ok(written)
    }

    fn opened<C: Any>(
        &self,
        source: Source,
        registry: &Registry<C>,
    ) -> Result<Opened<C>, FilesError> {
        let version = self.version(&source)?;
        registry
            .readable(version)
            .map_err(|cause| source.migrate_error(cause))?;
        let (read, _) = self
            .loaders
            .get(&version)
            .ok_or_else(|| source.migrate_error(MigrateError::NoLoader { version }))?;
        let object = read(&self.format, &source)?;
        let migrated = registry
            .migrate(object, version)
            .map_err(|cause| source.migrate_error(cause))?;
        Ok(Opened {
            object: migrated.object,
            from: migrated.from,
            to: migrated.to,
            applied: migrated.applied,
            source,
        })
    }
}

/// `tree` without the values at `paths`.
fn without(mut tree: Value, paths: &[DocPath]) -> Value {
    for path in paths {
        let _ = edit::apply_one(&mut tree, &Edit::Remove { path: path.clone() });
    }
    tree
}

impl<F: PreservesLayout> Layout<F> {
    /// The edits a write makes: the steps' own (those the old object
    /// holds), then the diff of the old object, so edited, against the new,
    /// the stamp's place left out of both, then the stamp's, when the
    /// version changed.
    fn edits_for<C: Serialize>(
        &self,
        opened: &Opened<C>,
    ) -> Result<(Vec<Edit>, Value), FilesError> {
        let source = &opened.source;
        let from = opened.from;
        let (_, project) = self
            .loaders
            .get(&from)
            .ok_or_else(|| source.migrate_error(MigrateError::NoLoader { version: from }))?;
        let stamps = self.mapping.restamp_paths();
        let mut old = project(&self.format, source)?;
        let mut edits = Vec::new();
        for edit in opened
            .applied
            .iter()
            .filter_map(|v| self.step_edits.get(v))
            .flatten()
        {
            if old.get(edit.path()).is_some() {
                edit::apply_one(&mut old, edit)?;
                edits.push(edit.clone());
            }
        }
        let new = to_value(&opened.object)?;
        edits.extend(edit::diff(
            &without(old, &stamps),
            &without(new.clone(), &stamps),
        ));
        if opened.migrated() {
            edits.extend(self.mapping.restamp_edits(source, opened.to)?);
        }
        Ok((edits, new))
    }

    /// The whole document `opened` is now, at `current`, as text: the
    /// steps' own edits, the diff of the object read against the object now
    /// (so a key no type models is never touched), and the version restamped
    /// where the mapping keeps it when the document was carried to a
    /// version. Checked before it is returned: it reads at the current
    /// version, and (when it differs from what was read) reads back as the
    /// object.
    pub(crate) fn render<C>(
        &self,
        opened: &Opened<C>,
        registry: &Registry<C>,
    ) -> Result<Rendered, FilesError>
    where
        C: Any + Serialize + DeserializeOwned + PartialEq,
    {
        let source = &opened.source;
        let current = registry.current();
        let format = self.format.name().to_string();
        let (edits, new) = self.edits_for(opened)?;
        let edited = edit_source(&self.format, source, &new, edits)?;
        let (text, others) = if opened.migrated() {
            (
                self.mapping.restamp_text(edited.text(), current)?,
                self.mapping.restamp_files(source, current)?,
            )
        } else {
            (edited.text().to_string(), Vec::new())
        };
        let written = self.stamped(&text, source.origin(), &others, current)?;
        if text != source.text() && self.format.typed::<C>(&written)? != opened.object {
            return Err(FilesError::NotRoundTrip { format });
        }
        Ok(Rendered { text, others })
    }

    /// Write the whole document `opened` is now to `output`, at the
    /// registry's current version: the steps' own edits
    /// ([`Layout::step_edits`]), the diff of the object read against the
    /// object now, and the version restamped where the mapping keeps it
    /// when the document was carried to a version. A document at the current
    /// version, edited, is written like any other; one unedited is written
    /// as it was read, byte for byte. Nothing is written to `output` unless
    /// the document is whole, reads at the current version and (when it
    /// differs) reads back as the object. Only a form that keeps a file's
    /// layout can be written here ([`PreservesLayout`]). The mapping's other
    /// files (a sidecar) are the path layer's: [`save`](crate::save).
    ///
    /// # Errors
    /// The writer's, [`FilesError::StampMismatch`],
    /// [`FilesError::NotRoundTrip`] and [`FilesError::Output`].
    pub fn write<C>(
        &self,
        opened: &Opened<C>,
        output: &mut dyn Write,
        registry: &Registry<C>,
    ) -> Result<Changed, FilesError>
    where
        C: Any + Serialize + DeserializeOwned + PartialEq,
    {
        let rendered = self.render(opened, registry)?;
        write_text(output, &rendered.text)?;
        Ok(if rendered.text == opened.source.text() {
            Changed::No
        } else {
            Changed::Yes
        })
    }
}

impl<F: Writer> Layout<F> {
    /// The whole document a create writes, and the mapping's other files:
    /// the form's [`Writer::blank`] document edited into `object` (every key
    /// an insert, in the object's order) and the version stamped where the
    /// mapping keeps it, at the registry's current. `path` is the file it is
    /// for, when there is one: a mapping that keeps the version in another
    /// file needs it. Checked before it is returned, as a write is.
    pub(crate) fn render_new<C>(
        &self,
        object: &C,
        path: Option<&Path>,
        registry: &Registry<C>,
    ) -> Result<Rendered, FilesError>
    where
        C: Any + Serialize + DeserializeOwned + PartialEq,
    {
        let current = registry.current();
        let mut blank = self.format.read(&mut self.format.blank().as_bytes())?;
        if let Some(path) = path {
            blank = blank.with_origin(Origin::new(path, BTreeMap::new()));
        }
        let new = to_value(object)?;
        let mut edits = edit::diff(blank.tree(), &new);
        edits.extend(self.mapping.restamp_edits(&blank, current)?);
        let edited = edit_source(&self.format, &blank, &new, edits)?;
        let mut text = self.mapping.restamp_text(edited.text(), current)?;
        // A blank document ends no line, and a file does.
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let others = self.mapping.restamp_files(&blank, current)?;
        let written = self.stamped(&text, blank.origin(), &others, current)?;
        if self.format.typed::<C>(&written)? != *object {
            return Err(FilesError::NotRoundTrip {
                format: self.format.name().to_string(),
            });
        }
        Ok(Rendered { text, others })
    }

    /// Write a new document holding `object` to `output`, stamped at the
    /// registry's current version where the mapping keeps it: the form's
    /// blank document ([`Writer::blank`]) with each of the object's keys
    /// inserted, so it reads back, through this layout, as `object` at the
    /// current version and through no step. Nothing is written to `output`
    /// unless the document is whole and reads back so; an object that
    /// carries a version other than the current (a field of its type) does
    /// not, and is refused. Any form with a writer creates, a regenerating
    /// one too. The mapping's other files (a sidecar) are the path layer's:
    /// [`create`](crate::create).
    ///
    /// # Errors
    /// The writer's, [`FilesError::NotRoundTrip`], [`FilesError::StampMismatch`],
    /// [`FilesError::NeedsFile`] for a mapping that keeps the version in
    /// another file, and [`FilesError::Output`].
    pub fn create<C>(
        &self,
        object: &C,
        output: &mut dyn Write,
        registry: &Registry<C>,
    ) -> Result<(), FilesError>
    where
        C: Any + Serialize + DeserializeOwned + PartialEq,
    {
        write_text(output, &self.render_new(object, None, registry)?.text)
    }
}

#[cfg(test)]
#[path = "layout.test.rs"]
mod tests;
