//! An application's extension, through its own registry.

use serde::Deserialize;
use serde_json::{json, Value};
use tidemark::{MigrateError, Registry};

use super::ExtRead;
use crate::testing::current_value;
use crate::{Diag, Read, Reader, Versions};

#[derive(Deserialize)]
struct AppV1 {
    label: String,
}

#[derive(Deserialize, Debug, PartialEq)]
struct AppV2 {
    label: String,
    weight: u32,
}

impl From<AppV1> for AppV2 {
    fn from(old: AppV1) -> AppV2 {
        AppV2 {
            label: old.label,
            weight: 0,
        }
    }
}

/// The application's own registry: its extension is at version 2, and
/// version 1 is still read.
fn versions() -> Versions<AppV2> {
    let registry = Registry::<AppV2>::builder(1, 2)
        .forward::<AppV1, AppV2>(1)
        .build()
        .expect("a registry");
    Versions::new(registry).load::<AppV1>(1).load::<AppV2>(2)
}

/// A diag whose `ext.demoapp` is `extension`.
fn diag_with(extension: Value) -> Diag {
    let mut value = current_value();
    value["ext"]["demoapp"] = extension;
    match Reader::new().value(value) {
        Read::Current(diag) => diag,
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_an_older_extension_the_registry_knows_is_migrated_to_its_current_version() {
    let diag = diag_with(json!({"tidemark": 1, "label": "x"}));

    let ExtRead::Current(read) = diag.extension("demoapp", &versions()) else {
        panic!("read")
    };

    assert_eq!(
        read.object,
        AppV2 {
            label: "x".into(),
            weight: 0
        }
    );
    assert_eq!((read.from, read.to, read.applied), (1, 2, vec![1]));
}

#[test]
fn test_an_extension_at_the_registrys_current_version_is_read_as_it_is() {
    let diag = diag_with(json!({"tidemark": 2, "label": "y", "weight": 5}));
    let ExtRead::Current(read) = diag.extension("demoapp", &versions()) else {
        panic!("read")
    };
    assert_eq!(read.object.weight, 5);
    assert!(read.applied.is_empty());
}

#[test]
fn test_a_newer_extension_is_kept_raw_with_the_registry_too_old_for_it() {
    let newer = json!({"tidemark": 3, "label": "z", "colour": "red"});
    let diag = diag_with(newer.clone());
    assert_eq!(
        diag.extension("demoapp", &versions()),
        ExtRead::Raw {
            value: newer,
            why: MigrateError::TooNew {
                found: 3,
                current: 2
            }
        }
    );
}

#[test]
fn test_an_extension_older_than_the_registry_reads_is_kept_raw() {
    let old = json!({"tidemark": 0, "label": "z"});
    let diag = diag_with(old.clone());
    assert_eq!(
        diag.extension("demoapp", &versions()),
        ExtRead::Raw {
            value: old,
            why: MigrateError::TooOld {
                found: 0,
                oldest: 1
            }
        }
    );
}

#[test]
fn test_an_extension_that_is_not_its_versions_shape_is_kept_raw_undecodable() {
    let odd = json!({"tidemark": 2, "label": 7});
    let diag = diag_with(odd.clone());
    let ExtRead::Raw { value, why } = diag.extension("demoapp", &versions()) else {
        panic!("raw")
    };
    assert_eq!(value, odd);
    assert!(
        matches!(why, MigrateError::Undecodable { version: 2, .. }),
        "{why:?}"
    );
}

#[test]
fn test_an_extension_with_no_tidemark_is_version_0_and_too_old_for_a_registry_from_1() {
    let bare = json!({"label": "z"});
    let diag = diag_with(bare.clone());
    let ExtRead::Raw { value, why } = diag.extension("demoapp", &versions()) else {
        panic!("raw")
    };
    assert_eq!(value, bare);
    assert!(
        matches!(
            why,
            MigrateError::TooOld {
                found: 0,
                oldest: 1
            }
        ),
        "{why:?}"
    );
}

#[test]
fn test_an_extension_whose_tidemark_is_not_an_integer_is_kept_raw() {
    let diag = diag_with(json!({"tidemark": "two", "label": "z"}));
    let ExtRead::Raw { why, .. } = diag.extension("demoapp", &versions()) else {
        panic!("raw")
    };
    assert!(matches!(why, MigrateError::BadVersion { .. }), "{why:?}");
}

#[test]
fn test_an_extension_that_is_not_an_object_is_kept_raw() {
    let diag = diag_with(json!(["x"]));
    assert!(matches!(
        diag.extension("demoapp", &versions()),
        ExtRead::Raw { .. }
    ));
}

#[test]
fn test_a_line_with_no_extension_under_the_key_is_absent() {
    let diag = diag_with(json!({"tidemark": 2, "label": "y", "weight": 1}));
    assert_eq!(diag.extension("other", &versions()), ExtRead::Absent);
    let bare = match Reader::new().value(current_value()) {
        Read::Current(d) => d,
        other => panic!("{other:?}"),
    };
    assert_eq!(bare.extension("demoapp", &versions()), ExtRead::Absent);
}

#[test]
fn test_a_key_the_line_owns_is_never_an_applications_extension() {
    let diag = diag_with(json!({"tidemark": 2, "label": "y", "weight": 1}));
    for owned in ["args", "tidemark", "exit", "url", "rustc", "bug", "trace"] {
        assert_eq!(
            diag.extension(owned, &versions()),
            ExtRead::Absent,
            "{owned}"
        );
    }
}

#[test]
fn test_an_older_shape_migrated_from_before_the_line_has_no_extensions() {
    let Read::Current(diag) = Reader::new().line(r#"{"code":"a","args":{},"message":"m"}"#) else {
        panic!("current")
    };
    assert_eq!(diag.extension("demoapp", &versions()), ExtRead::Absent);
}
