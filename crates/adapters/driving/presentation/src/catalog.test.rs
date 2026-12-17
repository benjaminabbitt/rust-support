//! Messages from catalogs, and the code and args when there is none.

use coded_diagnostic::Report;

use super::Catalog;
use crate::{locale, LanguageIdentifier, Locales, Unrendered};

const DEMO: crate::Source = (
    "demo",
    "demo-gave-up = gave up after { $attempts } attempts: { $error }\n\
     demo-busy = the store { $path } is busy\n\
     demo-events = { $n ->\n    [one] one event\n   *[other] { $n } events\n}\n",
);

fn catalog() -> Catalog {
    Catalog::en_us(&[DEMO]).expect("the demo catalog loads")
}

fn busy() -> Report {
    Report::new("demo-busy").arg("path", "/db")
}

#[test]
fn test_a_message_is_the_catalogs_filled_from_the_args_without_isolation_marks() {
    assert_eq!(
        catalog().render(&busy()),
        Ok("the store /db is busy".to_string())
    );
}

#[test]
fn test_a_nested_cause_is_rendered_from_the_catalog_too() {
    let gave_up = Report::new("demo-gave-up")
        .arg("attempts", 10u32)
        .arg("error", coded_diagnostic::Arg::nested(&busy()));
    assert_eq!(
        catalog().message(&gave_up),
        "gave up after 10 attempts: the store /db is busy"
    );
}

/// A list fills its placeable with each error's own message, in order:
/// the error that started it comes first and none hides another.
#[test]
fn test_a_list_is_each_errors_message_in_order() {
    let gave_up = Report::new("demo-gave-up").arg("attempts", 2u32).arg(
        "error",
        coded_diagnostic::Arg::list(&[busy(), Report::new("demo-busy").arg("path", "/wal")]),
    );
    assert_eq!(
        catalog().message(&gave_up),
        "gave up after 2 attempts: the store /db is busy; the store /wal is busy"
    );
}

/// A list no catalog has a message for is its length under its name, then
/// each error as a nested cause under `<name>.<index>`.
#[test]
fn test_a_list_no_catalog_has_is_its_length_then_each_error_by_index() {
    let unknown = Report::new("demo-unknown").arg(
        "errors",
        coded_diagnostic::Arg::list(&[busy(), Report::new("demo-x").arg("n", 3u64)]),
    );
    assert_eq!(
        catalog().message(&unknown),
        "demo-unknown errors=[2] errors.0=demo-busy errors.0.path=/db errors.1=demo-x errors.1.n=3"
    );
}

// No English crosses. A diagnostic no catalog has a message for is shown
// as its key and args (as coded-diagnostic's `display` writes it), never English: a
// text value is quoted where it would not parse back, a nested cause is
// its code under the arg's name and its own args under `<name>.`.

#[test]
fn test_a_nested_cause_no_catalog_has_is_its_code_and_args() {
    let gave_up = Report::new("demo-gave-up").arg("attempts", 10u32).arg(
        "error",
        coded_diagnostic::Arg::nested(
            &Report::new("demo-store-unavailable")
                .arg("errno", 10u64)
                .arg("ext_err_txt", "disk I/O error"),
        ),
    );
    assert_eq!(
        catalog().render(&gave_up),
        Ok(
            r#"gave up after 10 attempts: demo-store-unavailable errno=10 ext_err_txt="disk I/O error""#
                .to_string()
        )
    );
}

#[test]
fn test_an_unknown_code_is_unrendered_and_its_message_is_its_code() {
    let unknown = Report::new("demo-nothing");
    assert_eq!(
        catalog().render(&unknown),
        Err(Unrendered::Unknown {
            code: "demo-nothing".to_string()
        })
    );
    assert_eq!(catalog().message(&unknown), "demo-nothing");
}

