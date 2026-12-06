use std::path::Path as FilePath;

use serde::{Deserialize, Serialize};
use tidemark::UNSTAMPED;
use tidemark_files::form_check::{
    a_rename_or_a_move_keeps_unmodelled_siblings, an_edit_leaves_unmodelled_neighbours,
    an_unchanged_object_writes_the_same_bytes, creates_a_current_document_that_loads_back,
    creates_an_unversioned_document_that_loads_back, loads_and_migrates_in_memory, put, read,
    temp_fs, writes_back_with_a_backup_first, TextLoader, TextWriter,
};
use tidemark_files::mapping::Sidecar;
use tidemark_files::{load, save, DocPath, Edit, FilesError, Layout, Loader, Saved, Value};

use tidemark_files::comment::CommentSyntax;
use tidemark_files::SchemaVersion;

use super::{Dialect, Json, JsoncComment, PackageJson};

const V1: &str = r#"{
  "tidemark": 1,
  "a": 5,
  "server": {"port": 80, "host": "example"},
  "extra": [1, 2]
}
"#;

const V3: &str = r#"{
  "tidemark": 3,
  "c": 5,
  "server": {"port": 80, "host": "example"},
  "extra": [1, 2],
  "tags": ["migrated"]
}
"#;

#[test]
fn json_loads_into_its_versions_object_and_migrates_in_memory() {
    loads_and_migrates_in_memory(Json::strict(), V1, "/c.json");
}

#[test]
fn json_is_written_back_after_a_backup_its_layout_kept() {
    writes_back_with_a_backup_first(Json::strict(), V1, "/c.json", V3);
}

const V1_JSONC: &str = "// the demo's settings\n{\n  // the a\n  \"tidemark\": 1,\n  \"a\": 5, // five\n  \"server\": {\n    \"port\": 80,\n    \"host\": \"example\", // not ours\n  },\n}\n";
const V3_JSONC: &str = "// the demo's settings\n{\n  // the a\n  \"tidemark\": 3,\n  \"c\": 5, // five\n  \"server\": {\n    \"port\": 80,\n    \"host\": \"example\", // not ours\n  },\n  \"tags\": [\"migrated\"],\n}\n";

#[test]
fn jsonc_is_written_back_its_comments_and_trailing_commas_kept() {
    writes_back_with_a_backup_first(Json::jsonc(), V1_JSONC, "/c.jsonc", V3_JSONC);
}

const PACKAGE: &str = r#"{
  "name": "demo",
  "version": "1.0.0",
  "private": true,
  "settings": {
    "port": 80,
    "host": "example"
  },
  "notes": "kept",
  "scripts": {"test": "jest"}
}
"#;

#[test]
fn an_unchanged_package_is_the_same_bytes() {
    an_unchanged_object_writes_the_same_bytes(Json::strict(), PACKAGE, "/package.json");
}

#[test]
fn an_edit_of_a_package_leaves_its_other_keys() {
    let expected = PACKAGE
        .replace("\"1.0.0\"", "\"2.0.0\"")
        .replace("\"port\": 80", "\"port\": 8080");
    an_edit_leaves_unmodelled_neighbours(Json::strict(), PACKAGE, "/package.json", &expected);
}

const MOVABLE: &str =
    "{\n  \"settings\": {\"port\": 80, \"host\": \"h\"},\n  \"other\": {\"keep\": 1}\n}\n";

#[test]
fn a_rename_or_a_move_keeps_the_siblings() {
    a_rename_or_a_move_keeps_unmodelled_siblings(
        Json::strict(),
        MOVABLE,
        "{\n  \"settings\": {\"listen\": 80, \"host\": \"h\"},\n  \"other\": {\"keep\": 1}\n}\n",
        // jsonc-parser writes an object it inserts into over lines of its own.
        "{\n  \"settings\": {\"host\": \"h\"},\n  \"other\": {\n    \"keep\": 1,\n    \"port\": 80\n  }\n}\n",
    );
}

