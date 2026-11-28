use std::collections::BTreeMap;
use std::path::{Path as FilePath, PathBuf};

use tidemark::{MigrateError, Version};

use super::{Found, Path, SchemaVersion, Scheme, Sidecar, Source, SCHEMA_KEY, STAMP, STAMP_MARKER};
use crate::{DocPath, Edit, FilesError, Value};

fn tree(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn identify(mapping: &dyn SchemaVersion, text: &str) -> Result<Option<Version>, FilesError> {
    let files = BTreeMap::new();
    mapping.locate_schema_version(&Source {
        path: FilePath::new("/d/doc.json"),
        text,
        tree: &tree(text),
        files: &files,
    })
}

fn bad(key: &str, found: &str) -> FilesError {
    FilesError::Migrate {
        path: "/d/doc.json".into(),
        cause: MigrateError::BadVersion {
            key: key.into(),
            found: found.into(),
        },
    }
}

#[test]
fn the_stamp_is_spelt_once() {
    assert_eq!(STAMP, "tidemark");
    assert_eq!(STAMP_MARKER, "tidemark:");
    assert_eq!(SCHEMA_KEY, "schema");
    assert_eq!(Path::stamp().path(), &DocPath::key(STAMP));
}

#[test]
fn a_path_reads_the_version_at_it_and_none_when_absent() {
    let at = Path::new(DocPath::parse("tool.tidemark.schema").unwrap());
    assert_eq!(
        identify(&at, r#"{"tool": {"tidemark": {"schema": 3}}}"#),
        Ok(Some(3))
    );
    assert_eq!(
        identify(&at, r#"{"tool": {"tidemark": {"schema": "4"}}}"#),
        Ok(Some(4))
    );
    assert_eq!(identify(&at, r#"{"tool": {}}"#), Ok(None));
    assert_eq!(
        identify(&at, r#"{"tool": {"tidemark": {"schema": -1}}}"#),
        Err(bad("tool.tidemark.schema", "-1"))
    );
    for (text, found) in [
        (r#"{"tidemark": "abc"}"#, "abc"),
        (r#"{"tidemark": ""}"#, ""),
        (r#"{"tidemark": "+1"}"#, "+1"),
        (r#"{"tidemark": "99999999999"}"#, "99999999999"),
        (r#"{"tidemark": 1099511627776}"#, "1099511627776"),
        (r#"{"tidemark": 18446744073709551615}"#, "number-too-large"),
        (r#"{"tidemark": null}"#, "null"),
        (r#"{"tidemark": 1.5}"#, "float"),
        (r#"{"tidemark": [1]}"#, "list"),
    ] {
        assert_eq!(
            identify(&Path::stamp(), text),
            Err(bad("tidemark", found)),
            "{text}"
        );
    }
    assert_eq!(
        identify(&Path::stamp(), "[1]"),
        Err(FilesError::Migrate {
            path: "/d/doc.json".into(),
            cause: MigrateError::RootNotAMapping
        })
    );
    let first = Path::new(DocPath::parse("[0].v").unwrap());
    assert_eq!(identify(&first, r#"[{"v": 2}]"#), Ok(Some(2)));
}

#[test]
fn a_path_is_restamped_by_an_edit_and_left_out_of_the_diff() {
    let at = Path::new(DocPath::key("v")).scheme(Scheme::DIGITS);
    let files = BTreeMap::new();
    let t = tree("{}");
    let doc = Source {
        path: FilePath::new("/doc"),
        text: "{}",
        tree: &t,
        files: &files,
    };
    assert_eq!(
        at.restamp_edits(&doc, 5).unwrap(),
        [Edit::Set {
            path: DocPath::key("v"),
            value: Value::Str("5".into())
        }]
    );
    assert_eq!(at.restamp_paths(), [DocPath::key("v")]);
    assert_eq!(at.key(), "v");
    assert_eq!(at.restamp_text("text", 5).unwrap(), "text");
    assert_eq!(at.restamp_files(&doc, 5).unwrap(), []);
    assert_eq!(
        at.schema_files(FilePath::new("/doc")),
        Vec::<PathBuf>::new()
    );
}

#[test]
fn a_sidecar_is_the_version_alone_beside_the_document() {
    let side = Sidecar::new(".doc.version");
    assert_eq!(
        side.schema_files(FilePath::new("/d/doc.json")),
        [PathBuf::from("/d/.doc.version")]
    );
    assert_eq!(
        side.schema_files(FilePath::new("")),
        [PathBuf::from(".doc.version")]
    );
    assert_eq!(side.key(), ".doc.version");
    let t = tree("{}");
    let with = |bytes: Option<&str>| {
        let mut files = BTreeMap::new();
        files.insert(
            PathBuf::from("/d/.doc.version"),
            bytes.map(|b| b.as_bytes().to_vec()),
        );
        files
    };
    let doc = |files: BTreeMap<PathBuf, Option<Vec<u8>>>| {
        side.locate_schema_version(&Source {
            path: FilePath::new("/d/doc.json"),
            text: "{}",
            tree: &t,
            files: &files,
        })
    };
    assert_eq!(doc(with(Some(" 7\n"))), Ok(Some(7)));
    assert_eq!(doc(with(None)), Ok(None));
    assert_eq!(doc(BTreeMap::new()), Ok(None));
    assert_eq!(doc(with(Some("seven"))), Err(bad(".doc.version", "seven")));
    let files = with(None);
    let source = Source {
        path: FilePath::new("/d/doc.json"),
        text: "{}",
        tree: &t,
        files: &files,
    };
    assert_eq!(
        side.restamp_files(&source, 8).unwrap(),
        [(PathBuf::from("/d/.doc.version"), b"8\n".to_vec())]
    );
    let v = Sidecar::new("v").scheme(Scheme::new(
        |f| match f {
            Found::Text(s) => s.strip_prefix('v')?.parse().ok(),
            _ => None,
        },
        |n| Value::Str(format!("v{n}")),
    ));
    assert_eq!(v.restamp_files(&source, 2).unwrap()[0].1, b"v2\n");
}

#[test]
fn a_scheme_parses_and_renders() {
    assert_eq!(Scheme::INTEGER.parse(&Found::Int(3)), Some(3));
    assert_eq!(Scheme::INTEGER.parse(&Found::Text("12".into())), Some(12));
    assert_eq!(Scheme::INTEGER.parse(&Found::Text("1a".into())), None);
    assert_eq!(Scheme::INTEGER.parse(&Found::Other("list")), None);
    assert_eq!(Scheme::INTEGER.render(3), Value::Int(3));
    assert_eq!(Scheme::DIGITS.render(3), Value::Str("3".into()));
    assert_eq!(Scheme::INTEGER.render_text(3), "3");
    let odd = Scheme::new(|_| Some(1), |_| Value::Null);
    assert_eq!(odd.render_text(4), "4");
    assert_eq!(Found::of(&Value::Bool(true)), Found::Other("bool"));
    assert_eq!(Found::Other("bool").describe(), "bool");
    assert_eq!(Found::Int(-2).describe(), "-2");
}

fn always_two(_: &Source<'_>) -> Result<Option<Version>, FilesError> {
    Ok(Some(2))
}

#[test]
fn a_plain_function_identifies_and_stamps_nothing() {
    assert_eq!(identify(&always_two, "{}"), Ok(Some(2)));
    let closure = |doc: &Source<'_>| Ok(doc.tree.entry("v").and_then(|v| v.text()).map(|_| 9));
    assert_eq!(identify(&closure, r#"{"v": 1}"#), Ok(Some(9)));
    assert_eq!(identify(&closure, "{}"), Ok(None));
    assert_eq!(always_two.key(), STAMP);
    assert_eq!(always_two.restamp_paths(), []);
}
