use std::path::{Path, PathBuf};

use file_system::{Fs, Perms};
use serde::{Deserialize, Serialize};
use tidemark::{MigrateError, Registry, UNSTAMPED};

use super::{backup_path, create, load, save, Created, Saved};
use crate::form_check::{
    layout, loads_and_migrates_in_memory, put, read, registry, temp_fs as fs,
    writes_back_with_a_backup_first, ConfigV1, ConfigV2, ConfigV3, Server,
};
use crate::form_check::{Package, TextLoader};
use crate::json_form::{marker, Json};
use crate::mapping::{Path as AtPath, Sidecar};
use crate::{DocPath, Edit, FilesError, Layout, Loader, Opened, PreservesLayout, Source, Value};

/// `opened` saved back to the file it was loaded from.
fn resave<F: PreservesLayout, C>(
    fs: &dyn Fs,
    layout: &Layout<F>,
    registry: &Registry<C>,
    opened: &Opened<C>,
) -> Result<Saved, FilesError>
where
    C: std::any::Any + Serialize + serde::de::DeserializeOwned + PartialEq,
{
    save(fs, opened.path().unwrap(), layout, opened, registry)
}

const OLD_JSON: &str = "{\n  \"tidemark\": 1,\n  \"a\": 5,\n  \"server\": {\"port\": 80, \"host\": \"h\"},\n  \"extra\": true\n}\n";
const NEW_JSON: &str = "{\n  \"tidemark\": 3,\n  \"c\": 5,\n  \"server\": {\n    \"port\": 80,\n    \"host\": \"h\"\n  },\n  \"extra\": true,\n  \"tags\": [\n    \"migrated\"\n  ]\n}\n";

#[test]
fn a_form_loads_into_its_versions_object_and_migrates_in_memory() {
    loads_and_migrates_in_memory(Json, OLD_JSON, "/c.json");
}

#[test]
fn a_form_is_written_back_after_a_backup() {
    writes_back_with_a_backup_first(Json, OLD_JSON, "/c.json", NEW_JSON);
    assert_eq!(
        backup_path(Path::new("/c.json"), 1),
        Path::new("/c.json.pre-1")
    );
}

#[test]
fn a_current_file_is_not_written_back() {
    let fs = fs();
    let text = "{\"tidemark\": 3, \"c\": 1, \"server\": {\"port\": 1}, \"tags\": []}";
    put(&fs, "/c.json", text);
    let layout = layout(Json);
    let loaded = load(&fs, Path::new("/c.json"), &layout, &registry()).unwrap();
    assert_eq!(
        resave(&fs, &layout, &registry(), &loaded),
        Ok(Saved::Unchanged)
    );
    assert_eq!(read(&fs, "/c.json"), text);
    assert!(!fs.exists(&backup_path(Path::new("/c.json"), 3)).unwrap());
}

#[test]
fn a_backup_already_there_is_never_overwritten_and_the_file_is_untouched() {
    let fs = fs();
    put(&fs, "/c.json", OLD_JSON);
    put(&fs, "/c.json.pre-1", "precious");
    let layout = layout(Json);
    let loaded = load(&fs, Path::new("/c.json"), &layout, &registry()).unwrap();
    assert_eq!(
        resave(&fs, &layout, &registry(), &loaded),
        Err(FilesError::BackupExists {
            path: "/c.json.pre-1".into()
        })
    );
    assert_eq!(read(&fs, "/c.json"), OLD_JSON);
    assert_eq!(read(&fs, "/c.json.pre-1"), "precious");
}

#[test]
fn a_file_changed_since_it_was_read_is_not_overwritten() {
    let fs = fs();
    put(&fs, "/c.json", OLD_JSON);
    let layout = layout(Json);
    let loaded = load(&fs, Path::new("/c.json"), &layout, &registry()).unwrap();
    put(&fs, "/c.json", &OLD_JSON.replace('5', "6"));
    assert_eq!(
        resave(&fs, &layout, &registry(), &loaded),
        Err(FilesError::ChangedSinceRead {
            path: "/c.json".into()
        })
    );
    assert!(!fs.exists(&backup_path(Path::new("/c.json"), 1)).unwrap());
}

