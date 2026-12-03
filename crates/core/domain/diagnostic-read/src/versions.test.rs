//! A registry and its loaders.

use serde::Deserialize;
use serde_json::json;
use tidemark::{MigrateError, Registry};

use super::Versions;

#[derive(Deserialize)]
struct One {
    n: u32,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Two {
    n: u32,
    doubled: u32,
}

impl From<One> for Two {
    fn from(one: One) -> Two {
        Two {
            n: one.n,
            doubled: one.n * 2,
        }
    }
}

fn versions() -> Versions<Two> {
    let registry = Registry::<Two>::builder(1, 2)
        .forward::<One, Two>(1)
        .build()
        .unwrap();
    Versions::new(registry).load::<One>(1).load::<Two>(2)
}

#[test]
fn test_a_value_is_loaded_as_its_versions_type_and_carried_to_the_current_one() {
    let read = versions().read(1, &json!({"n": 4})).unwrap();
    assert_eq!(read.object, Two { n: 4, doubled: 8 });
    assert_eq!(read.applied, vec![1]);
}

#[test]
fn test_a_value_at_the_current_version_is_not_stepped() {
    let read = versions().read(2, &json!({"n": 4, "doubled": 1})).unwrap();
    assert_eq!(read.object, Two { n: 4, doubled: 1 });
    assert!(!read.migrated());
}

#[test]
fn test_a_version_with_no_loader_is_refused_by_name() {
    let registry = Registry::<Two>::builder(1, 2)
        .forward::<One, Two>(1)
        .build()
        .unwrap();
    let only_current = Versions::new(registry).load::<Two>(2);
    assert_eq!(
        only_current.read(1, &json!({"n": 1})).unwrap_err(),
        MigrateError::NoLoader { version: 1 }
    );
}

#[test]
fn test_a_version_the_registry_does_not_read_is_refused_before_loading() {
    assert_eq!(
        versions().read(3, &json!({})).unwrap_err(),
        MigrateError::TooNew {
            found: 3,
            current: 2
        }
    );
    assert_eq!(
        versions().read(0, &json!({})).unwrap_err(),
        MigrateError::TooOld {
            found: 0,
            oldest: 1
        }
    );
}

#[test]
fn test_a_value_that_is_not_the_versions_shape_is_undecodable_at_that_version() {
    let error = versions().read(1, &json!({"n": "x"})).unwrap_err();
    assert!(
        matches!(error, MigrateError::Undecodable { version: 1, .. }),
        "{error:?}"
    );
}

#[test]
fn test_the_registry_is_the_one_it_was_made_with() {
    assert_eq!(versions().registry().current(), 2);
}

#[test]
fn test_a_bad_stamp_names_what_it_is() {
    for (value, word) in [
        (json!("two"), "two"),
        (json!(1.5), "1.5"),
        (json!(-1), "-1"),
        (json!([]), "list"),
        (json!({}), "mapping"),
        (json!(true), "boolean"),
        (json!(null), "null"),
    ] {
        match super::stamp(&json!({ "tidemark": value })) {
            super::Stamp::Bad(found) => assert_eq!(found, word, "{value}"),
            _ => panic!("{value}: not a bad stamp"),
        }
    }
}
