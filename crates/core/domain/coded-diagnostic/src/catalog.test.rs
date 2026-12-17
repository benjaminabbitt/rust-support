use super::*;
use crate::Report;

const CATALOG: &str = r#"# A comment.
## A group comment.

demo-plain = no args at all
demo-one = line { $line }: "{ $key }" twice
demo-select =
    stream { $stream } holds { $actual ->
        [one] one event
       *[other] { $actual } events
    }
demo-literal = expected , or {"}"} and not {"$fake"}
demo-attr = top
    .hint = see { $path }
-demo-term = a term { $ignored }
demo-call = { NUMBER($count) } items
"#;

fn vars(c: &Catalog, id: &str) -> Vec<String> {
    c.variables(id)
        .unwrap_or_else(|| panic!("{id} missing"))
        .iter()
        .cloned()
        .collect()
}

#[test]
fn a_catalog_is_its_messages_and_the_variables_each_uses() {
    let c = Catalog::parse(CATALOG).expect("parses");
    let ids: Vec<&str> = c.ids().collect();
    assert_eq!(
        ids,
        [
            "demo-attr",
            "demo-call",
            "demo-literal",
            "demo-one",
            "demo-plain",
            "demo-select"
        ]
    );
    assert!(vars(&c, "demo-plain").is_empty());
    assert_eq!(vars(&c, "demo-one"), ["key", "line"]);
    assert_eq!(vars(&c, "demo-select"), ["actual", "stream"]);
    // A string literal's text is not a variable.
    assert!(vars(&c, "demo-literal").is_empty());
    // An attribute's variables are its message's.
    assert_eq!(vars(&c, "demo-attr"), ["path"]);
    assert_eq!(vars(&c, "demo-call"), ["count"]);
    // A term is no message.
    assert_eq!(c.variables("-demo-term"), None);
    assert_eq!(c.variables("demo-term"), None);
}

#[test]
fn a_message_twice_or_a_line_that_is_no_entry_is_refused() {
    let twice = Catalog::parse("a-b = one\na-b = two\n").unwrap_err();
    assert_eq!(
        twice,
        [Problem::MessageTwice {
            id: "a-b".to_string()
        }]
    );
    let junk = Catalog::parse("a-b = one\nnot an entry\n# fine\nc = { $x\n").unwrap_err();
    assert_eq!(
        junk,
        [Problem::Syntax { line: 2 }, Problem::Syntax { line: 4 }]
    );
    // An empty value is no message.
    assert_eq!(
        Catalog::parse("a-b =\n").unwrap_err(),
        [Problem::Syntax { line: 1 }]
    );
}

#[derive(Clone, Debug)]
struct Shown(Report, &'static str);

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.1)
    }
}

impl Diagnostic for Shown {
    fn code(&self) -> &str {
        self.0.code()
    }
    fn args(&self) -> Vec<(&str, Arg)> {
        self.0.args()
    }
}

fn boxed(d: impl Diagnostic + 'static) -> Box<dyn Diagnostic> {
    Box::new(d)
}

const SMALL: &str = "demo-one = line { $line }: { $key }\ndemo-plain = plain\n";

#[test]
fn samples_that_match_their_catalog_exactly_pass() {
    let samples = [
        boxed(Report::new("demo-one").arg("line", 3u32).arg("key", "a")),
        boxed(Report::new("demo-plain")),
    ];
    assert_eq!(check("demo", SMALL, &samples), []);
}

