use std::path::Path as FilePath;

use serde::{Deserialize, Serialize};
use tidemark_files::comment::CommentSyntax;
use tidemark_files::form_check::{
    a_rename_or_a_move_keeps_unmodelled_siblings, an_edit_leaves_unmodelled_neighbours,
    an_unchanged_object_writes_the_same_bytes, creates_a_current_document_that_loads_back,
    creates_an_unversioned_document_that_loads_back, loads_and_migrates_in_memory, put, read,
    temp_fs, writes_back_with_a_backup_first, TextLoader, TextWriter,
};
use tidemark_files::{load, save, DocPath, Edit, FilesError, Layout, Saved, SchemaVersion, Value};

use super::{
    CargoPackage, CargoWorkspace, CommentMarker, Pyproject, Toml, TomlComment, TomlSyntax,
};

const V1: &str = "# the demo's settings\ntidemark = 1\n# the a\na = 5 # five\nextra = \"kept\"\n\n[server]\nport = 80\nhost = \"example\" # not ours\n";
const V3: &str = "# the demo's settings\ntidemark = 3\n# the a\nc = 5 # five\nextra = \"kept\"\ntags = [\"migrated\"]\n\n[server]\nport = 80\nhost = \"example\" # not ours\n";

#[test]
fn toml_loads_into_its_versions_object_and_migrates_in_memory() {
    loads_and_migrates_in_memory(Toml, V1, "/c.toml");
}

#[test]
fn toml_is_written_back_after_a_backup_its_comments_kept() {
    writes_back_with_a_backup_first(Toml, V1, "/c.toml", V3);
}

const PACKAGE: &str = "name = \"demo\" # the name\nversion = '1.0.0'\nnotes = \"kept\"\n\n[settings]\nport = 80 # the port\nhost = \"example\"\n\n[[bin]]\nname = \"demo\"\n";

#[test]
fn an_unchanged_document_is_the_same_bytes() {
    an_unchanged_object_writes_the_same_bytes(Toml, PACKAGE, "/p.toml");
}

#[test]
fn an_edit_leaves_the_unmodelled_neighbours_and_the_quotes() {
    let expected = PACKAGE
        .replace("'1.0.0'", "'2.0.0'")
        .replace("port = 80", "port = 8080");
    an_edit_leaves_unmodelled_neighbours(Toml, PACKAGE, "/p.toml", &expected);
}

const MOVABLE: &str = "[settings]\nport = 80 # the port\nhost = \"h\"\n\n[other]\nkeep = 1\n";

#[test]
fn a_rename_or_a_move_keeps_the_siblings() {
    a_rename_or_a_move_keeps_unmodelled_siblings(
        Toml,
        MOVABLE,
        "[settings]\nlisten = 80 # the port\nhost = \"h\"\n\n[other]\nkeep = 1\n",
        "[settings]\nhost = \"h\"\n\n[other]\nkeep = 1\nport = 80 # the port\n",
    );
}

fn p(text: &str) -> DocPath {
    DocPath::parse(text).unwrap()
}

#[test]
fn line_ends_and_the_final_newline_are_kept() {
    let text = "# top\r\n[package]\r\nname = \"x\"\r\nversion = \"1.0.0\" # v\r\n[dependencies]\r\na = \"1\"";
    let renamed = Toml
        .apply_text(
            text,
            &[Edit::Rename {
                from: p("dependencies.a"),
                to: "b".into(),
            }],
        )
        .unwrap();
    assert_eq!(renamed, text.replace("a = ", "b = "));
    let inserted = Toml
        .apply_text(
            text,
            &[Edit::Insert {
                path: p("package.edition"),
                value: Value::Str("2021".into()),
            }],
        )
        .unwrap();
    assert_eq!(
        inserted,
        "# top\r\n[package]\r\nname = \"x\"\r\nversion = \"1.0.0\" # v\r\nedition = \"2021\"\r\n[dependencies]\r\na = \"1\""
    );
    let spliced = Toml
        .apply_text(
            text,
            &[Edit::Set {
                path: p("package.version"),
                value: Value::Str("2.0.0".into()),
            }],
        )
        .unwrap();
    assert_eq!(spliced, text.replace("1.0.0", "2.0.0"));
    let ended = "a = 1\n";
    let out = Toml
        .apply_text(
            ended,
            &[Edit::Insert {
                path: p("b"),
                value: Value::Int(2),
            }],
        )
        .unwrap();
    assert_eq!(out, "a = 1\nb = 2\n");
}