/// A version whose stamp is no field: the mapping writes it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Plain {
    a: i64,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct PlainV2 {
    b: i64,
}

impl From<Plain> for PlainV2 {
    fn from(old: Plain) -> PlainV2 {
        PlainV2 { b: old.a }
    }
}

fn plain_registry() -> Registry<PlainV2> {
    Registry::builder(1, 2)
        .forward::<Plain, PlainV2>(1)
        .build()
        .unwrap()
}

#[test]
fn a_stamp_no_type_carries_is_written_where_the_mapping_says() {
    let fs = fs();
    put(&fs, "/p.json", "{\"meta\": {\"keep\": 1}, \"a\": 2}");
    let at = DocPath::parse("meta.tidemark.schema").unwrap();
    let layout = Layout::new(Json)
        .version_at(AtPath::new(at))
        .at::<Plain>(0)
        .at::<PlainV2>(1);
    let loaded = load(
        &fs,
        Path::new("/p.json"),
        &layout,
        &plain_registry_from_zero(),
    )
    .unwrap();
    resave(&fs, &layout, &plain_registry_from_zero(), &loaded).unwrap();
    let tree = Json.tree_of_text(&read(&fs, "/p.json")).unwrap();
    let expected: Value =
        serde_json::from_str("{\"meta\": {\"keep\": 1, \"tidemark\": {\"schema\": 1}}, \"b\": 2}")
            .unwrap();
    assert!(tree.same(&expected), "{tree:?}");
    let again = load(
        &fs,
        Path::new("/p.json"),
        &layout,
        &plain_registry_from_zero(),
    )
    .unwrap();
    assert!(!again.migrated());
}

/// The same two shapes one version earlier: `Plain` is version 0, the
/// version a file with no stamp is.
fn plain_registry_from_zero() -> Registry<PlainV2> {
    Registry::builder(0, 1)
        .forward::<Plain, PlainV2>(0)
        .build()
        .unwrap()
}

#[test]
fn a_comment_stamp_is_restamped_after_the_edits() {
    let fs = fs();
    put(&fs, "/p.json", "# tidemark: 1\n{\"a\": 2}\n");
    let layout = Layout::new(Json)
        .version_at(marker())
        .at::<Plain>(1)
        .at::<PlainV2>(2);
    let loaded = load(&fs, Path::new("/p.json"), &layout, &plain_registry()).unwrap();
    resave(&fs, &layout, &plain_registry(), &loaded).unwrap();
    assert_eq!(read(&fs, "/p.json"), "# tidemark: 2\n{\n  \"b\": 2\n}\n");
}

#[test]
fn a_sidecar_is_backed_up_and_replaced_with_the_file() {
    let fs = fs();
    fs.create_dir_all(Path::new("/d"), os::Mode::DIR).unwrap();
    put(&fs, "/d/p.json", "{\"a\": 2}");
    put(&fs, "/d/p.version", "1\n");
    let layout = Layout::new(Json)
        .version_at(Sidecar::new("p.version"))
        .at::<Plain>(1)
        .at::<PlainV2>(2);
    let loaded = load(&fs, Path::new("/d/p.json"), &layout, &plain_registry()).unwrap();
    assert_eq!(loaded.from(), 1);
    assert_eq!(
        resave(&fs, &layout, &plain_registry(), &loaded),
        Ok(Saved::Replaced {
            backup: Some(PathBuf::from("/d/p.json.pre-1")),
            others: vec![PathBuf::from("/d/p.version.pre-1")],
        })
    );
    assert_eq!(read(&fs, "/d/p.version"), "2\n");
    assert_eq!(read(&fs, "/d/p.version.pre-1"), "1\n");
    assert_eq!(read(&fs, "/d/p.json.pre-1"), "{\"a\": 2}");
    let again = load(&fs, Path::new("/d/p.json"), &layout, &plain_registry()).unwrap();
    assert_eq!(again.from(), 2);
}