#[test]
fn test_an_unknown_codes_message_is_its_code_and_args_ambiguous_values_quoted() {
    let inner = Report::new("demo-inner").arg("path", "/a b");
    let unknown = Report::new("demo-nothing")
        .arg("path", "/db")
        .arg("empty", "")
        .arg("said", r#"a "b" \ c=d"#)
        .arg("n", -3i64)
        .arg("cause", coded_diagnostic::Arg::nested(&inner));
    assert_eq!(
        catalog().message(&unknown),
        r#"demo-nothing path=/db empty="" said="a \"b\" \\ c=d" n=-3 cause=demo-inner cause.path="/a b""#
    );
}

#[test]
fn test_a_missing_arg_is_unformattable_and_its_message_is_its_code_and_args() {
    let bare = Report::new("demo-busy");
    match catalog().render(&bare) {
        Err(Unrendered::Unformattable { code, detail }) => {
            assert_eq!(code, "demo-busy");
            assert!(detail.contains("path"), "{detail}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(catalog().message(&bare), "demo-busy");
}

fn events(n: impl Into<coded_diagnostic::Arg>) -> String {
    let report = Report::new("demo-events").arg("n", n);
    catalog().render(&report).unwrap()
}

#[test]
fn test_numbers_select_plurals() {
    assert_eq!(events(1i64), "one event");
    assert_eq!(events(1u64), "one event");
    assert_eq!(events(3u64), "3 events");
    assert_eq!(events(-3i64), "-3 events");
}

#[test]
fn test_a_number_too_large_for_a_float_is_shown_exactly() {
    let big = (1u64 << 60) + 1;
    assert_eq!(events(big), "1152921504606846977 events");
    assert_eq!(events(-(big as i64)), "-1152921504606846977 events");
}

#[test]
fn test_a_catalog_that_does_not_parse_is_refused_by_name() {
    let error = Catalog::en_us(&[DEMO, ("broken", "broken-x = { $")])
        .err()
        .expect("refused");
    assert_eq!(error.source, "broken");
    assert!(!error.detail.is_empty());
}

#[test]
fn test_a_message_two_catalogs_hold_is_refused() {
    let error = Catalog::en_us(&[DEMO, ("again", "demo-busy = again\n")])
        .err()
        .expect("refused");
    assert_eq!(error.source, "again");
    assert!(error.detail.contains("demo-busy"), "{}", error.detail);
}

#[test]
fn test_a_catalog_can_be_shared_between_threads() {
    fn shared<T: Send + Sync>(_: &T) {}
    shared(&catalog());
}

// A catalog in a requested locale: each message from that locale's
// catalogs, falling back to en-US's for any it lacks. Only en-US ships;
// the de-DE here is a test fixture, nowhere else.

/// DEMO in every locale it has: en-US, and a de-DE translating one
/// message.
const DEMO_LOCALES: Locales = (
    "demo",
    &[
        ("de-DE", "demo-busy = der Speicher { $path } ist belegt\n"),
        ("en-US", DEMO.1),
    ],
);

fn locale(tag: &str) -> LanguageIdentifier {
    tag.parse().expect("a locale")
}

fn in_locale(tag: &str) -> Catalog {
    Catalog::for_locale(&locale(tag), &[DEMO_LOCALES]).expect("the demo catalogs load")
}

#[test]
fn test_a_locales_message_is_its_own_and_the_rest_fall_back_to_en_us() {
    let german = in_locale("de-DE");
    assert_eq!(
        german.render(&busy()),
        Ok("der Speicher /db ist belegt".to_string())
    );
    let gave_up = Report::new("demo-gave-up")
        .arg("attempts", 10u32)
        .arg("error", coded_diagnostic::Arg::nested(&busy()));
    assert_eq!(
        german.message(&gave_up),
        "gave up after 10 attempts: der Speicher /db ist belegt",
        "the message falls back, its nested cause is translated"
    );
    let unknown = crate::UnknownFormat {
        value: "xml".to_string(),
    };
    assert_eq!(
        german.render(&unknown),
        Ok(format!(
            "the format xml is not one of {}",
            crate::FORMATS_SAID
        )),
        "this crate's own messages fall back too"
    );
}

#[test]
fn test_a_locale_of_the_same_language_is_the_nearest_one_offered() {
    assert_eq!(
        in_locale("de-AT").render(&busy()),
        Ok("der Speicher /db ist belegt".to_string())
    );
    assert_eq!(
        in_locale("de").render(&busy()),
        Ok("der Speicher /db ist belegt".to_string())
    );
}

#[test]
fn test_a_locale_no_catalog_offers_is_en_us() {
    assert_eq!(
        in_locale("fr-FR").render(&busy()),
        Ok("the store /db is busy".to_string())
    );
}

#[test]
fn test_en_us_is_the_same_as_asking_for_en_us() {
    let asked = Catalog::for_locale(&locale::fallback(), &[DEMO_LOCALES]).unwrap();
    let gave_up = Report::new("demo-gave-up")
        .arg("attempts", 1u32)
        .arg("error", coded_diagnostic::Arg::nested(&busy()));
    let mut samples = crate::diagnostic_samples();
    for report in [
        busy(),
        gave_up,
        Report::new("demo-events").arg("n", 1u32),
        Report::new("demo-nothing"),
    ] {
        samples.push(Box::new(report));
    }
    for sample in &samples {
        assert_eq!(
            asked.render(&**sample),
            catalog().render(&**sample),
            "{}",
            sample.code()
        );
    }
}

#[test]
fn test_a_locales_catalog_is_refused_as_en_us_catalogs_are() {
    let broken: Locales = ("broken", &[("de-DE", "broken-x = { $")]);
    let error = Catalog::for_locale(&locale("de-DE"), &[DEMO_LOCALES, broken])
        .err()
        .expect("refused");
    assert_eq!(error.source, "broken");
    assert!(!error.detail.is_empty());

    let again: Locales = ("again", &[("de-DE", "demo-busy = nochmals\n")]);
    let error = Catalog::for_locale(&locale("de-DE"), &[DEMO_LOCALES, again])
        .err()
        .expect("refused");
    assert_eq!(error.source, "again");
    assert!(error.detail.contains("demo-busy"), "{}", error.detail);
}

#[test]
fn test_a_catalog_whose_locale_does_not_parse_is_refused_by_name() {
    let odd: Locales = ("odd", &[("not a locale", "odd-x = y\n")]);
    let error = Catalog::for_locale(&locale::fallback(), &[DEMO_LOCALES, odd])
        .err()
        .expect("refused");
    assert_eq!(error.source, "odd");
    assert!(
        error.detail.starts_with("not a locale: "),
        "{}",
        error.detail
    );
}

#[test]
fn test_a_locales_catalog_holds_its_plural_rules() {
    let few: Locales = (
        "few",
        &[(
            "pl-PL",
            "few-n = { $n ->\n    [one] jeden\n    [few] kilka\n   *[other] wiele\n}\n",
        )],
    );
    let polish = Catalog::for_locale(&locale("pl-PL"), &[few]).unwrap();
    assert_eq!(
        polish.render(&Report::new("few-n").arg("n", 3u32)),
        Ok("kilka".to_string())
    );
}

mod line {
    //! A diagnostic as a line: `Catalog::fix`, `line` and `child`.

    use coded_diagnostic::{Docs, Report, Severity};
    use serde_json::{json, Value};

    use crate::{Catalog, Fingerprint};

    const SOURCE: crate::Source = (
        "demo",
        "demo-busy = the store { $path } is busy\n\
         demo-busy-fix = close the other { $path } user\n\
         demo-blank = nothing happened\n\
         demo-blank-fix = { \"\" }\n\
         demo-wrapped = it wrapped: { $error }\n\
         demo-also = also { $path }\n",
    );

    fn catalog() -> Catalog {
        Catalog::en_us(&[SOURCE]).expect("the catalog loads")
    }

    fn busy() -> Report {
        Report::new("demo-busy").arg("path", "/db")
    }

    const DOCS: [(&str, Docs); 1] = [("demo", Docs::anchored("https://docs.test/demo.md"))];

    #[test]
    fn test_the_fix_is_the_codes_fix_message() {
        assert_eq!(
            catalog().fix(&busy()),
            Some("close the other /db user".to_string())
        );
    }

    #[test]
    fn test_no_fix_message_is_no_fix() {
        assert_eq!(
            catalog().fix(&Report::new("demo-also").arg("path", "x")),
            None
        );
    }

    #[test]
    fn test_a_fix_that_says_nothing_is_no_fix() {
        assert_eq!(catalog().fix(&Report::new("demo-blank")), None);
    }

    #[test]
    fn test_a_line_carries_the_diagnostics_message_code_and_source() {
        let line = catalog().line("prog", &busy(), &DOCS);
        assert_eq!(line.source, "prog");
        assert_eq!(line.message, "the store /db is busy");
        assert_eq!(line.code, "demo-busy");
        assert_eq!(line.level, Severity::Error);
        assert_eq!(line.id, None);
        assert_eq!(line.fingerprint, None);
    }

    #[test]
    fn test_a_lines_level_is_the_diagnostics_severity() {
        let warning = busy().with_severity(Severity::Warn);
        assert_eq!(catalog().line("p", &warning, &DOCS).level, Severity::Warn);
    }

    #[test]
    fn test_a_line_carries_the_diagnostics_tags_and_fingerprint() {
        let tagged = busy().with_tag("deprecated").with_identity(["path"]);
        let line = catalog().line("p", &tagged, &DOCS);
        assert_eq!(line.tags, ["deprecated"]);
        assert_eq!(line.fingerprint, Fingerprint::of(&tagged));
        assert!(line.fingerprint.is_some());
    }

    #[test]
    fn test_a_lines_fix_is_an_info_child_without_a_code() {
        let line = catalog().line("p", &busy(), &DOCS);
        assert_eq!(line.children.len(), 1);
        assert_eq!(line.children[0].message, "close the other /db user");
        assert_eq!(line.children[0].level, Severity::Info);
        assert_eq!(line.children[0].code, None);
    }

    #[test]
    fn test_related_diagnostics_are_children_before_the_fix() {
        let also = Report::new("demo-also")
            .arg("path", "/x")
            .with_severity(Severity::Info);
        let line = catalog().line("p", &busy().with_related(&also), &DOCS);
        let said: Vec<(&str, Severity, Option<&str>)> = line
            .children
            .iter()
            .map(|c| (c.message.as_str(), c.level, c.code.as_deref()))
            .collect();
        assert_eq!(
            said,
            [
                ("also /x", Severity::Info, Some("demo-also")),
                ("close the other /db user", Severity::Info, None),
            ]
        );
    }

    #[test]
    fn test_a_child_is_its_message_code_level_and_its_own_fix() {
        let child = catalog().child(&busy());
        assert_eq!(child.message, "the store /db is busy");
        assert_eq!(child.code.as_deref(), Some("demo-busy"));
        assert_eq!(child.level, Severity::Error);
        assert_eq!(child.children.len(), 1);
        assert_eq!(child.children[0].level, Severity::Info);
    }

    #[test]
    fn test_the_args_are_the_diagnostics_with_a_cause_nested() {
        let wrapped =
            Report::new("demo-wrapped").arg("error", coded_diagnostic::Arg::nested(&busy()));
        let line = catalog().line("p", &wrapped, &DOCS);
        let value = serde_json::to_value(&line).unwrap();
        assert_eq!(
            value["ext"]["args"],
            json!({"error": {
                "code": "demo-busy",
                "args": {"path": "/db"},
                "message": "the store /db is busy"
            }})
        );
        assert_eq!(value["message"], "it wrapped: the store /db is busy");
    }

    #[test]
    fn test_the_url_is_the_crates_docs_unless_the_diagnostic_has_its_own() {
        let line = catalog().line("p", &busy(), &DOCS);
        let value = serde_json::to_value(&line).unwrap();
        assert_eq!(
            value["ext"]["url"],
            json!("https://docs.test/demo.md#demo-busy")
        );
        let own = busy().with_url("https://own.test/x");
        let value = serde_json::to_value(catalog().line("p", &own, &DOCS)).unwrap();
        assert_eq!(value["ext"]["url"], json!("https://own.test/x"));
        let value = serde_json::to_value(catalog().line("p", &busy(), &[])).unwrap();
        assert!(value["ext"].get("url").is_none(), "{value}");
    }

    #[test]
    fn test_a_line_from_the_catalog_is_sealed_with_its_plain_text() {
        let line = catalog().line("prog", &busy(), &DOCS);
        assert_eq!(
            line.rendered.as_deref(),
            Some("prog: error: the store /db is busy\n  note: close the other /db user\n")
        );
        let value: Value = serde_json::to_value(&line).unwrap();
        assert_eq!(
            value["rendered"],
            line.rendered.clone().map_or(Value::Null, Value::from)
        );
    }
}
