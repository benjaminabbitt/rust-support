use super::*;

#[derive(Clone, Debug)]
struct Inner;

impl fmt::Display for Inner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("inner")
    }
}

impl Diagnostic for Inner {
    fn code(&self) -> &str {
        "test-inner"
    }
    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("n", 3u32.into())]
    }
}

#[test]
fn a_report_captures_code_args_and_nested_causes() {
    let r = Report::new("test-outer")
        .arg("path", "a/b.yaml")
        .arg("cause", Arg::nested(&Inner));
    let again = Report::of(&r);
    assert_eq!(again, r);
    assert_eq!(again.code(), "test-outer");
    assert_eq!(
        again.to_string(),
        "test-outer path=a/b.yaml cause=test-inner cause.n=3"
    );
    let args = again.args();
    assert_eq!(args.len(), 2);
    assert!(matches!(&args[0], ("path", Arg::Str(s)) if s == "a/b.yaml"));
    match &args[1] {
        ("cause", Arg::Nested(d)) => {
            assert_eq!(d.code(), "test-inner");
            assert!(matches!(d.args()[..], [("n", Arg::Uint(3))]));
            assert_eq!(d.to_string(), "test-inner n=3");
        }
        other => panic!("{other:?}"),
    }
}

/// Inner's code and args, with other English.
#[derive(Clone, Debug)]
struct Reworded;

impl fmt::Display for Reworded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("inner, reworded")
    }
}

impl Diagnostic for Reworded {
    fn code(&self) -> &str {
        "test-inner"
    }
    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("n", 3u32.into())]
    }
}

/// A report is its code and its args, never rendered text: two
/// diagnostics alike in both are one report, whatever English each
/// renders. The text is produced only where it is displayed, from the
/// catalog.
#[test]
fn a_report_is_its_code_and_args_and_keeps_no_rendered_text() {
    assert_eq!(Report::of(&Inner), Report::of(&Reworded));
}

/// A report's `Display` is its code, then its args (` name=value` each), a
/// nested cause flattened as on the wire (`name=code`, then
/// `name.arg=value`): never English. English comes only
/// from a catalog keyed by the code, where the report is shown.
#[test]
fn a_reports_display_is_its_code_and_args_flattened() {
    let r = Report::new("test-outer")
        .arg("path", "a/b.yaml")
        .arg("count", 2u32)
        .arg("delta", -1i32)
        .arg("cause", Arg::nested(&Inner));
    assert_eq!(
        r.to_string(),
        "test-outer path=a/b.yaml count=2 delta=-1 cause=test-inner cause.n=3"
    );
    assert_eq!(Report::of(&Inner).to_string(), "test-inner n=3");
}

/// A value that would not parse back is quoted (the display
/// rule): one empty, or holding whitespace, `=`, `"` or `\`, is written
/// double-quoted, its `"` and `\` escaped with a backslash, a nested
/// cause's too; any other value stays bare.
#[test]
fn a_value_that_would_not_parse_back_is_quoted() {
    let cause = Report::new("test-io").arg("ext_err_txt", "database is locked");
    let r = Report::new("test-outer")
        .arg("empty", "")
        .arg("pair", "k=v")
        .arg("said", "say \"hi\"")
        .arg("path", "C:\\dir")
        .arg("tab", "a\tb")
        .arg("bare", "account/7-x_y.z")
        .arg("n", -1i32)
        .arg("cause", Arg::nested(&cause));
    assert_eq!(
        r.to_string(),
        "test-outer empty=\"\" pair=\"k=v\" said=\"say \\\"hi\\\"\" path=\"C:\\\\dir\" \
         tab=\"a\tb\" bare=account/7-x_y.z n=-1 cause=test-io \
         cause.ext_err_txt=\"database is locked\""
    );
}

/// A code is the calling crate's package name, a dash and the suffix, read
/// when that crate compiles: nothing spells the name, so a renamed crate's
/// codes follow it. One literal, so it serves in a `const` and `concat!`.
#[test]
fn a_code_is_its_crates_package_name_a_dash_and_its_suffix() {
    const CODE: &str = crate::code!("too-new");
    assert_eq!(
        CODE.strip_prefix(env!("CARGO_PKG_NAME")),
        Some("-too-new"),
        "{CODE}"
    );
    assert_eq!(
        concat!(crate::code!("gap"), " from=1"),
        format!("{}-gap from=1", env!("CARGO_PKG_NAME"))
    );
}