#[test]
fn a_sidecar_written_or_changed_since_the_read_is_refused() {
    let fs = fs();
    put(&fs, "/p.json", "{\"a\": 2}");
    let layout = Layout::new(Json)
        .version_at(Sidecar::new("p.version"))
        .at::<Plain>(0)
        .at::<PlainV2>(1);
    let loaded = load(
        &fs,
        Path::new("/p.json"),
        &layout,
        &plain_registry_from_zero(),
    )
    .unwrap();
    put(&fs, "/p.version", "1\n");
    assert_eq!(
        resave(&fs, &layout, &plain_registry_from_zero(), &loaded),
        Err(FilesError::ChangedSinceRead {
            path: "/p.version".into()
        })
    );
    fs.remove_file(Path::new("/p.version")).unwrap();
    let written = resave(&fs, &layout, &plain_registry_from_zero(), &loaded).unwrap();
    assert_eq!(
        written,
        Saved::Replaced {
            backup: Some(PathBuf::from("/p.json.pre-0")),
            others: Vec::new()
        }
    );
    assert_eq!(read(&fs, "/p.version"), "1\n");
    put(&fs, "/p.json", "{\"a\": 3}");
    put(&fs, "/p.version", "0\n");
    let loaded = load(
        &fs,
        Path::new("/p.json"),
        &layout,
        &plain_registry_from_zero(),
    )
    .unwrap();
    put(&fs, "/p.version", "1\n");
    assert_eq!(
        resave(&fs, &layout, &plain_registry_from_zero(), &loaded),
        Err(FilesError::ChangedSinceRead {
            path: "/p.version".into()
        })
    );
}

