//! The fixtures and checks every form's crate runs its form through, so each
//! format is held to the same load, edit and write-back (test support).
//!
//! - **A versioned kind** at versions 1 to 3 ([`registry`], [`layout`]): `a`
//!   is renamed `b`, then `c`, and `tags` added; each version has a `server`
//!   with a `port`. The renames are the steps' own edits, so a write-back
//!   keeps the key's place and comments. The stamp is the root key
//!   [`STAMP`](crate::STAMP); the types' field is named as it is, since
//!   serde takes no constant for a field's name.
//! - **A file this program does not own** ([`Package`]): a `version`, a
//!   `settings.port`, and a field serde skips; every other key is no
//!   type's, and must survive every edit untouched.
//!
//! A form's crate writes each fixture in its format, with comments where
//! the format has them and keys no type models at the top and nested, and
//! gives the bytes each check must produce.

use std::any::Any;
use std::path::Path;

use file_system::{Fs, Perms, Rooted};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tidemark::Registry;

use crate::Created;
use crate::{
    backup_path, create, load, save, to_value, Changed, DocPath, Edit, FilesError, Layout, Loader,
    PreservesLayout, Saved, Value, Writer,
};

/// A form's reads over text a test holds: the text as a stream
/// ([`Loader::read`]), and what comes out of it.
pub trait TextLoader: Loader {
    /// `text` as a tree.
    ///
    /// # Errors
    /// [`Loader::read`]'s.
    fn tree_of_text(&self, text: &str) -> Result<Value, FilesError> {
        Ok(self.read(&mut text.as_bytes())?.tree().clone())
    }

    /// `text` as a `T`.
    ///
    /// # Errors
    /// [`Loader::read`]'s and [`Loader::typed`]'s.
    fn typed_text<T: DeserializeOwned + Any>(&self, text: &str) -> Result<T, FilesError> {
        self.typed(&self.read(&mut text.as_bytes())?)
    }
}

impl<F: Loader> TextLoader for F {}

/// A form's writes over text a test holds.
pub trait TextWriter: Writer {
    /// `text` with `edits` made, as text.
    ///
    /// # Errors
    /// [`Loader::read`]'s and [`Writer::apply`]'s.
    fn apply_text(&self, text: &str, edits: &[Edit]) -> Result<String, FilesError> {
        let source = self.read(&mut text.as_bytes())?;
        let mut out = Vec::new();
        self.apply(&source, edits, &mut out)?;
        Ok(String::from_utf8(out).expect("a form writes the text of what it read"))
    }

    /// `object` as the text to replace `text`, which was read as a `T`:
    /// the old object diffed against `object`, fitted to the text's tree,
    /// applied, and the result checked to read as that tree: the write of
    /// a layout with no version.
    ///
    /// # Errors
    /// [`Loader::read`]'s, [`Loader::typed`]'s, [`to_value`]'s,
    /// [`Writer::apply`]'s and [`FilesError::NotRoundTrip`].
    fn write_back_text<T: Serialize + DeserializeOwned + Any>(
        &self,
        text: &str,
        object: &T,
    ) -> Result<String, FilesError>
    where
        Self: Sized,
    {
        let source = self.read(&mut text.as_bytes())?;
        let old = to_value(&self.typed::<T>(&source)?)?;
        let new = to_value(object)?;
        let edits = crate::edit::diff(&old, &new);
        let edited = crate::format::edit_source(self, &source, &new, edits)?;
        Ok(edited.text().to_string())
    }
}

impl<F: Writer> TextWriter for F {}

/// The `server` of every version: its `port`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Server {
    pub port: u16,
}

/// Version 1: `a`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ConfigV1 {
    pub tidemark: u32,
    pub a: i64,
    pub server: Server,
}

/// Version 2: `a` renamed `b`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ConfigV2 {
    pub tidemark: u32,
    pub b: i64,
    pub server: Server,
}

