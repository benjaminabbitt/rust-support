use super::{Overlay, Path, Segment, USED};
use crate::PlyError;

const ENV: Overlay = Overlay::new("env");

fn key(k: &str) -> Segment {
    Segment::Key(k.into())
}

fn parsed(text: &str) -> Vec<Segment> {
    Path::parse(text).unwrap().segments().to_vec()
}

#[test]
fn a_key_is_one_whole_key_whatever_it_holds() {
    let name = "a.b";
    let path = Path::root().key("agents").key(name).overlay(ENV);
    assert_eq!(path.to_string(), "agents.\"a.b\".#env");
    assert_eq!(path.segments().len(), 3);
}

#[test]
fn a_bare_hash_segment_is_virtual_and_a_bare_star_is_the_wildcard() {
    assert_eq!(
        parsed("agents.*.#env"),
        [
            key("agents"),
            Segment::Wildcard,
            Segment::Virtual("env".into())
        ]
    );
    assert_eq!(
        parsed("#used[0]"),
        [Segment::Virtual("used".into()), Segment::Index(0)]
    );
}

#[test]
fn quoted_star_and_quoted_hash_are_keys() {
    assert_eq!(parsed("\"*\""), [key("*")]);
    assert_eq!(parsed("a.\"#env\".b"), [key("a"), key("#env"), key("b")]);
    assert_eq!(parsed("a*"), [key("a*")]);
    assert_eq!(parsed("a#b"), [key("a#b")]);
}

#[test]
fn a_key_that_would_read_as_a_star_or_a_virtual_segment_is_written_quoted() {
    assert_eq!(Path::root().key("*").to_string(), "\"*\"");
    assert_eq!(Path::root().key("#env").to_string(), "\"#env\"");
    assert_eq!(Path::root().key("a#b").to_string(), "a#b");
    assert_eq!(Path::root().wildcard().to_string(), "*");
    assert_ne!(Path::root().key("*"), Path::root().wildcard());
    assert_ne!(Path::root().key("env"), Path::root().overlay(ENV));
}

#[test]
fn display_writes_back_the_text_that_parses_to_the_same_path() {
    for text in [
        "a.b[0].c",
        "agents.*.#env",
        "agents.\"a.b\".#engine.auth.#used[2]",
        "\"*\"",
        "\"#used\"",
        "a.\"#k\".*",
        "[1].spec",
        "\"say \\\"hi\\\"\"",
    ] {
        let path = Path::parse(text).unwrap();
        assert_eq!(path.to_string(), text);
    }
}

#[test]
fn a_path_built_is_the_path_parsed_from_its_text() {
    let built = Path::root().key("agents").wildcard().overlay(ENV).index(0);
    assert_eq!(Path::parse("agents.*.#env[0]").unwrap(), built);
}

#[test]
fn the_built_in_overlay_is_named_used() {
    assert_eq!(USED.name(), "used");
    assert_eq!(Path::root().overlay(USED).to_string(), "#used");
}

#[test]
fn a_hash_with_no_name_is_refused_where_it_is() {
    for (text, at) in [("#", 0), ("a.#", 2), ("a.#.b", 2), ("#[0]", 0)] {
        assert_eq!(
            Path::parse(text).unwrap_err(),
            PlyError::EmptyVirtual {
                path: text.into(),
                at
            }
        );
    }
}

#[test]
fn text_doc_paths_grammar_refuses_is_refused_with_its_code_and_offset() {
    assert_eq!(
        Path::parse("a..b").unwrap_err(),
        PlyError::BadPath {
            path: "a..b".into(),
            at: 2,
            cause: "doc-path-empty-key".into()
        }
    );
    assert!(matches!(
        Path::parse("a[x]").unwrap_err(),
        PlyError::BadPath { at: 1, .. }
    ));
}

#[test]
fn a_star_or_hash_key_with_a_quote_or_backslash_is_escaped_and_reads_back() {
    for k in ["#a\"b", "#a\\b", "#\"\\", "*"] {
        let path = Path::root().key("p").key(k);
        let text = path.to_string();
        assert_eq!(Path::parse(&text).unwrap(), path, "{text}");
    }
    assert_eq!(Path::root().key("#a\"b\\c").to_string(), "\"#a\\\"b\\\\c\"");
}