#[test]
fn every_way_a_sample_and_its_catalog_disagree_is_reported() {
    let samples = [
        // No message.
        boxed(Report::new("demo-absent")),
        // Its message uses `key`, which it does not give, and it gives
        // `extra`.
        boxed(Report::new("demo-one").arg("line", 1u32).arg("extra", 2u32)),
        // An arg twice.
        boxed(Report::new("demo-plain").arg("n", 1u32).arg("n", 2u32)),
        // Not this crate's prefix, and not kebab-case.
        boxed(Report::new("other-plain")),
        boxed(Report::new("demo-Upper")),
        boxed(Report::new("demo-")),
        boxed(Report::new("demo--x")),
        // English in its Display.
        boxed(Shown(Report::new("demo-plain"), "a plain error")),
    ];
    let problems = check("demo", SMALL, &samples);
    let s = |x: &str| x.to_string();
    assert_eq!(
        problems,
        [
            Problem::NoMessage {
                code: s("demo-absent")
            },
            Problem::ArgsDiffer {
                code: s("demo-one"),
                message: vec![s("key"), s("line")],
                error: vec![s("extra"), s("line")],
            },
            Problem::ArgTwice {
                code: s("demo-plain"),
                arg: s("n")
            },
            Problem::ArgsDiffer {
                code: s("demo-plain"),
                message: vec![],
                error: vec![s("n")],
            },
            Problem::BadCode {
                code: s("other-plain")
            },
            Problem::NoMessage {
                code: s("other-plain")
            },
            Problem::BadCode {
                code: s("demo-Upper")
            },
            Problem::NoMessage {
                code: s("demo-Upper")
            },
            Problem::BadCode { code: s("demo-") },
            Problem::NoMessage { code: s("demo-") },
            Problem::BadCode { code: s("demo--x") },
            Problem::NoMessage { code: s("demo--x") },
            Problem::NotKeyed {
                code: s("demo-plain"),
                shown: s("a plain error"),
            },
        ]
    );
}

#[test]
fn a_message_no_sample_produces_is_reported() {
    let samples = [boxed(Report::new("demo-plain"))];
    assert_eq!(
        check("demo", SMALL, &samples),
        [Problem::Unsampled {
            id: "demo-one".to_string()
        }]
    );
}

#[test]
fn a_nested_cause_is_checked_when_it_is_the_crates_own_and_skipped_when_not() {
    let catalog = "demo-outer = outer { $cause }\ndemo-inner = inner { $n }\n";
    let own = Report::new("demo-inner").arg("wrong", 1u32);
    let foreign = Report::new("adapter-io").arg("errno", 5u32);
    let samples = [
        boxed(Report::new("demo-outer").arg("cause", Arg::nested(&own))),
        boxed(Report::new("demo-outer").arg("cause", Arg::nested(&foreign))),
    ];
    let s = |x: &str| x.to_string();
    // The inner one is sampled through its holder, and its args are judged.
    assert_eq!(
        check("demo", catalog, &samples),
        [Problem::ArgsDiffer {
            code: s("demo-inner"),
            message: vec![s("n")],
            error: vec![s("wrong")],
        }]
    );
}

#[test]
fn a_catalog_that_does_not_parse_is_reported_and_nothing_else() {
    let samples = [boxed(Report::new("demo-plain"))];
    assert_eq!(
        check("demo", "demo-plain = a\ndemo-plain = b\n", &samples),
        [Problem::MessageTwice {
            id: "demo-plain".to_string()
        }]
    );
}

#[test]
fn what_is_and_is_not_a_variable() {
    let c = Catalog::parse(concat!(
        "demo-dollar = costs $5, or $name\n",
        "demo-names = { $parent_sequence } { $ext-err }\n",
        "demo-lone = { $ } and { \"$quoted\" }\n",
        "demo-blank = first\n",
        "\n",
        "    then { $later }\n",
        "demo-sel = { $n ->\n",
        "        [one] one\n",
        "\n",
        "       *[other] { $n } of { $m }\n",
        "    }\n",
        "demo-margin = { $len ->\n",
        "    [one] { $len } item\n",
        "   *[other] { $len } items\n",
        "}\n",
        "demo-after = { $x }\n",
    ))
    .expect("parses");
    // `$` outside a placeable is text.
    assert!(vars(&c, "demo-dollar").is_empty());
    assert_eq!(vars(&c, "demo-names"), ["ext-err", "parent_sequence"]);
    assert!(vars(&c, "demo-lone").is_empty());
    // A blank line neither ends a pattern nor a placeable.
    assert_eq!(vars(&c, "demo-blank"), ["later"]);
    assert_eq!(vars(&c, "demo-sel"), ["m", "n"]);
    // A placeable closes at the margin, and the next entry is its own.
    assert_eq!(vars(&c, "demo-margin"), ["len"]);
    assert_eq!(vars(&c, "demo-after"), ["x"]);
}