#[test]
fn strict_json_refuses_what_jsonc_reads() {
    let text = "{\"a\": 1, // c\n}";
    assert!(
        matches!(Json::strict().tree_of_text(text), Err(FilesError::Parse { format, .. }) if format == "json")
    );
    assert_eq!(
        Json::jsonc().tree_of_text(text).unwrap(),
        Value::Map(vec![("a".into(), Value::Int(1))])
    );
    assert!(Json::strict().tree_of_text("{'a': 1}").is_err());
    assert!(Json::strict().tree_of_text("{\"a\": 0x10}").is_err());
    assert!(Json::strict().apply_text("{", &[]).is_err());
    assert_eq!(Json::default().dialect(), Dialect::Json);
    assert_eq!(Json::jsonc().dialect(), Dialect::Jsonc);
    assert_eq!(Loader::name(&Json::jsonc()), "jsonc");
}

fn p(text: &str) -> DocPath {
    DocPath::parse(text).unwrap()
}

#[test]
fn each_edit_changes_only_its_bytes() {
    let text = "{\r\n  \"a\": [1, 2, 3],\r\n  \"b\": {\"c\": null}\r\n}";
    let apply = |edits: &[Edit]| Json::strict().apply_text(text, edits).unwrap();
    let set = |path: &str, v: Value| Edit::Set {
        path: p(path),
        value: v,
    };
    assert_eq!(apply(&[]), text);
    assert_eq!(
        apply(&[set("a[1]", Value::Str("x\"y".into()))]),
        text.replace("1, 2, 3", "1, \"x\\\"y\", 3")
    );
    assert_eq!(
        apply(&[set("b.c", Value::Float(0.5))]),
        text.replace("null", "0.5")
    );
    assert_eq!(
        apply(&[set("b.c", Value::UInt(u64::MAX))]),
        text.replace("null", "18446744073709551615")
    );
    assert_eq!(
        apply(&[set("b.c", Value::Bool(false))]),
        text.replace("null", "false")
    );
    assert_eq!(
        apply(&[Edit::Remove { path: p("a[0]") }]),
        text.replace("1, 2, 3", "2, 3")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("a[3]"),
            value: Value::Int(4)
        }]),
        text.replace("1, 2, 3", "1, 2, 3, 4")
    );
    assert_eq!(
        apply(&[Edit::Rename {
            from: p("b"),
            to: "new\tkey".into()
        }]),
        text.replace("\"b\"", "\"new\\tkey\"")
    );
    assert_eq!(apply(&[set("", Value::Seq(vec![]))]), "[]");
    assert_eq!(
        Json::strict().apply_text(text, &[set("b.c", Value::Float(f64::NAN))]),
        Err(FilesError::Unsupported {
            format: "json".into(),
            edit: "set".into(),
            path: "b.c".into()
        })
    );
    for edit in [
        set("z", Value::Null),
        set("a[9]", Value::Null),
        Edit::Remove { path: p("z") },
        Edit::Insert {
            path: p("z.y"),
            value: Value::Null,
        },
        Edit::Rename {
            from: p("z"),
            to: "y".into(),
        },
        Edit::Rename {
            from: p("a[0]"),
            to: "y".into(),
        },
        Edit::Move {
            from: p("z"),
            to: p("y"),
        },
    ] {
        assert!(
            matches!(
                Json::strict().apply_text(text, std::slice::from_ref(&edit)),
                Err(FilesError::NoSuchPath { .. })
            ),
            "{edit:?}"
        );
    }
}

#[test]
fn a_tsconfig_is_edited_keeping_its_comments() {
    let text = r#"{
  // Shared settings.
  "extends": "./base.json",
  "compilerOptions": {
    /* Emit */
    "target": "ES2020", // the oldest we ship
    "outDir": "dist",
    "strict": true,
  },
  "include": ["src"],
}
"#;
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    #[serde(rename_all = "camelCase")]
    struct Ts {
        compiler_options: Options,
    }
    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Options {
        target: String,
    }
    let mut object: Ts = Json::jsonc().typed_text(text).unwrap();
    assert_eq!(Json::jsonc().write_back_text(text, &object).unwrap(), text);
    object.compiler_options.target = "ES2023".into();
    assert_eq!(
        Json::jsonc().write_back_text(text, &object).unwrap(),
        text.replace("ES2020", "ES2023")
    );
}

/// Schema 1 of a tool's own settings kept in a file: `engine`, which schema
/// 2 calls `runtime`. The application's `version`, which the file also
/// holds, is data the migration carries as it is.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Pkg {
    version: String,
    engine: String,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct PkgV2 {
    version: String,
    runtime: String,
}