#[test]
fn each_kind_of_edit_is_made_or_refused() {
    let text = "list = [1, 2, 3]\nwhen = 1979-05-27\n\n[t]\ninline = {a = 1}\n\n[[aot]]\nn = 1\n";
    let apply = |edits: &[Edit]| Toml.apply_text(text, edits);
    let set = |path: &str, value: Value| Edit::Set {
        path: p(path),
        value,
    };
    assert_eq!(
        apply(&[set("list[1]", Value::Float(0.5))]).unwrap(),
        text.replace("2, 3", "0.5, 3")
    );
    assert_eq!(
        apply(&[set("list[1]", Value::Bool(true))]).unwrap(),
        text.replace("2, 3", "true, 3")
    );
    assert_eq!(
        apply(&[Edit::Remove { path: p("list[0]") }]).unwrap(),
        text.replace("[1, 2, 3]", "[2, 3]")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("list[3]"),
            value: Value::Int(4)
        }])
        .unwrap(),
        text.replace("[1, 2, 3]", "[1, 2, 3, 4]")
    );
    let date = Value::Map(vec![(
        "$__toml_private_datetime".into(),
        Value::Str("2000-01-01".into()),
    )]);
    assert_eq!(
        apply(&[set("when", date)]).unwrap(),
        text.replace("1979-05-27", "2000-01-01")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("t.inline.b"),
            value: Value::Int(2)
        }])
        .unwrap(),
        text.replace("{a = 1}", "{a = 1, b = 2 }")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("t.sub"),
            value: Value::Map(vec![("k".into(), Value::Int(1))])
        }])
        .unwrap(),
        text.replace("{a = 1}\n", "{a = 1}\nsub = { k = 1 }\n")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("aot[1]"),
            value: Value::Map(vec![("n".into(), Value::Int(2))])
        }])
        .unwrap(),
        format!("{text}\n[[aot]]\nn = 2\n")
    );
    assert_eq!(
        apply(&[Edit::Remove { path: p("aot[0]") }]).unwrap(),
        "list = [1, 2, 3]\nwhen = 1979-05-27\n\n[t]\ninline = {a = 1}\n"
    );
    assert_eq!(
        apply(&[set("t.inline", Value::Seq(vec![Value::Int(1)]))]).unwrap(),
        text.replace("{a = 1}", "[1]")
    );
}

#[test]
fn what_toml_cannot_hold_or_the_file_lacks_is_refused() {
    let text = "list = [1, 2, 3]\nwhen = 1979-05-27\n\n[t]\ninline = {a = 1}\n\n[[aot]]\nn = 1\n";
    let apply = |edits: &[Edit]| Toml.apply_text(text, edits);
    let set = |path: &str, value: Value| Edit::Set {
        path: p(path),
        value,
    };
    let unsupported = |path: &str, edit: &str| FilesError::Unsupported {
        format: "toml".into(),
        edit: edit.into(),
        path: path.into(),
    };
    assert_eq!(
        apply(&[set("list[0]", Value::Null)]),
        Err(unsupported("list[0]", "set"))
    );
    assert_eq!(
        apply(&[set("t.inline", Value::UInt(u64::MAX))]),
        Err(unsupported("t.inline", "set"))
    );
    assert_eq!(
        apply(&[set("", Value::Map(Vec::new()))]),
        Err(unsupported("", "set"))
    );
    for edit in [
        set("absent", Value::Int(1)),
        Edit::Remove { path: p("absent") },
        Edit::Remove { path: p("list[7]") },
        Edit::Insert {
            path: p("absent.x"),
            value: Value::Int(1),
        },
        Edit::Rename {
            from: p("absent"),
            to: "b".into(),
        },
        Edit::Rename {
            from: p("list[0]"),
            to: "b".into(),
        },
        Edit::Move {
            from: p("absent"),
            to: p("b"),
        },
    ] {
        assert!(
            matches!(
                apply(std::slice::from_ref(&edit)),
                Err(FilesError::NoSuchPath { .. })
            ),
            "{edit:?}"
        );
    }
    assert!(matches!(
        Toml.apply_text("a = ", &[]),
        Err(FilesError::Parse { .. })
    ));
    assert!(matches!(
        Toml.tree_of_text("a = "),
        Err(FilesError::Parse { .. })
    ));
}

const CARGO: &str = r#"# The demo crate.
[package]
name = "demo"
version = "0.4.1" # bumped by the release tool
edition = "2021"