#[test]
fn a_name_that_is_no_id_a_stray_brace_or_an_open_literal_is_refused() {
    let problems = Catalog::parse(concat!(
        "two words = x\n",
        "9-bad = x\n",
        "demo-stray = a } b\n",
        "demo-later = a\n",
        "    b } c\n",
        "demo-dup = y\n",
        "demo-dup = z\n",
        "demo-open = { \"abc\n",
        "demo-swallowed = { $x }\n",
    ))
    .unwrap_err();
    assert_eq!(
        problems,
        [
            Problem::Syntax { line: 1 },
            Problem::Syntax { line: 2 },
            Problem::Syntax { line: 3 },
            Problem::Syntax { line: 5 },
            Problem::MessageTwice {
                id: "demo-dup".to_string()
            },
            // An open placeable takes every line after it, and is reported
            // at the last.
            Problem::Syntax { line: 9 },
        ]
    );
}

// ------------------------------------------------------------------ render

/// A report shown through [`render`] with `ftl`.
struct Rendered<'a>(&'a str, &'a dyn Diagnostic);

impl fmt::Display for Rendered<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        render(self.0, self.1, f)
    }
}

fn rendered(ftl: &str, d: &dyn Diagnostic) -> String {
    Rendered(ftl, d).to_string()
}

const SHOWN: &str = "t-other = other\n\
                     t-shown-more = not this one\n\
                     t-shown = { $b } before {$a}: { $n }, { $u } and { $cause }.  \n\
                     t-hinted = top\n    .hint = see { $path }\n\
                     t-spanning = first\n    second\n\
                     t-select = { $a ->\n   *[x] y\n}\n\
                     t-term = { -brand } { $a }\n\
                     t-absent = { $missing }\n\
                     t-open = { $a\n\
                     t-stray = a } { $a }\n\
                     t-stray-after = { $a } }\n";

#[test]
fn a_message_is_filled_by_arg_name_each_kind_of_arg_its_own_way() {
    let cause = Report::new("t-cause").arg("k", "v w");
    let shown = Report::new("t-shown")
        .arg("a", "first")
        .arg("b", "second")
        .arg("n", -3i64)
        .arg("u", 7u64)
        .arg("cause", Arg::Nested(Box::new(cause)));
    assert_eq!(
        rendered(SHOWN, &shown),
        "second before first: -3, 7 and t-cause k=\"v w\"."
    );
    assert_eq!(rendered(SHOWN, &Report::new("t-other")), "other");
    // An attribute after the value is no part of it.
    assert_eq!(rendered(SHOWN, &Report::new("t-hinted")), "top");
}

#[test]
fn what_this_cannot_fill_is_shown_as_its_code_and_args() {
    for code in [
        "t-none",
        "t-spanning",
        "t-select",
        "t-term",
        "t-absent",
        "t-open",
        "t-stray",
        "t-stray-after",
    ] {
        let d = Report::new(code).arg("a", "x y");
        assert_eq!(rendered(SHOWN, &d), format!("{code} a=\"x y\""), "{code}");
    }
}

// ------------------------------------------------------- tags and identity

