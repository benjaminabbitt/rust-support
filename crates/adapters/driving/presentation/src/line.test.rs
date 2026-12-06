//! The line: its fields, their order, and its text form.

use coded_diagnostic::Severity;
use occurrence::{Counting, Mint};
use serde_json::{json, Value};

use super::{Bug, Child, Ext, Line, Rustc};
use crate::{Fingerprint, Style};

fn line() -> Line {
    Line {
        source: "demo".to_string(),
        message: "it broke".to_string(),
        code: "demo-broke".to_string(),
        level: Severity::Error,
        tags: Vec::new(),
        id: None,
        fingerprint: None,
        children: Vec::new(),
        rendered: None,
        ext: Ext::default(),
    }
}

fn child(level: Severity, message: &str) -> Child {
    Child {
        message: message.to_string(),
        code: None,
        level,
        children: Vec::new(),
        rendered: None,
    }
}

fn written(line: &Line) -> String {
    serde_json::to_string(line).expect("serializes")
}

#[test]
fn test_a_bare_line_is_its_version_source_message_code_severity_and_explicit_empties() {
    assert_eq!(
        written(&line()),
        concat!(
            r#"{"tidemark":1,"source":"demo","message":"it broke","code":"demo-broke","#,
            r#""severity_text":"ERROR","severity_number":17,"tags":[],"children":[],"rendered":null,"#,
            r#""ext":{"tidemark":1,"args":{}}}"#
        )
    );
}

#[test]
fn test_a_line_has_no_top_level_spans() {
    let value: Value = serde_json::from_str(&written(&line())).unwrap();
    assert!(value.get("spans").is_none(), "{value}");
}

#[test]
fn test_a_full_line_writes_its_fields_in_the_designed_order() {
    let mint = Counting::new();
    let id = mint.occurrence();
    let print = Fingerprint::of(
        &coded_diagnostic::Report::new("demo-broke")
            .arg("k", "v")
            .with_identity(["k"]),
    )
    .expect("a fingerprint");
    let full = Line {
        tags: vec!["deprecated".to_string()],
        id: Some(id),
        fingerprint: Some(print),
        children: vec![child(Severity::Info, "mend it")],
        rendered: Some("demo: error: it broke\n".to_string()),
        ..line()
    };
    let text = written(&full);
    let order = [
        "tidemark",
        "source",
        "message",
        "code",
        "severity_text",
        "severity_number",
        "tags",
        "id",
        "fingerprint",
        "children",
        "rendered",
        "ext",
    ];
    let at: Vec<usize> = order
        .iter()
        .map(|k| text.find(&format!("\"{k}\":")).unwrap_or(usize::MAX))
        .collect();
    assert!(at.iter().all(|a| *a != usize::MAX), "{text}");
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{text}");
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["id"], json!(id.to_string()));
    assert_eq!(value["fingerprint"], json!(print.to_string()));
    assert_eq!(value["tags"], json!(["deprecated"]));
}

#[test]
fn test_every_level_is_written_as_open_telemetry_text_and_number() {
    for level in Severity::ALL {
        let value: Value = serde_json::to_value(Line { level, ..line() }).unwrap();
        assert_eq!(value["severity_text"], json!(level.as_str()));
        assert_eq!(value["severity_number"], json!(level.number()));
        assert!(value.get("level").is_none(), "{value}");
    }
}

// The rustc view of a level: the mapping back, written beside the spans
// only where there are rustc's fields to carry it.
#[test]
fn test_ext_rustc_names_the_rustc_level_of_the_severity() {
    for (level, word) in [
        (Severity::Trace, "note"),
        (Severity::Debug, "note"),
        (Severity::Info, "note"),
        (Severity::Warn, "warning"),
        (Severity::Error, "error"),
        (Severity::Fatal, "error: internal compiler error"),
    ] {
        let said = Line {
            level,
            ext: Ext::default().with_rustc(Rustc::default()),
            ..line()
        };
        let value: Value = serde_json::to_value(said).unwrap();
        assert_eq!(value["ext"]["rustc"]["level"], json!(word), "{level}");
    }
}

#[test]
fn test_a_child_is_rustcs_child_without_spans() {
    let value = serde_json::to_value(child(Severity::Info, "mend it")).unwrap();
    assert_eq!(
        value,
        json!({"message": "mend it", "code": null, "severity_text": "INFO", "severity_number": 9, "children": [], "rendered": null})
    );
    let text = serde_json::to_string(&child(Severity::Info, "n")).unwrap();
    assert_eq!(
        text,
        r#"{"message":"n","code":null,"severity_text":"INFO","severity_number":9,"children":[],"rendered":null}"#
    );
}

#[test]
fn test_a_line_is_one_line_of_text_whatever_it_holds() {
    let nested = Child {
        children: vec![child(Severity::Info, "deeper")],
        ..child(Severity::Error, "outer")
    };
    let full = Line {
        children: vec![nested],
        ..line()
    };
    assert!(!written(&full).contains('\n'));
}