/// Only the two required methods: every default is the trait's.
#[derive(Clone, Debug)]
struct Bare;

impl fmt::Display for Bare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        display(self, f)
    }
}

impl Diagnostic for Bare {
    fn code(&self) -> &str {
        "test-bare"
    }
    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("n", 1u32.into())]
    }
}

#[test]
fn test_diagnostic_defaults_are_an_error_with_nothing_attached() {
    assert_eq!(Bare.severity(), Severity::Error);
    assert_eq!(Bare.url(), None);
    assert!(Bare.related().is_empty());
    assert!(Bare.tags().is_empty());
    assert_eq!(Bare.identity(), None);
}

#[test]
fn test_report_new_has_the_defaults() {
    let r = Report::new("test-r");
    assert_eq!(r.severity(), Severity::Error);
    assert_eq!(r.url(), None);
    assert!(r.related().is_empty());
    assert!(r.tags().is_empty());
    assert_eq!(r.identity(), None);
}

#[test]
fn test_report_builders_set_what_the_trait_answers() {
    let r = Report::new("test-r")
        .arg("path", "a")
        .arg("line", 3u32)
        .with_severity(Severity::Warn)
        .with_url("https://example.test/r")
        .with_tag("deprecated")
        .with_tag("ns:key=value")
        .with_identity(["path"])
        .with_related(&Report::new("test-other"));
    assert_eq!(r.severity(), Severity::Warn);
    assert_eq!(r.url().as_deref(), Some("https://example.test/r"));
    assert_eq!(r.tags(), ["deprecated", "ns:key=value"]);
    assert_eq!(r.identity(), Some(vec!["path"]));
    assert_eq!(r.related().len(), 1);
    assert_eq!(r.related()[0].code(), "test-other");
}

/// A diagnostic that overrides every default, with a related one of its own.
#[derive(Debug)]
struct Rich {
    inner: Report,
}

impl fmt::Display for Rich {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        display(self, f)
    }
}

impl Diagnostic for Rich {
    fn code(&self) -> &str {
        "test-rich"
    }
    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("k", "v".into())]
    }
    fn severity(&self) -> Severity {
        Severity::Info
    }
    fn url(&self) -> Option<String> {
        Some("https://example.test/rich".to_string())
    }
    fn related(&self) -> Vec<&dyn Diagnostic> {
        vec![&self.inner]
    }
    fn tags(&self) -> Vec<&str> {
        vec!["a", "b=c"]
    }
    fn identity(&self) -> Option<Vec<&str>> {
        Some(vec!["k"])
    }
}

#[test]
fn test_report_of_captures_severity_url_tags_identity_and_related() {
    let deep = Report::new("test-deep").with_severity(Severity::Debug);
    let mid = Report::new("test-mid")
        .with_severity(Severity::Fatal)
        .with_related(&deep);
    let rich = Rich { inner: mid };
    let r = Report::of(&rich);
    assert_eq!(r.severity(), Severity::Info);
    assert_eq!(r.url().as_deref(), Some("https://example.test/rich"));
    assert_eq!(r.tags(), ["a", "b=c"]);
    assert_eq!(r.identity(), Some(vec!["k"]));
    // Related, recursively.
    let mid = r.related();
    assert_eq!(mid.len(), 1);
    assert_eq!(mid[0].code(), "test-mid");
    assert_eq!(mid[0].severity(), Severity::Fatal);
    let deep = mid[0].related();
    assert_eq!(deep.len(), 1);
    assert_eq!(deep[0].severity(), Severity::Debug);
    // And what it captured is itself, held by value.
    assert_eq!(Report::of(&r), r);
}

#[test]
fn test_report_display_ignores_severity_url_tags_identity_and_related() {
    let plain = Report::new("test-r").arg("n", 1u32);
    let rich = plain
        .clone()
        .with_severity(Severity::Fatal)
        .with_url("u")
        .with_tag("t")
        .with_identity(["n"])
        .with_related(&Report::new("test-x"));
    assert_eq!(rich.to_string(), "test-r n=1");
    assert_eq!(rich.to_string(), plain.to_string());
}