#[test]
fn test_check_accepts_tags_tagma_parses() {
    let tagged = Report::new("demo-plain")
        .with_tag("deprecated")
        .with_tag("ns:key=value")
        .with_tag("k=\"quoted v\"");
    let samples = [
        boxed(tagged),
        boxed(Report::new("demo-one").arg("line", 1u32).arg("key", "a")),
    ];
    assert_eq!(check("demo", SMALL, &samples), []);
}

#[test]
fn test_check_reports_each_tag_tagma_refuses() {
    let tagged = Report::new("demo-plain")
        .with_tag("ok")
        .with_tag("has space")
        .with_tag("")
        .with_tag("k=v*");
    let samples = [
        boxed(tagged),
        boxed(Report::new("demo-one").arg("line", 1u32).arg("key", "a")),
    ];
    let s = |x: &str| x.to_string();
    assert_eq!(
        check("demo", SMALL, &samples),
        [
            Problem::BadTag {
                code: s("demo-plain"),
                tag: s("has space")
            },
            Problem::BadTag {
                code: s("demo-plain"),
                tag: s("")
            },
            Problem::BadTag {
                code: s("demo-plain"),
                tag: s("k=v*")
            },
        ]
    );
}

#[test]
fn test_check_accepts_an_identity_of_the_errors_args() {
    let samples = [
        boxed(
            Report::new("demo-one")
                .arg("line", 1u32)
                .arg("key", "a")
                .with_identity(["key"]),
        ),
        // An empty identity names no arg, so none can be missing.
        boxed(Report::new("demo-plain").with_identity(Vec::<String>::new())),
    ];
    assert_eq!(check("demo", SMALL, &samples), []);
}

#[test]
fn test_check_reports_an_identity_naming_no_arg() {
    let samples = [
        boxed(
            Report::new("demo-one")
                .arg("line", 1u32)
                .arg("key", "a")
                .with_identity(["key", "path", "nope"]),
        ),
        boxed(Report::new("demo-plain")),
    ];
    let s = |x: &str| x.to_string();
    assert_eq!(
        check("demo", SMALL, &samples),
        [
            Problem::IdentityNotAnArg {
                code: s("demo-one"),
                name: s("path")
            },
            Problem::IdentityNotAnArg {
                code: s("demo-one"),
                name: s("nope")
            },
        ]
    );
}

// ----------------------------------------------------------------- related

#[test]
fn test_check_walks_a_related_diagnostic_of_the_crate_like_a_nested_cause() {
    let catalog = "demo-outer = outer\ndemo-inner = inner { $n }\n";
    let own = Report::new("demo-inner")
        .arg("wrong", 1u32)
        .with_tag("bad tag");
    let outer = Report::new("demo-outer").with_related(&own);
    let s = |x: &str| x.to_string();
    // Sampled through its holder, and its args and tags are judged.
    assert_eq!(
        check("demo", catalog, &[boxed(outer)]),
        [
            Problem::ArgsDiffer {
                code: s("demo-inner"),
                message: vec![s("n")],
                error: vec![s("wrong")],
            },
            Problem::BadTag {
                code: s("demo-inner"),
                tag: s("bad tag")
            },
        ]
    );
}

#[test]
fn test_check_walks_related_of_related_and_skips_another_crates() {
    let catalog = "demo-a = a\ndemo-b = b\n";
    let deep = Report::new("demo-b").with_tag("");
    let mid = Report::new("demo-a").with_related(&deep);
    let foreign = Report::new("adapter-io").with_tag("bad tag");
    let top = Report::new("demo-a")
        .with_related(&mid)
        .with_related(&foreign);
    assert_eq!(
        check("demo", catalog, &[boxed(top)]),
        [Problem::BadTag {
            code: "demo-b".to_string(),
            tag: String::new()
        }]
    );
}

// -------------------------------------------------------------------- page

const PAGE_FTL: &str = "# A comment.\n\
demo-plain = plain words\n\
demo-plain-fix = write it plainly\n\
demo-one = line { $line }: { $key }\n\
demo-select =\n    stream { $stream } holds { $n ->\n        [one] one event\n       *[other] { $n } events\n    }\n\
demo-lonely-fix = a fix with no message of its own\n";