/// Version 3, the current: `b` renamed `c`, and `tags`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ConfigV3 {
    pub tidemark: u32,
    pub c: i64,
    pub server: Server,
    pub tags: Vec<String>,
}

impl From<ConfigV1> for ConfigV2 {
    fn from(old: ConfigV1) -> ConfigV2 {
        ConfigV2 {
            tidemark: 2,
            b: old.a,
            server: old.server,
        }
    }
}

impl From<ConfigV2> for ConfigV3 {
    fn from(old: ConfigV2) -> ConfigV3 {
        ConfigV3 {
            tidemark: 3,
            c: old.b,
            server: old.server,
            tags: vec!["migrated".into()],
        }
    }
}

impl From<ConfigV3> for ConfigV2 {
    fn from(new: ConfigV3) -> ConfigV2 {
        ConfigV2 {
            tidemark: 2,
            b: new.c,
            server: new.server,
        }
    }
}

/// Versions 1 to 3, and back from 3.
///
/// # Panics
/// Never: the steps line up.
pub fn registry() -> Registry<ConfigV3> {
    Registry::builder(1, 3)
        .forward::<ConfigV1, ConfigV2>(1)
        .forward::<ConfigV2, ConfigV3>(2)
        .back::<ConfigV3, ConfigV2>(3)
        .build()
        .unwrap()
}

fn rename(from: &str, to: &str) -> Edit {
    Edit::Rename {
        from: DocPath::key(from),
        to: to.into(),
    }
}

/// The three versions' types, in `format`, and the steps' renames.
pub fn layout<F: Loader>(format: F) -> Layout<F> {
    Layout::new(format)
        .at::<ConfigV1>(1)
        .at::<ConfigV2>(2)
        .at::<ConfigV3>(3)
        .step_edits(1, vec![rename("a", "b")])
        .step_edits(2, vec![rename("b", "c")])
}

/// A filesystem re-rooted under a temporary directory of its own.
///
/// # Panics
/// When the directory cannot be made.
pub fn temp_fs() -> Rooted {
    Rooted::temp().unwrap()
}

/// Write `text` at `path`.
///
/// # Panics
/// When it cannot be written.
pub fn put(fs: &Rooted, path: &str, text: &str) {
    fs.write_atomic(
        Path::new(path),
        text.as_bytes(),
        Perms::Exact(os::Mode::PRIVATE_FILE),
    )
    .unwrap();
}

/// The text at `path`.
///
/// # Panics
/// When it cannot be read.
pub fn read(fs: &Rooted, path: &str) -> String {
    fs.read_to_string(Path::new(path)).unwrap()
}

/// `text`, a version-1 file in `format` at `file` holding `a` 5 and
/// `server.port` 80, loads as version 1's type and migrates in memory to
/// the current one, and nothing is written.
///
/// # Panics
/// When it does not.
// The check is the assertions: its body removed, the form it checks is
// still right, so no test of this crate can tell.
#[cfg_attr(test, mutants::skip)]
pub fn loads_and_migrates_in_memory<F: Loader>(format: F, text: &str, file: &str) {
    let fs = temp_fs();
    put(&fs, file, text);
    let loaded = load(&fs, Path::new(file), &layout(format), &registry()).unwrap();
    assert_eq!(loaded.applied(), [1, 2]);
    assert_eq!(
        &loaded.object,
        &ConfigV3 {
            tidemark: 3,
            c: 5,
            server: Server { port: 80 },
            tags: vec!["migrated".into()]
        }
    );
    assert_eq!(loaded.path(), Some(Path::new(file)));
    assert_eq!(read(&fs, file), text);
    assert!(!fs.exists(&backup_path(Path::new(file), 1)).unwrap());
}

