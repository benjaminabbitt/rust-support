use super::{DocPath, PathError, Segment};

fn key(k: &str) -> Segment {
    Segment::Key(k.into())
}

fn parsed(text: &str) -> Vec<Segment> {
    DocPath::parse(text).unwrap().segments().to_vec()
}

#[test]
fn keys_and_indexes_parse_in_order() {
    assert_eq!(
        parsed("a.b[0].c"),
        [key("a"), key("b"), Segment::Index(0), key("c")]
    );
    assert_eq!(parsed("[1].spec"), [Segment::Index(1), key("spec")]);
    assert_eq!(
        parsed("a[2][13]"),
        [key("a"), Segment::Index(2), Segment::Index(13)]
    );
    assert_eq!(parsed("x-version"), [key("x-version")]);
    assert_eq!(parsed("with space"), [key("with space")]);
}

#[test]
fn the_empty_text_is_the_root() {
    let root = DocPath::parse("").unwrap();
    assert!(root.is_root());
    assert_eq!(root, DocPath::root());
    assert_eq!(root.to_string(), "");
    assert!(!DocPath::key("a").is_root());
}

#[test]
fn a_quoted_key_holds_dots_brackets_quotes_and_backslashes() {
    assert_eq!(
        parsed("tool.\"ruff.lint\""),
        [key("tool"), key("ruff.lint")]
    );
    assert_eq!(parsed("\"a[0]\""), [key("a[0]")]);
    assert_eq!(parsed("\"say \\\"hi\\\"\""), [key("say \"hi\"")]);
    assert_eq!(
        parsed("\"back\\\\slash\".b"),
        [key("back\\slash"), key("b")]
    );
    assert_eq!(parsed("\"\""), [key("")]);
    assert_eq!(parsed("\"\u{e9}\"[0]"), [key("\u{e9}"), Segment::Index(0)]);
}

#[test]
fn display_writes_back_the_text_that_parses_to_the_same_path() {
    for text in [
        "a.b[0].c",
        "[1].spec",
        "tool.\"ruff.lint\"",
        "\"\"",
        "\"say \\\"hi\\\"\"",
        "\"back\\\\slash\"",
        "a[0][1]",
        "\"a]\".\"b[\"",
    ] {
        let path = DocPath::parse(text).unwrap();
        assert_eq!(path.to_string(), text);
        assert_eq!(text.parse::<DocPath>().unwrap(), path);
    }
}

#[test]
fn a_key_as_written_is_one_key_whatever_it_holds() {
    let path = DocPath::key("a.b");
    assert_eq!(path.segments(), [key("a.b")]);
    assert_eq!(path.to_string(), "\"a.b\"");
}

#[test]
fn children_and_the_parent_are_built_from_a_path() {
    let path = DocPath::root().child_key("a").child_index(2).child_key("b");
    assert_eq!(path.to_string(), "a[2].b");
    let (parent, last) = path.split_last().unwrap();
    assert_eq!(parent.to_string(), "a[2]");
    assert_eq!(last, &key("b"));
    assert!(DocPath::root().split_last().is_none());
    assert!(path.starts_with(&parent));
    assert!(path.starts_with(&path));
    assert!(!parent.starts_with(&path));
    assert_eq!(DocPath::of(vec![key("a")]), DocPath::key("a"));
    assert_eq!(
        DocPath::key("a").with(Segment::Index(0)).to_string(),
        "a[0]"
    );
}

fn error(text: &str) -> PathError {
    DocPath::parse(text).unwrap_err()
}

#[test]
fn an_empty_bare_key_is_refused_where_it_is() {
    assert_eq!(
        error("a..b"),
        PathError::EmptyKey {
            path: "a..b".into(),
            at: 2
        }
    );
    assert_eq!(
        error("a."),
        PathError::EmptyKey {
            path: "a.".into(),
            at: 2
        }
    );
    assert_eq!(
        error(".a"),
        PathError::EmptyKey {
            path: ".a".into(),
            at: 0
        }
    );
}

#[test]
fn a_quote_must_close_and_escape_only_quotes_and_backslashes() {
    assert_eq!(
        error("a.\"bc"),
        PathError::UnclosedQuote {
            path: "a.\"bc".into(),
            at: 2
        }
    );
    assert_eq!(
        error("\"a\\"),
        PathError::UnclosedQuote {
            path: "\"a\\".into(),
            at: 0
        }
    );
    assert_eq!(
        error("x.\"a\\nb\""),
        PathError::BadEscape {
            path: "x.\"a\\nb\"".into(),
            found: "n".into(),
            at: 4
        }
    );
}