#[test]
fn test_report_of_a_nested_cause_keeps_the_cause_severity() {
    #[derive(Clone, Debug)]
    struct Warned;
    impl fmt::Display for Warned {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            display(self, f)
        }
    }
    impl Diagnostic for Warned {
        fn code(&self) -> &str {
            "test-warned"
        }
        fn args(&self) -> Vec<(&str, Arg)> {
            vec![]
        }
        fn severity(&self) -> Severity {
            Severity::Warn
        }
    }
    let r = Report::new("test-outer").arg("cause", Arg::nested(&Warned));
    let again = Report::of(&r);
    match &again.args()[0] {
        ("cause", Arg::Nested(d)) => assert_eq!(d.severity(), Severity::Warn),
        other => panic!("{other:?}"),
    }
}

/// A list keeps every error in the order it happened, through a report and
/// back, so the error that started it is never replaced by a later one
/// (the failure of its cleanup, say).
#[test]
fn test_a_report_captures_a_list_in_order() {
    let r = Report::new("test-outer").arg(
        "errors",
        Arg::list(&[
            Report::new("test-first").arg("at", 3u64),
            Report::new("test-then").arg("cause", Arg::nested(&Inner)),
        ]),
    );
    let again = Report::of(&r);
    assert_eq!(again, r);
    match &again.args()[..] {
        [("errors", Arg::List(errors))] => {
            let codes: Vec<&str> = errors.iter().map(|e| e.code()).collect();
            assert_eq!(codes, ["test-first", "test-then"]);
            assert!(matches!(errors[0].args()[..], [("at", Arg::Uint(3))]));
        }
        other => panic!("{other:?}"),
    }
}

/// Two lists that differ only in order are two reports: the order is part
/// of what happened.
#[test]
fn test_a_list_in_another_order_is_another_report() {
    let a = Report::new("test-a");
    let b = Report::new("test-b");
    let ab = Report::new("test-outer").arg("errors", Arg::list(&[a.clone(), b.clone()]));
    let ba = Report::new("test-outer").arg("errors", Arg::list(&[b, a]));
    assert_ne!(ab, ba);
}

/// A list displays in brackets under its name, in the order the errors
/// happened, each error as its own code and args (a cause of its own
/// flattened under the element, as at the top), `, ` between: every error
/// is in the log line, the one that started it first, and an empty list
/// still shows its arg. There is no index: the order is the brackets'.
#[test]
fn test_a_list_displays_in_brackets_each_error_as_its_code_and_args_in_order() {
    let r = Report::new("test-outer").arg(
        "errors",
        Arg::list(&[
            Report::new("test-first").arg("at", 3u64),
            Report::new("test-then"),
            Report::new("test-last").arg("cause", Arg::nested(&Inner)),
        ]),
    );
    assert_eq!(
        r.to_string(),
        "test-outer errors=[test-first at=3, test-then, test-last cause=test-inner cause.n=3]"
    );
    let empty = Report::new("test-outer").arg("errors", Arg::List(Vec::new()));
    assert_eq!(empty.to_string(), "test-outer errors=[]");
}

/// A list inside a listed error is written the same way, in its own
/// brackets inside the outer ones: the nesting is the brackets', so the
/// line still parses back to the tree of errors.
#[test]
fn test_a_list_inside_a_listed_error_is_bracketed_within_it() {
    let inner = Report::new("test-cleanup").arg(
        "errors",
        Arg::list(&[Report::new("test-a").arg("n", 1u64), Report::new("test-b")]),
    );
    let r = Report::new("test-outer").arg(
        "errors",
        Arg::list(&[inner, Report::new("test-then").arg("at", 2u64)]),
    );
    assert_eq!(
        r.to_string(),
        "test-outer errors=[test-cleanup errors=[test-a n=1, test-b], test-then at=2]"
    );
}

/// A listed error's text values are quoted by the same rule as anywhere
/// else, and a value whose brackets would read as a list (one starting
/// with `[`, or with a bracket left unmatched) is quoted too, so the list
/// parses back; balanced brackets inside a value (a path `a.b[0].c`) stay
/// bare.
#[test]
fn test_a_listed_errors_values_are_quoted_where_they_would_not_parse_back() {
    let r = Report::new("test-outer").arg(
        "errors",
        Arg::list(&[
            Report::new("test-io").arg("ext_err_txt", "database is locked"),
            Report::new("test-at")
                .arg("path", "a.b[0].c")
                .arg("open", "x]")
                .arg("list", "[y]"),
        ]),
    );
    assert_eq!(
        r.to_string(),
        "test-outer errors=[test-io ext_err_txt=\"database is locked\", \
         test-at path=a.b[0].c open=\"x]\" list=\"[y]\"]"
    );
}