const PAGE: &str = "\
# demo diagnostics

Generated from the crate's en-US catalog by `coded_diagnostic::catalog::page`: change the catalog, not this page.

## demo-lonely-fix

```fluent
a fix with no message of its own
```

Args: none.

## demo-one

```fluent
line { $line }: { $key }
```

Args: `key`, `line`.

## demo-plain

```fluent
plain words
```

Args: none.

Fix:

```fluent
write it plainly
```

## demo-select

```fluent
stream { $stream } holds { $n ->
        [one] one event
       *[other] { $n } events
    }
```

Args: `n`, `stream`.
";

#[test]
fn test_page_is_a_section_per_message_with_its_text_args_and_fix() {
    assert_eq!(page("demo", PAGE_FTL).as_deref(), Ok(PAGE));
}

#[test]
fn test_page_of_a_catalog_that_does_not_parse_is_its_problems() {
    assert_eq!(
        page("demo", "a-b = one\na-b = two\n"),
        Err(vec![Problem::MessageTwice {
            id: "a-b".to_string()
        }])
    );
}

#[test]
fn test_check_page_passes_the_page_generated_from_the_catalog() {
    assert_eq!(check_page("demo", PAGE_FTL, PAGE), []);
}

#[test]
fn test_check_page_reports_a_page_that_differs_in_any_way() {
    let stale = [
        PAGE.replace("plain words", "plain word"),
        PAGE.trim_end().to_string(),
        String::new(),
        format!("{PAGE}\n"),
    ];
    for on_disk in &stale {
        assert_eq!(
            check_page("demo", PAGE_FTL, on_disk),
            [Problem::PageStale {
                krate: "demo".to_string()
            }]
        );
    }
}

#[test]
fn test_check_page_of_a_catalog_that_does_not_parse_is_that_alone() {
    assert_eq!(
        check_page("demo", "no entry here\n", PAGE),
        [Problem::Syntax { line: 1 }]
    );
}

// ------------------------------------------------------------------- lists

/// A list's errors are judged as a nested cause is: each of the crate's
/// own is sampled through its holder and its args held to the catalog, or
/// an error that only ever travels in a list (a cleanup's failure after the
/// failure it cleaned up) would never be checked.
#[test]
fn test_check_judges_each_error_of_a_list_like_a_nested_cause() {
    let catalog = "demo-outer = outer { $errors }\ndemo-first = first\ndemo-then = then { $n }\n";
    let first = Report::new("demo-first");
    let then = Report::new("demo-then").arg("wrong", 1u32);
    let foreign = Report::new("adapter-io").arg("errno", 5u32);
    let listed = Arg::List(vec![
        Box::new(first) as Box<dyn Diagnostic>,
        Box::new(then),
        Box::new(foreign),
    ]);
    let samples = [boxed(Report::new("demo-outer").arg("errors", listed))];
    let s = |x: &str| x.to_string();
    assert_eq!(
        check("demo", catalog, &samples),
        [Problem::ArgsDiffer {
            code: s("demo-then"),
            message: vec![s("n")],
            error: vec![s("wrong")],
        }]
    );
}

/// A list fills its placeable with every error, in order: the first (the
/// one that started it) is never hidden by a later one.
#[test]
fn test_render_fills_a_list_with_each_error_in_order() {
    let ftl = "t-failed = failed: { $errors }\n";
    let d = Report::new("t-failed").arg(
        "errors",
        Arg::list(&[
            Report::new("t-conflict").arg("at", 3u64),
            Report::new("t-rollback").arg("why", "disk gone"),
        ]),
    );
    assert_eq!(
        rendered(ftl, &d),
        "failed: t-conflict at=3; t-rollback why=\"disk gone\""
    );
}
