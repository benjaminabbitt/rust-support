//! The view of a line of any version.

use coded_diagnostic::Severity;
use serde_json::json;

use super::View;

#[test]
fn test_a_view_needs_an_object_with_a_string_message() {
    assert_eq!(View::of(&json!("text")), None);
    assert_eq!(View::of(&json!({"severity_text": "ERROR"})), None);
    assert_eq!(View::of(&json!({"message": 3})), None);
}

#[test]
fn test_a_view_of_a_bare_message_has_nothing_else() {
    assert_eq!(
        View::of(&json!({"message": "m"})),
        Some(View {
            source: None,
            message: "m".into(),
            code: None,
            level: None,
            children: Vec::new(),
            rendered: None,
        })
    );
}

#[test]
fn test_a_code_is_a_string_or_a_rustc_codes_code_and_nothing_else() {
    let code = |value| {
        View::of(&json!({"message": "m", "code": value}))
            .unwrap()
            .code
    };
    assert_eq!(code(json!("a-b")), Some("a-b".into()));
    assert_eq!(
        code(json!({"code": "E0001", "explanation": null})),
        Some("E0001".into())
    );
    assert_eq!(code(json!({"explanation": "x"})), None);
    assert_eq!(code(json!(7)), None);
    assert_eq!(code(json!(null)), None);
}

#[test]
fn test_a_level_is_a_word_this_reader_knows_and_otherwise_none() {
    let level = |value| {
        View::of(&json!({"message": "m", "severity_text": value}))
            .unwrap()
            .level
    };
    assert_eq!(level(json!("FATAL")), Some(Severity::Fatal));
    assert_eq!(level(json!("bug")), None);
    assert_eq!(level(json!("fatal")), None);
    assert_eq!(level(json!(1)), None);
}

#[test]
fn test_children_are_views_and_a_child_that_has_no_message_is_left_out() {
    let view = View::of(&json!({
        "message": "m",
        "children": [
            {"message": "a", "severity_text": "INFO", "children": [{"message": "deep"}]},
            {"severity_text": "INFO"},
            "stray",
            {"message": "b"}
        ]
    }))
    .unwrap();
    let messages: Vec<&str> = view.children.iter().map(|c| c.message.as_str()).collect();
    assert_eq!(messages, ["a", "b"]);
    assert_eq!(view.children[0].children[0].message, "deep");
    assert_eq!(view.children[0].level, Some(Severity::Info));
}

#[test]
fn test_a_source_and_a_rendered_text_are_kept_when_strings() {
    let view = View::of(&json!({"message": "m", "source": "p", "rendered": "r\n"})).unwrap();
    assert_eq!(view.source.as_deref(), Some("p"));
    assert_eq!(view.rendered.as_deref(), Some("r\n"));
    let odd = View::of(&json!({"message": "m", "source": 1, "rendered": []})).unwrap();
    assert_eq!((odd.source, odd.rendered), (None, None));
}