impl From<Pkg> for PkgV2 {
    fn from(old: Pkg) -> PkgV2 {
        PkgV2 {
            version: old.version,
            runtime: old.engine,
        }
    }
}

fn pkg_registry(base: tidemark::Version) -> tidemark::Registry<PkgV2> {
    tidemark::Registry::builder(base, base + 1)
        .forward::<Pkg, PkgV2>(base)
        .build()
        .unwrap()
}

fn pkg_layout(
    base: tidemark::Version,
    format: Json,
    at: impl SchemaVersion + 'static,
) -> Layout<Json> {
    Layout::new(format)
        .version_at(at)
        .at::<Pkg>(base)
        .at::<PkgV2>(base + 1)
        .step_edits(
            base,
            vec![Edit::Rename {
                from: DocPath::key("engine"),
                to: "runtime".into(),
            }],
        )
}

#[test]
fn the_package_json_preset_carries_the_schema_version_beside_the_apps_own() {
    let fs = temp_fs();
    let text = "{\n  \"name\": \"demo\",\n  \"version\": \"1.2.3\",\n  \"engine\": \"node\",\n  \"tidemark\": {\"schema\": 1}\n}\n";
    put(&fs, "/package.json", text);
    let layout = pkg_layout(1, Json::strict(), PackageJson);
    let loaded = load(
        &fs,
        FilePath::new("/package.json"),
        &layout,
        &pkg_registry(1),
    )
    .unwrap();
    save(
        &fs,
        loaded.path().unwrap(),
        &layout,
        &loaded,
        &pkg_registry(1),
    )
    .unwrap();
    // The schema version is restamped and the step's rename made; the
    // application's version is untouched.
    assert_eq!(
        read(&fs, "/package.json"),
        text.replace("\"engine\"", "\"runtime\"")
            .replace("\"schema\": 1", "\"schema\": 2")
    );
    // Unstamped, the preset's object is made, after the last key.
    let fs = temp_fs();
    put(
        &fs,
        "/package.json",
        "{\n  \"version\": \"1.2.3\",\n  \"engine\": \"node\"\n}\n",
    );
    let layout = pkg_layout(UNSTAMPED, Json::strict(), PackageJson);
    let loaded = load(
        &fs,
        FilePath::new("/package.json"),
        &layout,
        &pkg_registry(UNSTAMPED),
    )
    .unwrap();
    save(
        &fs,
        loaded.path().unwrap(),
        &layout,
        &loaded,
        &pkg_registry(UNSTAMPED),
    )
    .unwrap();
    let written = read(&fs, "/package.json");
    assert!(
        written.starts_with(
            "{\n  \"version\": \"1.2.3\",\n  \"runtime\": \"node\",\n  \"tidemark\": {"
        ),
        "{written}"
    );
    assert_eq!(layout.detect(&mut written.as_bytes()), Ok(1));
    assert_eq!(PackageJson.key(), "tidemark.schema");
}

#[test]
fn the_jsonc_comment_stamps_only_its_bytes() {
    let fs = temp_fs();
    let text = "{\n  // settings\n  \"version\": \"1.2.3\",\n  \"engine\": \"node\",\n}\n";
    put(&fs, "/s.jsonc", text);
    let layout = pkg_layout(UNSTAMPED, Json::jsonc(), JsoncComment);
    let loaded = load(
        &fs,
        FilePath::new("/s.jsonc"),
        &layout,
        &pkg_registry(UNSTAMPED),
    )
    .unwrap();
    save(
        &fs,
        loaded.path().unwrap(),
        &layout,
        &loaded,
        &pkg_registry(UNSTAMPED),
    )
    .unwrap();
    let written = read(&fs, "/s.jsonc");
    assert_eq!(
        written,
        format!("// tidemark: 1\n{}", text.replace("engine", "runtime"))
    );
    let restamped = JsoncComment.restamp_text(&written, 3).unwrap();
    assert_eq!(restamped, written.replace("tidemark: 1", "tidemark: 3"));
    let next = super::CommentMarker::top(super::JsoncSyntax).next_to(DocPath::key("version"));
    let beside = next.restamp_text(text, 4).unwrap();
    assert_eq!(
        beside,
        text.replace("\"1.2.3\",", "\"1.2.3\", // tidemark: 4")
    );
    assert_eq!(layout.detect(&mut "/* x */ {}".as_bytes()), Ok(UNSTAMPED));
    assert_eq!(
        super::JsoncSyntax.key_offset("[1, {\"a\": 2}]", &p("[1].a")),
        Ok(Some(5))
    );
    assert_eq!(super::JsoncSyntax.key_offset("[1]", &p("[3]")), Ok(None));
    assert_eq!(super::JsoncSyntax.key_offset("", &p("a")), Ok(None));
    assert!(super::JsoncSyntax.key_offset("{", &p("a")).is_err());
    assert!(super::JsoncSyntax.comments("{").is_err());
}