[package.metadata.docs.rs]
all-features = true

[dependencies]
serde = { version = "1", features = ["derive"] }
tokio = "1" # async

[[bin]]
name = "demo"
path = "src/main.rs"
"#;

/// Schema 1 of a tool's settings in a file: `engine`, which schema 2
/// calls `runtime`; the package's own `version` is data, carried as it is.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Settings {
    engine: String,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct SettingsV2 {
    runtime: String,
}

impl From<Settings> for SettingsV2 {
    fn from(old: Settings) -> SettingsV2 {
        SettingsV2 {
            runtime: old.engine,
        }
    }
}

fn registry(base: tidemark::Version) -> tidemark::Registry<SettingsV2> {
    tidemark::Registry::builder(base, base + 1)
        .forward::<Settings, SettingsV2>(base)
        .build()
        .unwrap()
}

fn settings_layout(base: tidemark::Version, at: impl SchemaVersion + 'static) -> Layout<Toml> {
    Layout::new(Toml)
        .version_at(at)
        .at::<Settings>(base)
        .at::<SettingsV2>(base + 1)
        .step_edits(
            base,
            vec![Edit::Rename {
                from: DocPath::key("engine"),
                to: "runtime".into(),
            }],
        )
}

/// `text` migrated from schema 1 to 2 under `at`: the rename and the stamp
/// the only bytes changed.
fn migrated(at: impl SchemaVersion + 'static, text: &str) -> String {
    migrated_from(1, at, text)
}

/// `text` with no stamp (or the stamp 0), which is version 0, migrated to 1.
fn migrated_unstamped(at: impl SchemaVersion + 'static, text: &str) -> String {
    migrated_from(tidemark::UNSTAMPED, at, text)
}

fn migrated_from(base: tidemark::Version, at: impl SchemaVersion + 'static, text: &str) -> String {
    let fs = temp_fs();
    put(&fs, "/f.toml", text);
    let layout = settings_layout(base, at);
    let loaded = load(&fs, FilePath::new("/f.toml"), &layout, &registry(base)).unwrap();
    save(
        &fs,
        loaded.path().unwrap(),
        &layout,
        &loaded,
        &registry(base),
    )
    .unwrap();
    let written = read(&fs, "/f.toml");
    assert_eq!(layout.detect(&mut written.as_bytes()), Ok(base + 1));
    written
}

#[test]
fn the_cargo_package_preset_stamps_its_metadata_table() {
    let text = format!("engine = \"node\"\n{CARGO}");
    let stamped = format!("{text}\n[package.metadata.tidemark]\nschema = 1\n");
    assert_eq!(
        migrated(CargoPackage, &stamped),
        stamped
            .replace("engine", "runtime")
            .replace("schema = 1", "schema = 2")
    );
    // toml_edit puts the new table after its parent's last subtable.
    let fresh = migrated_unstamped(CargoPackage, &text);
    assert_eq!(
        fresh,
        text.replace("engine", "runtime").replace(
            "all-features = true\n",
            "all-features = true\n\n[package.metadata.tidemark]\nschema = 1\n"
        )
    );
    assert!(fresh.contains("version = \"0.4.1\" # bumped by the release tool"));
    assert_eq!(CargoPackage.key(), "package.metadata.tidemark.schema");
}

#[test]
fn the_cargo_workspace_preset_stamps_a_virtual_workspace() {
    let text = "engine = \"node\"\n[workspace]\nmembers = [\"a\"]\n\n[workspace.metadata.tidemark]\nschema = 1\n";
    assert_eq!(
        migrated(CargoWorkspace, text),
        text.replace("engine", "runtime")
            .replace("schema = 1", "schema = 2")
    );
}

const PYPROJECT: &str = r#"engine = "cpython"

[project]
name = "demo"
version = "0.5.0"
requires-python = ">=3.10"

[tool.ruff]
line-length = 100

[tool.ruff.lint]
select = ["E", "F"]
"#;

#[test]
fn the_pyproject_preset_is_a_tool_table_of_ours() {
    let written = migrated_unstamped(Pyproject, PYPROJECT);
    assert_eq!(
        written,
        format!(
            "{}\n[tool.tidemark]\nschema = 1\n",
            PYPROJECT.replace("engine", "runtime")
        )
    );
    let again = written
        .replace("runtime", "engine")
        .replace("schema = 1", "schema = 0");
    assert_eq!(migrated_unstamped(Pyproject, &again), written);
}

