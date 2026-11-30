//! A diagnostic as read from the current line.

use serde_json::json;

use super::DiagExt;

#[test]
fn test_every_key_of_ext_the_line_does_not_own_is_an_applications_extension() {
    let ext: DiagExt = serde_json::from_value(json!({
        "tidemark": 1,
        "args": {"a": 1},
        "exit": 2,
        "app": {"tidemark": 3},
        "other": {"tidemark": 1}
    }))
    .unwrap();
    assert_eq!(ext.tidemark, Some(1));
    assert_eq!(ext.exit, Some(2));
    let keys: Vec<&str> = ext.applications.keys().map(String::as_str).collect();
    assert_eq!(keys, ["app", "other"]);
}

#[test]
fn test_an_ext_with_nothing_is_empty() {
    let ext: DiagExt = serde_json::from_value(json!({})).unwrap();
    assert_eq!(ext, DiagExt::default());
}