#[test]
fn an_index_is_closed_decimal_digits() {
    let bad = |text: &str, found: &str, at: usize| PathError::BadIndex {
        path: text.into(),
        found: found.into(),
        at,
    };
    assert_eq!(error("a[x]"), bad("a[x]", "x", 1));
    assert_eq!(error("a[]"), bad("a[]", "", 1));
    assert_eq!(error("a[-1]"), bad("a[-1]", "-1", 1));
    assert_eq!(error("a[+1]"), bad("a[+1]", "+1", 1));
    assert_eq!(error("a[1"), bad("a[1", "1", 1));
    assert_eq!(
        error("a[0].b[99999999999999999999999]"),
        bad(
            "a[0].b[99999999999999999999999]",
            "99999999999999999999999",
            6
        )
    );
}

#[test]
fn anything_but_a_dot_or_a_bracket_after_a_segment_is_refused() {
    let unexpected = |text: &str, found: &str, at: usize| PathError::Unexpected {
        path: text.into(),
        found: found.into(),
        at,
    };
    assert_eq!(error("a]"), unexpected("a]", "]", 1));
    assert_eq!(error("\"a\"b"), unexpected("\"a\"b", "b", 3));
    assert_eq!(error("a\"b\""), unexpected("a\"b\"", "\"", 1));
    assert_eq!(error("[0]x"), unexpected("[0]x", "x", 3));
    assert_eq!(error("a\\b"), unexpected("a\\b", "\\", 1));
}

fn virt(name: &str) -> Segment {
    Segment::Virtual(name.into())
}

#[test]
fn a_bare_hash_segment_is_a_virtual_one() {
    assert_eq!(parsed("#used"), [virt("used")]);
    assert_eq!(
        parsed("auth.#used.env"),
        [key("auth"), virt("used"), key("env")]
    );
    assert_eq!(
        parsed("agents.batch.#engine[0]"),
        [
            key("agents"),
            key("batch"),
            virt("engine"),
            Segment::Index(0)
        ]
    );
}

#[test]
fn a_hash_inside_a_bare_key_is_part_of_the_key() {
    assert_eq!(parsed("a#b"), [key("a#b")]);
    assert_eq!(parsed("x.a#b"), [key("x"), key("a#b")]);
}

#[test]
fn a_quoted_hash_key_stays_a_key() {
    assert_eq!(parsed("\"#used\""), [key("#used")]);
    assert_eq!(parsed("a.\"#used\".b"), [key("a"), key("#used"), key("b")]);
}

#[test]
fn a_key_that_starts_with_a_hash_is_written_quoted_and_a_virtual_bare() {
    assert_eq!(DocPath::key("#used").to_string(), "\"#used\"");
    assert_eq!(DocPath::key("a#b").to_string(), "a#b");
    let virtual_path = DocPath::root().child_key("auth").with(virt("used"));
    assert_eq!(virtual_path.to_string(), "auth.#used");
    assert_ne!(virtual_path, DocPath::parse("auth.\"#used\"").unwrap());
}

#[test]
fn virtual_and_hash_keys_display_back_to_the_text_that_parses_to_the_same_path() {
    for text in [
        "#used",
        "auth.#used.env",
        "agents.\"a.b\".#engine.auth.#used[2]",
        "\"#used\"",
        "a.\"#k\".#v",
        "a#b",
    ] {
        let path = DocPath::parse(text).unwrap();
        assert_eq!(path.to_string(), text);
        assert_eq!(text.parse::<DocPath>().unwrap(), path);
    }
}

#[test]
fn a_hash_with_no_name_is_refused_where_it_is() {
    let empty = |text: &str, at: usize| PathError::EmptyVirtual {
        path: text.into(),
        at,
    };
    assert_eq!(error("#"), empty("#", 0));
    assert_eq!(error("a.#"), empty("a.#", 2));
    assert_eq!(error("a.#.b"), empty("a.#.b", 2));
    assert_eq!(error("#[0]"), empty("#[0]", 0));
}

#[test]
fn a_virtual_name_ends_where_a_bare_key_does() {
    assert_eq!(
        error("#a\"b\""),
        PathError::Unexpected {
            path: "#a\"b\"".into(),
            found: "\"".into(),
            at: 2
        }
    );
}