#[test]
fn the_comment_preset_stamps_only_its_bytes() {
    let text = "# settings\nengine = \"x\" # which\nurl = \"http://h/#frag\"\n";
    let written = migrated_unstamped(TomlComment, text);
    assert_eq!(
        written,
        format!("# tidemark: 1\n{}", text.replace("engine", "runtime"))
    );
    assert_eq!(
        migrated_unstamped(
            TomlComment,
            &written.replace("1\n", "0\n").replace("runtime", "engine")
        ),
        written
    );
    let next = CommentMarker::top(TomlSyntax).next_to(p("url"));
    assert_eq!(
        next.restamp_text(text, 3).unwrap(),
        text.replace("#frag\"", "#frag\" # tidemark: 3")
    );
    assert_eq!(TomlSyntax.comments(text).unwrap(), [0..10, 24..31]);
    assert_eq!(
        TomlSyntax.key_offset("[a]\nb = 1\n", &p("a.b")),
        Ok(Some(4))
    );
    assert_eq!(
        TomlSyntax.key_offset("[[a]]\nb = 1\n", &p("a[0].b")),
        Ok(Some(6))
    );
    assert_eq!(TomlSyntax.key_offset("b = 1\n", &p("a.b")), Ok(None));
    assert_eq!(TomlSyntax.key_offset("b = 1\n", &p("[0]")), Ok(None));
    assert!(TomlSyntax.key_offset("b = ", &p("b")).is_err());
    assert!(TomlSyntax.comments("b = ").is_err());
    let keys = "\"a#b\" = 'x#y' # real\nl = [\"#\", {k = \"#\"}]\n";
    assert_eq!(TomlSyntax.comments(keys).unwrap(), vec![14..20]);
}

/// A plain path edit of an application's version.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Manifest {
    package: Version,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Version {
    version: String,
}

#[test]
fn an_unstamped_cargo_toml_is_a_plain_path_edit() {
    let fs = temp_fs();
    put(&fs, "/Cargo.toml", CARGO);
    let (layout, registry) = Layout::unversioned::<Manifest>(Toml);
    let mut opened = load(&fs, FilePath::new("/Cargo.toml"), &layout, &registry).unwrap();
    opened.object.package.version = "0.5.0".into();
    assert!(matches!(
        save(
            &fs,
            FilePath::new("/Cargo.toml"),
            &layout,
            &opened,
            &registry
        ),
        Ok(Saved::Replaced { backup: None, .. })
    ));
    assert_eq!(read(&fs, "/Cargo.toml"), CARGO.replace("0.4.1", "0.5.0"));
}

#[test]
fn values_tables_and_arrays_of_tables_are_written_as_toml_would() {
    let text = "list = [1, 2, 3]\n\n[t]\ninline = {a = 1}\n\n[[aot]]\nn = 1\n";
    let apply = |edits: &[Edit]| Toml.apply_text(text, edits);
    let date = Value::Map(vec![(
        "$__toml_private_datetime".into(),
        Value::Str("2000-01-01".into()),
    )]);
    let one_key = Value::Map(vec![("k".into(), Value::Str("x".into()))]);
    assert_eq!(
        apply(&[Edit::Set {
            path: p("t.inline"),
            value: one_key
        }])
        .unwrap(),
        text.replace("{a = 1}", "{ k = \"x\" }")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("t.d"),
            value: date
        }])
        .unwrap(),
        text.replace("{a = 1}\n", "{a = 1}\nd = 2000-01-01\n")
    );
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("t.e"),
            value: Value::Seq(Vec::new())
        }])
        .unwrap(),
        text.replace("{a = 1}\n", "{a = 1}\ne = []\n")
    );
    let tables = Value::Seq(vec![Value::Map(vec![("m".into(), Value::Int(1))])]);
    assert_eq!(
        apply(&[Edit::Insert {
            path: p("t.more"),
            value: tables
        }])
        .unwrap(),
        text.replace("{a = 1}\n", "{a = 1}\n\n[[t.more]]\nm = 1\n")
    );
    // Two sets of one value: the last wins.
    let set = |v: i64| Edit::Set {
        path: p("list[0]"),
        value: Value::Int(v),
    };
    assert_eq!(
        apply(&[set(8), set(9)]).unwrap(),
        text.replace("[1,", "[9,")
    );
    for edit in [
        Edit::Remove { path: p("list[3]") },
        Edit::Remove { path: p("aot[1]") },
        Edit::Insert {
            path: p("list[4]"),
            value: Value::Int(1),
        },
        Edit::Insert {
            path: p("aot[2]"),
            value: Value::Map(Vec::new()),
        },
    ] {
        assert!(
            matches!(
                apply(std::slice::from_ref(&edit)),
                Err(FilesError::NoSuchPath { .. })
            ),
            "{edit:?}"
        );
    }
}