#[test]
fn a_steps_edit_of_what_the_file_lacks_is_skipped() {
    let fs = fs();
    put(&fs, "/p.json", "{\"tidemark\": 1, \"a\": 2}");
    let layout = Layout::new(Json)
        .at::<Plain>(1)
        .at::<PlainV2>(2)
        .step_edits(
            1,
            vec![
                Edit::Remove {
                    path: DocPath::key("optional"),
                },
                Edit::Rename {
                    from: DocPath::key("a"),
                    to: "b".into(),
                },
            ],
        );
    let loaded = load(&fs, Path::new("/p.json"), &layout, &plain_registry()).unwrap();
    resave(&fs, &layout, &plain_registry(), &loaded).unwrap();
    assert_eq!(
        read(&fs, "/p.json"),
        "{\n  \"tidemark\": 2,\n  \"b\": 2\n}\n"
    );
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Stale {
    tidemark: u32,
}
impl From<ConfigV1> for Stale {
    fn from(old: ConfigV1) -> Stale {
        // A step that forgets to say the new version.
        Stale {
            tidemark: old.tidemark,
        }
    }
}

#[test]
fn an_object_that_disagrees_with_its_stamp_is_not_written() {
    let fs = fs();
    put(&fs, "/c.json", OLD_JSON);
    let registry = Registry::<Stale>::builder(1, 2)
        .forward::<ConfigV1, Stale>(1)
        .build()
        .unwrap();
    let layout = Layout::new(Json).at::<ConfigV1>(1).at::<Stale>(2);
    let loaded = load(&fs, Path::new("/c.json"), &layout, &registry).unwrap();
    // The stamp is written as 2; the object says 1, so it would not read back.
    assert_eq!(
        resave(&fs, &layout, &registry, &loaded),
        Err(FilesError::NotRoundTrip {
            format: "json".into()
        })
    );
    assert_eq!(read(&fs, "/c.json"), OLD_JSON);
    assert!(!fs.exists(&backup_path(Path::new("/c.json"), 1)).unwrap());
}

fn never(_: &Source) -> Result<Option<tidemark::Version>, FilesError> {
    Ok(Some(1))
}

#[test]
fn a_mapping_that_stamps_nothing_is_a_stamp_mismatch_once_written() {
    let fs = fs();
    put(&fs, "/p.json", "{\"a\": 2}");
    let layout = Layout::new(Json)
        .version_at(never)
        .at::<Plain>(1)
        .at::<PlainV2>(2);
    let loaded = load(&fs, Path::new("/p.json"), &layout, &plain_registry()).unwrap();
    assert_eq!(
        resave(&fs, &layout, &plain_registry(), &loaded),
        Err(FilesError::StampMismatch {
            format: "json".into(),
            found: 1,
            current: 2
        })
    );
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Lossy {
    tidemark: u32,
    #[serde(skip)]
    only_in_memory: i64,
}
impl From<ConfigV1> for Lossy {
    fn from(_: ConfigV1) -> Lossy {
        Lossy {
            tidemark: 2,
            only_in_memory: 9,
        }
    }
}

#[test]
fn an_object_that_would_not_read_back_as_itself_is_not_written() {
    let fs = fs();
    put(&fs, "/c.json", OLD_JSON);
    let registry = Registry::<Lossy>::builder(1, 2)
        .forward::<ConfigV1, Lossy>(1)
        .build()
        .unwrap();
    let layout = Layout::new(Json).at::<ConfigV1>(1).at::<Lossy>(2);
    let loaded = load(&fs, Path::new("/c.json"), &layout, &registry).unwrap();
    assert_eq!(
        resave(&fs, &layout, &registry, &loaded),
        Err(FilesError::NotRoundTrip {
            format: "json".into()
        })
    );
    assert_eq!(read(&fs, "/c.json"), OLD_JSON);
}

/// A form with a loader and no writer: JSON, read-only.
#[derive(Debug)]
struct ReadOnly;
impl Loader for ReadOnly {
    fn name(&self) -> &'static str {
        "read-only"
    }
    fn read(&self, input: &mut dyn std::io::Read) -> Result<Source, FilesError> {
        Json.read(input)
    }
    fn typed<T: serde::de::DeserializeOwned + std::any::Any>(
        &self,
        source: &Source,
    ) -> Result<T, FilesError> {
        Json.typed(source)
    }
}

#[test]
fn a_form_with_no_writer_loads_and_migrates() {
    // `resave(&fs, &layout(ReadOnly), ..)` does not compile: ReadOnly is
    // no `Writer`.
    let fs = fs();
    put(&fs, "/c.json", OLD_JSON);
    let layout = layout(ReadOnly);
    let loaded = load(&fs, Path::new("/c.json"), &layout, &registry()).unwrap();
    assert_eq!(loaded.object.c, 5);
    assert!(format!("{layout:?}").contains("version_at: \"tidemark\""));
}

fn why_it_does_not_load(text: &[u8]) -> FilesError {
    let fs = fs();
    fs.write_atomic(
        Path::new("/c.json"),
        text,
        Perms::Exact(os::Mode::PRIVATE_FILE),
    )
    .unwrap();
    load(&fs, Path::new("/c.json"), &layout(Json), &registry()).unwrap_err()
}

fn cause(e: FilesError) -> MigrateError {
    match e {
        FilesError::Migrate { cause, .. } => cause,
        other => panic!("{other:?}"),
    }
}

#[test]
fn load_says_why_a_file_does_not_load() {
    let fs = fs();
    assert!(matches!(
        load(&fs, Path::new("/missing"), &layout(Json), &registry()),
        Err(FilesError::Read { .. })
    ));
    assert!(matches!(
        why_it_does_not_load(&[0xff, 0xfe]),
        FilesError::Read { .. }
    ));
    assert!(matches!(
        why_it_does_not_load(b"{"),
        FilesError::Parse { .. }
    ));
    // No stamp is version 0, which this registry (oldest 1) does not read.
    assert_eq!(
        cause(why_it_does_not_load(b"{}")),
        MigrateError::TooOld {
            found: UNSTAMPED,
            oldest: 1
        }
    );
    assert_eq!(
        cause(why_it_does_not_load(b"[]")),
        MigrateError::RootNotAMapping
    );
    assert_eq!(
        cause(why_it_does_not_load(b"{\"tidemark\": 4}")),
        MigrateError::TooNew {
            found: 4,
            current: 3
        }
    );
    assert_eq!(
        cause(why_it_does_not_load(b"{\"tidemark\": 0}")),
        MigrateError::TooOld {
            found: 0,
            oldest: 1
        }
    );
    assert_eq!(
        cause(why_it_does_not_load(b"{\"tidemark\": \"x\"}")),
        MigrateError::BadVersion {
            key: "tidemark".into(),
            found: "x".into()
        }
    );
}

#[test]
fn a_sidecar_that_cannot_be_read_is_a_read_error() {
    let fs = fs();
    fs.create_dir_all(Path::new("/p.version"), os::Mode::DIR)
        .unwrap();
    put(&fs, "/p.json", "{\"a\": 2}");
    let layout = Layout::new(Json)
        .version_at(Sidecar::new("p.version"))
        .at::<Plain>(1)
        .at::<PlainV2>(2);
    assert!(matches!(
        load(&fs, Path::new("/p.json"), &layout, &plain_registry()),
        Err(FilesError::Read { path, .. }) if path == "/p.version"
    ));
}

#[test]
fn a_version_written_as_digits_of_text_is_read() {
    let fs = fs();
    put(
        &fs,
        "/c.json",
        "{\"tidemark\": \"2\", \"b\": 1, \"server\": {\"port\": 1}}",
    );
    // The type of version 2 reads its own stamp as a number: the text form
    // is only the mapping's, so the file is refused by the type, not assumed.
    let e = load(&fs, Path::new("/c.json"), &layout(Json), &registry()).unwrap_err();
    assert!(matches!(e, FilesError::Parse { .. }));
}

#[test]
fn a_version_the_layout_has_no_type_for_is_refused() {
    let fs = fs();
    put(&fs, "/c.json", OLD_JSON);
    let layout = Layout::new(Json).at::<ConfigV2>(2).at::<ConfigV3>(3);
    let e = load(&fs, Path::new("/c.json"), &layout, &registry()).unwrap_err();
    assert_eq!(cause(e), MigrateError::NoLoader { version: 1 });
}

#[test]
fn the_layout_names_its_own_root_key() {
    let text = "{\"v\": 3, \"tidemark\": 2}";
    let l = layout(Json).root_key("v");
    assert_eq!(l.detect(&mut text.as_bytes()), Ok(3));
}

#[test]
fn an_unstamped_file_is_version_0_and_migrates_forward() {
    #[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
    struct Legacy {
        a: i64,
    }
    impl From<Legacy> for ConfigV1 {
        fn from(old: Legacy) -> ConfigV1 {
            ConfigV1 {
                tidemark: 1,
                a: old.a,
                server: Server { port: 1 },
            }
        }
    }
    let registry = Registry::<ConfigV3>::builder(UNSTAMPED, 3)
        .forward::<Legacy, ConfigV1>(0)
        .forward::<ConfigV1, ConfigV2>(1)
        .forward::<ConfigV2, ConfigV3>(2)
        .build()
        .unwrap();
    let layout = Layout::new(Json)
        .at::<Legacy>(0)
        .at::<ConfigV1>(1)
        .at::<ConfigV2>(2)
        .at::<ConfigV3>(3);
    let fs = fs();
    assert_eq!(layout.detect(&mut "{\"a\": 1}".as_bytes()), Ok(UNSTAMPED));
    put(&fs, "/bare.json", "{\"a\": 1}");
    let loaded = load(&fs, Path::new("/bare.json"), &layout, &registry).unwrap();
    assert_eq!(loaded.from(), UNSTAMPED);
    assert_eq!(loaded.object.c, 1);
    assert!(matches!(
        resave(&fs, &layout, &registry, &loaded),
        Ok(Saved::Replaced { .. })
    ));
    assert_eq!(read(&fs, "/bare.json.pre-0"), "{\"a\": 1}");
}

#[test]
fn a_backup_that_cannot_be_made_is_not_a_backup_that_exists() {
    let fs = fs();
    fs.create_dir_all(Path::new("/ro"), os::Mode::DIR).unwrap();
    put(&fs, "/ro/c.json", OLD_JSON);
    let layout = layout(Json);
    let loaded = load(&fs, Path::new("/ro/c.json"), &layout, &registry()).unwrap();
    fs.set_permissions(Path::new("/ro"), os::Mode::from_bits(0o500))
        .unwrap();
    let written = resave(&fs, &layout, &registry(), &loaded);
    fs.set_permissions(Path::new("/ro"), os::Mode::DIR).unwrap();
    match written {
        Err(FilesError::Backup { path, .. }) => assert_eq!(path, "/ro/c.json.pre-1"),
        // A process that ignores directory modes (root) makes the backup.
        Ok(Saved::Replaced { .. }) => {}
        other => panic!("{other:?}"),
    }
}

/// A file another tool owns: opened as a type, saved with only its change.
const PACKAGE: &str = "{\n  \"version\": \"1.0.0\",\n  \"settings\": {\n    \"port\": 80,\n    \"host\": \"h\"\n  },\n  \"notes\": \"kept\"\n}\n";

#[test]
fn a_file_edited_as_it_is_is_saved_with_only_its_change_and_no_backup() {
    let fs = fs();
    put(&fs, "/p.json", PACKAGE);
    let (layout, registry) = Layout::unversioned::<Package>(Json);
    let mut opened = load(&fs, Path::new("/p.json"), &layout, &registry).unwrap();
    assert_eq!(opened.path(), Some(Path::new("/p.json")));
    assert_eq!(opened.original(), PACKAGE);
    assert_eq!(opened.object.notes, None);
    assert_eq!(
        save(&fs, Path::new("/p.json"), &layout, &opened, &registry),
        Ok(Saved::Unchanged)
    );
    opened.object.version = "1.1.0".into();
    assert_eq!(
        save(&fs, Path::new("/p.json"), &layout, &opened, &registry),
        Ok(Saved::Replaced {
            backup: None,
            others: Vec::new()
        })
    );
    assert_eq!(read(&fs, "/p.json"), PACKAGE.replace("1.0.0", "1.1.0"));
    assert!(!fs.exists(Path::new("/p.json.pre-0")).unwrap());
}

#[test]
fn an_edit_at_the_current_version_is_saved_with_no_backup() {
    let fs = fs();
    let text = "{\"tidemark\": 3, \"c\": 1, \"server\": {\"port\": 1}, \"tags\": []}";
    put(&fs, "/c.json", text);
    let layout = layout(Json);
    let mut loaded = load(&fs, Path::new("/c.json"), &layout, &registry()).unwrap();
    loaded.object.c = 2;
    assert_eq!(
        resave(&fs, &layout, &registry(), &loaded),
        Ok(Saved::Replaced {
            backup: None,
            others: Vec::new()
        })
    );
    assert!(read(&fs, "/c.json").contains("\"c\": 2"));
    assert!(!fs.exists(&backup_path(Path::new("/c.json"), 3)).unwrap());
}

#[test]
fn a_save_refuses_a_file_changed_since_it_was_read() {
    let fs = fs();
    put(&fs, "/p.json", PACKAGE);
    let (layout, registry) = Layout::unversioned::<Package>(Json);
    let mut opened = load(&fs, Path::new("/p.json"), &layout, &registry).unwrap();
    put(&fs, "/p.json", &PACKAGE.replace("80", "81"));
    opened.object.version = "2".into();
    assert_eq!(
        save(&fs, Path::new("/p.json"), &layout, &opened, &registry),
        Err(FilesError::ChangedSinceRead {
            path: "/p.json".into()
        })
    );
}

#[test]
fn an_object_that_would_not_read_back_is_not_saved() {
    let fs = fs();
    put(&fs, "/p.json", PACKAGE);
    let (layout, registry) = Layout::unversioned::<Package>(Json);
    let mut opened = load(&fs, Path::new("/p.json"), &layout, &registry).unwrap();
    opened.object.notes = Some("only in memory".into());
    opened.object.version = "2".into();
    assert_eq!(
        save(&fs, Path::new("/p.json"), &layout, &opened, &registry),
        Err(FilesError::NotRoundTrip {
            format: "json".into()
        })
    );
    assert_eq!(read(&fs, "/p.json"), PACKAGE);
}

#[test]
fn a_file_that_does_not_open_says_why() {
    let fs = fs();
    let (layout, registry) = Layout::unversioned::<Package>(Json);
    assert!(matches!(
        load(&fs, Path::new("/missing"), &layout, &registry),
        Err(FilesError::Read { .. })
    ));
    put(&fs, "/p.json", "{}");
    assert!(matches!(
        load(&fs, Path::new("/p.json"), &layout, &registry),
        Err(FilesError::Parse { .. })
    ));
}

const MADE_JSON: &str = "{\n  \"tidemark\": 3,\n  \"c\": 5,\n  \"server\": {\n    \"port\": 80\n  },\n  \"tags\": [\n    \"x\"\n  ]\n}\n";

fn made() -> ConfigV3 {
    ConfigV3 {
        tidemark: 3,
        c: 5,
        server: Server { port: 80 },
        tags: vec!["x".into()],
    }
}

fn names(fs: &dyn Fs, dir: &str) -> Vec<String> {
    fs.read_dir(Path::new(dir))
        .unwrap()
        .into_iter()
        .map(|e| e.name.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn a_file_that_is_not_there_is_created_and_loads_back_current() {
    let fs = fs();
    let layout = layout(Json);
    assert_eq!(
        create(&fs, Path::new("/c.json"), &layout, &made(), &registry()),
        Ok(Created { others: Vec::new() })
    );
    assert_eq!(read(&fs, "/c.json"), MADE_JSON);
    let loaded = load(&fs, Path::new("/c.json"), &layout, &registry()).unwrap();
    assert!(!loaded.migrated());
    assert_eq!(loaded.from(), 3);
    assert_eq!(loaded.object, made());
    assert_eq!(names(&fs, "/"), ["c.json"]);
}

#[test]
fn a_file_that_is_there_is_never_replaced() {
    let fs = fs();
    put(&fs, "/c.json", "precious");
    assert_eq!(
        create(
            &fs,
            Path::new("/c.json"),
            &layout(Json),
            &made(),
            &registry()
        ),
        Err(FilesError::Exists {
            path: "/c.json".into()
        })
    );
    assert_eq!(read(&fs, "/c.json"), "precious");
    assert_eq!(names(&fs, "/"), ["c.json"]);
}

fn sidecar_layout() -> Layout<Json> {
    Layout::new(Json)
        .version_at(Sidecar::new("p.version"))
        .at::<Plain>(1)
        .at::<PlainV2>(2)
}

#[test]
fn the_mappings_other_files_are_created_with_the_document() {
    let fs = fs();
    fs.create_dir_all(Path::new("/d"), os::Mode::DIR).unwrap();
    assert_eq!(
        create(
            &fs,
            Path::new("/d/p.json"),
            &sidecar_layout(),
            &PlainV2 { b: 3 },
            &plain_registry()
        ),
        Ok(Created {
            others: vec![PathBuf::from("/d/p.version")]
        })
    );
    assert_eq!(read(&fs, "/d/p.version"), "2\n");
    assert_eq!(read(&fs, "/d/p.json"), "{\n  \"b\": 3\n}\n");
    assert_eq!(names(&fs, "/d"), ["p.json", "p.version"]);
    let loaded = load(
        &fs,
        Path::new("/d/p.json"),
        &sidecar_layout(),
        &plain_registry(),
    )
    .unwrap();
    assert_eq!((loaded.from(), loaded.object), (2, PlainV2 { b: 3 }));
}

#[test]
fn a_other_file_that_is_there_refuses_the_create_and_nothing_is_made() {
    let fs = fs();
    fs.create_dir_all(Path::new("/d"), os::Mode::DIR).unwrap();
    put(&fs, "/d/p.version", "1\n");
    assert_eq!(
        create(
            &fs,
            Path::new("/d/p.json"),
            &sidecar_layout(),
            &PlainV2 { b: 3 },
            &plain_registry()
        ),
        Err(FilesError::Exists {
            path: "/d/p.version".into()
        })
    );
    assert_eq!(names(&fs, "/d"), ["p.version"]);
    assert_eq!(read(&fs, "/d/p.version"), "1\n");
}

#[test]
fn a_directory_that_is_not_there_is_a_write_error_and_leaves_nothing() {
    let fs = fs();
    let result = create(
        &fs,
        Path::new("/nowhere/c.json"),
        &layout(Json),
        &made(),
        &registry(),
    );
    assert!(
        matches!(&result, Err(FilesError::Write { path, .. }) if path == "/nowhere/c.json"),
        "{result:?}"
    );
    assert_eq!(names(&fs, "/"), Vec::<String>::new());
}

#[test]
fn an_object_that_does_not_read_back_makes_no_file() {
    let fs = fs();
    let mut object = made();
    object.tidemark = 1;
    assert_eq!(
        create(
            &fs,
            Path::new("/c.json"),
            &layout(Json),
            &object,
            &registry()
        ),
        Err(FilesError::NotRoundTrip {
            format: "json".into()
        })
    );
    assert_eq!(names(&fs, "/"), Vec::<String>::new());
}