/// `text`, as for [`loads_and_migrates_in_memory`], is written back as
/// `expected` (the stamp 3, `a` renamed `c` in its place with its comments,
/// `tags` added, every other byte kept) after its bytes are copied to the
/// backup, and then loads as current through no step.
///
/// # Panics
/// When it is not.
// As loads_and_migrates_in_memory: the check is the assertions.
#[cfg_attr(test, mutants::skip)]
pub fn writes_back_with_a_backup_first<F: PreservesLayout>(
    format: F,
    text: &str,
    file: &str,
    expected: &str,
) {
    let fs = temp_fs();
    put(&fs, file, text);
    let path = Path::new(file);
    let layout = layout(format);
    let loaded = load(&fs, path, &layout, &registry()).unwrap();
    let written = save(&fs, path, &layout, &loaded, &registry()).unwrap();
    let backup = backup_path(path, 1);
    assert_eq!(
        written,
        Saved::Replaced {
            backup: Some(backup.clone()),
            others: Vec::new(),
        }
    );
    assert_eq!(fs.read_to_string(&backup).unwrap(), text);
    assert_eq!(read(&fs, file), expected);
    let again = load(&fs, path, &layout, &registry()).unwrap();
    assert!(!again.migrated());
    assert_eq!(again.object, loaded.object);
}

/// A file another tool owns, as far as a program reading its version and
/// one setting cares: every other key is no type's.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Package {
    pub version: String,
    pub settings: Settings,
    /// Never read nor written: a key the file holds under this name is as
    /// unmodelled as any other.
    #[serde(skip)]
    pub notes: Option<String>,
}

/// [`Package`]'s `settings`: its `port`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Settings {
    pub port: u16,
}

/// `text`, a [`Package`] in `format` with keys no type models (at the top,
/// in `settings`, and `notes`, which the type skips), loaded and saved
/// unchanged, is the same bytes (and [`Changed::No`]).
///
/// # Panics
/// When it is not.
// As loads_and_migrates_in_memory: the check is the assertions.
#[cfg_attr(test, mutants::skip)]
pub fn an_unchanged_object_writes_the_same_bytes<F: PreservesLayout>(
    format: F,
    text: &str,
    file: &str,
) {
    let fs = temp_fs();
    put(&fs, file, text);
    let (layout, registry) = Layout::unversioned::<Package>(format);
    let opened = load(&fs, Path::new(file), &layout, &registry).unwrap();
    let mut out = Vec::new();
    assert_eq!(layout.write(&opened, &mut out, &registry), Ok(Changed::No));
    assert_eq!(out, text.as_bytes());
    assert_eq!(
        save(&fs, Path::new(file), &layout, &opened, &registry),
        Ok(Saved::Unchanged)
    );
    assert_eq!(read(&fs, file), text);
}

/// `text`, as for [`an_unchanged_object_writes_the_same_bytes`] with
/// `version` 1.0.0 and `settings.port` 80, saved with `version` 2.0.0 and
/// `settings.port` 8080, is `expected`: those two values changed, no stamp
/// read or written, every unmodelled neighbour untouched.
///
/// # Panics
/// When it is not.
// As loads_and_migrates_in_memory: the check is the assertions.
#[cfg_attr(test, mutants::skip)]
pub fn an_edit_leaves_unmodelled_neighbours<F: PreservesLayout>(
    format: F,
    text: &str,
    file: &str,
    expected: &str,
) {
    let fs = temp_fs();
    put(&fs, file, text);
    let (layout, registry) = Layout::unversioned::<Package>(format);
    let mut opened = load(&fs, Path::new(file), &layout, &registry).unwrap();
    assert_eq!(opened.object.version, "1.0.0");
    assert_eq!(opened.object.settings.port, 80);
    opened.object.version = "2.0.0".into();
    opened.object.settings.port = 8080;
    assert_eq!(
        save(&fs, Path::new(file), &layout, &opened, &registry),
        Ok(Saved::Replaced {
            backup: None,
            others: Vec::new()
        })
    );
    assert_eq!(read(&fs, file), expected);
    let mut before = layout.format().tree_of_text(text).unwrap();
    crate::edit::apply(
        &mut before,
        &[
            Edit::Set {
                path: DocPath::key("version"),
                value: crate::Value::Str("2.0.0".into()),
            },
            Edit::Set {
                path: DocPath::key("settings").child_key("port"),
                value: crate::Value::Int(8080),
            },
        ],
    )
    .unwrap();
    assert!(layout
        .format()
        .tree_of_text(expected)
        .unwrap()
        .same(&before));
}