#[test]
fn toml_creates_a_current_document_that_loads_back() {
    creates_a_current_document_that_loads_back(
        Toml,
        "/c.toml",
        "tidemark = 3\nc = 5\ntags = [\"x\", \"y\"]\n\n[server]\nport = 80\n",
    );
}

#[test]
fn toml_creates_a_file_with_no_stamp() {
    creates_an_unversioned_document_that_loads_back(
        Toml,
        "/p.toml",
        "version = \"1.0.0\"\n\n[settings]\nport = 80\n",
    );
}

// ---- the form a new table takes ---------------------------------------------

fn insert(text: &str, path: &str, value: Value) -> String {
    Toml.apply_text(
        text,
        &[Edit::Insert {
            path: p(path),
            value,
        }],
    )
    .unwrap()
}

fn map(entries: &[(&str, Value)]) -> Value {
    Value::Map(
        entries
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect(),
    )
}

#[test]
fn a_small_table_of_values_added_under_a_section_is_written_inline() {
    let out = insert(
        "[t]\na = 1\n",
        "t.dep",
        map(&[("pinned", Value::Bool(true))]),
    );

    assert_eq!(out, "[t]\na = 1\ndep = { pinned = true }\n");
}

#[test]
fn a_new_table_holding_only_tables_has_no_header_of_its_own() {
    let out = insert(
        "a = 1\n",
        "dir",
        map(&[("/p", map(&[("dep", map(&[("pinned", Value::Bool(true))]))]))]),
    );

    assert_eq!(out, "a = 1\n\n[dir.\"/p\"]\ndep = { pinned = true }\n");
}

#[test]
fn a_new_section_holds_its_small_tables_of_values_inline() {
    let out = insert(
        "a = 1\n",
        "n",
        map(&[("x", Value::Int(1)), ("sub", map(&[("k", Value::Int(1))]))]),
    );

    assert_eq!(out, "a = 1\n\n[n]\nx = 1\nsub = { k = 1 }\n");
}

#[test]
fn a_table_of_values_added_at_the_top_level_is_a_section() {
    let out = insert("a = 1\n", "t", map(&[("k", Value::Int(1))]));

    assert_eq!(out, "a = 1\n\n[t]\nk = 1\n");
}

#[test]
fn a_table_of_more_than_three_values_is_a_section() {
    let four = map(&[
        ("a", Value::Int(1)),
        ("b", Value::Int(2)),
        ("c", Value::Int(3)),
        ("d", Value::Int(4)),
    ]);

    let out = insert("[t]\nx = 1\n", "t.sub", four);

    assert_eq!(out, "[t]\nx = 1\n\n[t.sub]\na = 1\nb = 2\nc = 3\nd = 4\n");
}

#[test]
fn a_table_whose_inline_line_passes_eighty_characters_is_a_section() {
    let long = "x".repeat(70);
    let wide = map(&[("path", Value::Str(long.clone()))]);

    let out = insert("[t]\nx = 1\n", "t.sub", wide);

    assert_eq!(out, format!("[t]\nx = 1\n\n[t.sub]\npath = \"{long}\"\n"));
}

#[test]
fn a_new_table_of_small_tables_is_their_section_and_each_is_inline() {
    // The new table holds only tables, each a small table of values: it
    // is their section, and each is a line in it.
    let out = insert(
        "[dir]\n",
        "dir.\"/p\"",
        map(&[
            ("a", map(&[("pinned", Value::Bool(true))])),
            ("b", map(&[("pinned", Value::Bool(true))])),
        ]),
    );

    assert_eq!(
        out,
        "[dir]\n\n[dir.\"/p\"]\na = { pinned = true }\nb = { pinned = true }\n"
    );
}

#[test]
fn a_small_table_of_values_under_a_new_headerless_table_is_a_section() {
    let out = insert(
        "a = 1\n",
        "dir",
        map(&[("/p", map(&[("dep", Value::Str("label".into()))]))]),
    );

    assert_eq!(out, "a = 1\n\n[dir.\"/p\"]\ndep = \"label\"\n");
}
