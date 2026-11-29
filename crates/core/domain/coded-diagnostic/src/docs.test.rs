use super::*;
use crate::Report;

const DOCS: (&str, Docs) = ("demo", Docs::anchored("https://docs.test/demo.md"));

#[test]
fn test_docs_anchored_puts_the_code_after_a_hash() {
    assert_eq!(DOCS.1.url("demo-gap"), "https://docs.test/demo.md#demo-gap");
}

#[test]
fn test_docs_under_puts_the_code_after_a_slash() {
    assert_eq!(
        Docs::under("https://docs.test/errors").url("demo-gap"),
        "https://docs.test/errors/demo-gap"
    );
}

#[test]
fn test_docs_under_a_base_with_a_trailing_slash_adds_no_second() {
    assert_eq!(
        Docs::under("https://docs.test/errors/").url("demo-gap"),
        "https://docs.test/errors/demo-gap"
    );
}

#[test]
fn test_url_for_takes_the_docs_of_the_codes_crate() {
    let table = [
        DOCS,
        ("demo-extra", Docs::anchored("https://docs.test/extra.md")),
    ];
    assert_eq!(
        url_for(&table, &Report::new("demo-gap")).as_deref(),
        Some("https://docs.test/demo.md#demo-gap")
    );
}

#[test]
fn test_url_for_prefers_the_longest_matching_crate_name() {
    let table = [
        DOCS,
        ("demo-extra", Docs::anchored("https://docs.test/extra.md")),
    ];
    assert_eq!(
        url_for(&table, &Report::new("demo-extra-gap")).as_deref(),
        Some("https://docs.test/extra.md#demo-extra-gap")
    );
}

#[test]
fn test_url_for_a_diagnostics_own_url_overrides_the_crates() {
    let own = Report::new("demo-gap").with_url("https://elsewhere.test/gap");
    assert_eq!(
        url_for(&[DOCS], &own).as_deref(),
        Some("https://elsewhere.test/gap")
    );
}

#[test]
fn test_url_for_a_code_of_no_listed_crate_is_none() {
    assert_eq!(url_for(&[DOCS], &Report::new("other-gap")), None);
    // A name is a whole word of the code: `demos` is not `demo`.
    assert_eq!(url_for(&[DOCS], &Report::new("demos-gap")), None);
}