/// `text`, holding `settings.port` and `other`, both with keys no type
/// models: `settings.port` renamed `listen` in its place is `renamed`, and
/// moved to `other.port` is `moved`, every sibling kept.
///
/// # Panics
/// When it is not.
// As loads_and_migrates_in_memory: the check is the assertions.
#[cfg_attr(test, mutants::skip)]
pub fn a_rename_or_a_move_keeps_unmodelled_siblings<F: PreservesLayout>(
    format: F,
    text: &str,
    renamed: &str,
    moved: &str,
) {
    let port = DocPath::key("settings").child_key("port");
    let rename = Edit::Rename {
        from: port.clone(),
        to: "listen".into(),
    };
    assert_eq!(format.apply_text(text, &[rename]).unwrap(), renamed);
    let to = DocPath::key("other").child_key("port");
    let moved_edit = Edit::Move { from: port, to };
    assert_eq!(format.apply_text(text, &[moved_edit]).unwrap(), moved);
}

/// A new document in `format`, at `file`: a version-3 object made through
/// [`create`] is `expected` (the stamp 3 first, as the object keeps it, then
/// its keys in order); the stream write ([`Layout::create`]) gives the same
/// bytes; the file loads back, through the same layout, as the object at the
/// current version through no step; no sibling is left; and a second create
/// is refused and leaves the file as it is.
///
/// # Panics
/// When it does not.
// As loads_and_migrates_in_memory: the check is the assertions.
#[cfg_attr(test, mutants::skip)]
pub fn creates_a_current_document_that_loads_back<F: Writer>(
    format: F,
    file: &str,
    expected: &str,
) {
    let fs = temp_fs();
    let layout = layout(format);
    let object = ConfigV3 {
        tidemark: 3,
        c: 5,
        server: Server { port: 80 },
        tags: vec!["x".into(), "y".into()],
    };
    let path = Path::new(file);
    assert_eq!(
        create(&fs, path, &layout, &object, &registry()),
        Ok(Created { others: Vec::new() })
    );
    assert_eq!(read(&fs, file), expected);
    let mut stream = Vec::new();
    layout.create(&object, &mut stream, &registry()).unwrap();
    assert_eq!(stream, expected.as_bytes());
    let loaded = load(&fs, path, &layout, &registry()).unwrap();
    assert_eq!(loaded.from(), 3);
    assert!(!loaded.migrated());
    assert_eq!(loaded.object, object);
    assert_eq!(
        create(&fs, path, &layout, &object, &registry()),
        Err(FilesError::Exists { path: file.into() })
    );
    assert_eq!(read(&fs, file), expected);
    assert_eq!(fs.read_dir(Path::new("/")).unwrap().len(), 1);
}

/// A new [`Package`] in `format`, which has no stamp (a file another tool
/// owns): created through a layout with no version, it is `expected` and
/// loads back as the object.
///
/// # Panics
/// When it does not.
// As loads_and_migrates_in_memory: the check is the assertions.
#[cfg_attr(test, mutants::skip)]
pub fn creates_an_unversioned_document_that_loads_back<F: Writer>(
    format: F,
    file: &str,
    expected: &str,
) {
    let fs = temp_fs();
    let (layout, registry) = Layout::unversioned::<Package>(format);
    let object = Package {
        version: "1.0.0".into(),
        settings: Settings { port: 80 },
        notes: None,
    };
    create(&fs, Path::new(file), &layout, &object, &registry).unwrap();
    assert_eq!(read(&fs, file), expected);
    let loaded = load(&fs, Path::new(file), &layout, &registry).unwrap();
    assert_eq!(loaded.object, object);
}