#[test]
fn test_sealing_sets_rendered_to_the_plain_text_form() {
    let sealed = line().seal();
    assert_eq!(sealed.rendered.as_deref(), Some("demo: error: it broke\n"));
}

#[test]
fn test_text_is_source_level_message() {
    for (level, word) in [
        (Severity::Trace, "trace"),
        (Severity::Debug, "debug"),
        (Severity::Info, "note"),
        (Severity::Warn, "warning"),
        (Severity::Error, "error"),
        (Severity::Fatal, "internal error"),
    ] {
        assert_eq!(
            Line { level, ..line() }.text(Style::PLAIN),
            format!("demo: {word}: it broke\n")
        );
    }
}

#[test]
fn test_a_bug_is_an_internal_error_with_its_report_after_it() {
    let bug = Line {
        level: Severity::Fatal,
        ext: Ext::default().with_bug(Bug {
            version: "1.2.3".to_string(),
            build: "abc1234".to_string(),
            os: "linux".to_string(),
            arch: "x86_64".to_string(),
            toolchain: "rustc 1.96.0".to_string(),
            backtrace: "0: main\n1: start".to_string(),
        }),
        ..line()
    };
    assert_eq!(
        bug.text(Style::PLAIN),
        concat!(
            "demo: internal error: it broke\n",
            "  version: 1.2.3\n",
            "  build: abc1234\n",
            "  os: linux x86_64\n",
            "  toolchain: rustc 1.96.0\n",
            "  backtrace:\n",
            "    0: main\n",
            "    1: start\n"
        )
    );
}

#[test]
fn test_a_bug_with_no_backtrace_says_none_was_captured() {
    let bug = Line {
        level: Severity::Fatal,
        ext: Ext::default().with_bug(Bug::default()),
        ..line()
    };
    assert!(
        bug.text(Style::PLAIN)
            .ends_with("  backtrace: none captured\n"),
        "{}",
        bug.text(Style::PLAIN)
    );
}

#[test]
fn test_children_are_indented_under_the_line_and_deeper_under_a_child() {
    let nested = Child {
        children: vec![child(Severity::Info, "deeper")],
        ..child(Severity::Error, "second reason")
    };
    let full = Line {
        children: vec![child(Severity::Info, "mend it"), nested],
        ..line()
    };
    assert_eq!(
        full.text(Style::PLAIN),
        concat!(
            "demo: error: it broke\n",
            "  note: mend it\n",
            "  error: second reason\n",
            "    note: deeper\n"
        )
    );
}

#[test]
fn test_colour_wraps_the_level_word_and_nothing_else() {
    let colour = Style {
        color: true,
        symbols: false,
    };
    assert_eq!(
        line().text(colour),
        "demo: \u{1b}[1;31merror\u{1b}[0m: it broke\n"
    );
    let warn = Line {
        level: Severity::Warn,
        ..line()
    };
    assert_eq!(
        warn.text(colour),
        "demo: \u{1b}[1;33mwarning\u{1b}[0m: it broke\n"
    );
    let bug = Line {
        level: Severity::Fatal,
        ext: Ext::default().with_bug(Bug::default()),
        ..line()
    };
    assert!(
        bug.text(colour)
            .starts_with("demo: \u{1b}[1;35minternal error\u{1b}[0m: it broke\n"),
        "{}",
        bug.text(colour)
    );
}

#[test]
fn test_each_level_has_its_own_colour() {
    let colour = Style {
        color: true,
        symbols: false,
    };
    let mut codes = Vec::new();
    for level in [
        Severity::Debug,
        Severity::Info,
        Severity::Warn,
        Severity::Error,
        Severity::Fatal,
    ] {
        let text = Line { level, ..line() }.text(colour);
        let code = text
            .split("\u{1b}[")
            .nth(1)
            .unwrap()
            .split('m')
            .next()
            .unwrap()
            .to_string();
        assert!(!codes.contains(&code), "{level}: {text:?}");
        codes.push(code);
    }
}

#[test]
fn test_symbols_sit_beside_the_level_word_inside_the_colour() {
    let both = Style {
        color: true,
        symbols: true,
    };
    assert_eq!(
        line().text(both),
        "demo: \u{1b}[1;31m\u{2716}\u{FE0E} error\u{1b}[0m: it broke\n"
    );
}

#[test]
fn test_symbols_never_appear_without_colour() {
    let symbols_only = Style {
        color: false,
        symbols: true,
    };
    assert_eq!(line().text(symbols_only), "demo: error: it broke\n");
}

#[test]
fn test_children_are_coloured_too() {
    let colour = Style {
        color: true,
        symbols: false,
    };
    let full = Line {
        children: vec![child(Severity::Info, "mend it")],
        ..line()
    };
    assert!(
        full.text(colour)
            .ends_with("  \u{1b}[1;32mnote\u{1b}[0m: mend it\n"),
        "{}",
        full.text(colour)
    );
}