#[test]
fn strict_json_with_no_room_keeps_its_schema_version_in_a_sidecar() {
    let fs = temp_fs();
    let text = "{\"version\": \"1.2.3\", \"engine\": \"node\"}";
    put(&fs, "/strict.json", text);
    let layout = pkg_layout(
        UNSTAMPED,
        Json::strict(),
        Sidecar::new("strict.json.schema"),
    );
    let loaded = load(
        &fs,
        FilePath::new("/strict.json"),
        &layout,
        &pkg_registry(UNSTAMPED),
    )
    .unwrap();
    save(
        &fs,
        loaded.path().unwrap(),
        &layout,
        &loaded,
        &pkg_registry(UNSTAMPED),
    )
    .unwrap();
    assert_eq!(read(&fs, "/strict.json"), text.replace("engine", "runtime"));
    assert_eq!(read(&fs, "/strict.json.schema"), "1\n");
}

/// A program's own edit of an application's version: a plain path edit,
/// no schema version read or written.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct AppVersion {
    version: String,
}

#[test]
fn an_unstamped_package_is_a_plain_path_edit() {
    let fs = temp_fs();
    let text =
        "{\n  \"name\": \"demo\",\n  \"version\": \"1.0.0\",\n  \"tidemark\": \"not read\"\n}\n";
    put(&fs, "/package.json", text);
    let (layout, registry) = Layout::unversioned::<AppVersion>(Json::strict());
    let mut opened = load(&fs, FilePath::new("/package.json"), &layout, &registry).unwrap();
    opened.object.version = "1.1.0".into();
    assert!(matches!(
        save(
            &fs,
            FilePath::new("/package.json"),
            &layout,
            &opened,
            &registry
        ),
        Ok(Saved::Replaced { backup: None, .. })
    ));
    assert_eq!(read(&fs, "/package.json"), text.replace("1.0.0", "1.1.0"));
}

#[test]
fn every_kind_of_item_is_replaced_and_every_name_quoted() {
    let text = "[{\"a\": 1}, [1], \"s\", true, null]";
    let set = |i: usize| Edit::Set {
        path: DocPath::root().child_index(i),
        value: Value::Int(7),
    };
    for i in 0..5 {
        let out = Json::strict().apply_text(text, &[set(i)]).unwrap();
        let tree = Json::strict().tree_of_text(&out).unwrap();
        assert_eq!(
            tree.get(&DocPath::root().child_index(i)),
            Some(&Value::Int(7)),
            "{out}"
        );
    }
    let rename = |to: &str| {
        Json::strict()
            .apply_text(
                "{\"a\": 1}",
                &[Edit::Rename {
                    from: p("a"),
                    to: to.into(),
                }],
            )
            .unwrap()
    };
    assert_eq!(rename("a b"), "{\"a b\": 1}");
    assert_eq!(rename("a\u{1}b"), "{\"a\\u0001b\": 1}");
    assert_eq!(rename("a\u{1f}"), "{\"a\\u001f\": 1}");
    assert_eq!(rename("q\"\\\n\r"), "{\"q\\\"\\\\\\n\\r\": 1}");
    assert_eq!(Json::default().dialect(), Dialect::Json);
}

#[test]
fn json_creates_a_current_document_that_loads_back() {
    creates_a_current_document_that_loads_back(
        Json::strict(),
        "/c.json",
        "{\n  \"tidemark\": 3,\n  \"c\": 5,\n  \"server\": {\n    \"port\": 80\n  },\n  \"tags\": [\"x\", \"y\"]\n}\n",
    );
}

#[test]
fn json_creates_a_file_with_no_stamp() {
    creates_an_unversioned_document_that_loads_back(
        Json::strict(),
        "/p.json",
        "{\n  \"version\": \"1.0.0\",\n  \"settings\": {\n    \"port\": 80\n  }\n}\n",
    );
}
