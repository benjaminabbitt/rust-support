use super::{diagnostic_samples, PathError, EN_US};

#[test]
fn every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = EN_US;
    assert_eq!(name, "doc-path");
    assert_eq!(
        coded_diagnostic::catalog::check(name, text, &diagnostic_samples()),
        []
    );
}

#[test]
fn every_variant_has_its_own_code() {
    let mut codes: Vec<String> = diagnostic_samples()
        .iter()
        .map(|d| d.code().to_string())
        .collect();
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), 5);
}

#[test]
fn the_offset_and_what_was_found_ride_as_args() {
    let e = PathError::BadIndex {
        path: "a[x]".into(),
        found: "x".into(),
        at: 1,
    };
    assert_eq!(e.to_string(), "doc-path-bad-index path=a[x] found=x at=1");
    let e = PathError::EmptyKey {
        path: "a.".into(),
        at: 2,
    };
    assert_eq!(e.to_string(), "doc-path-empty-key path=a. at=2");
}

/// The generated page is what the catalog makes: after a change to the
/// catalog, `just regen-diagnostic-pages`.
#[test]
fn test_the_diagnostics_page_is_current() {
    let (name, text) = super::EN_US;
    let on_disk = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../docs/diagnostics/",
        env!("CARGO_PKG_NAME"),
        ".md"
    ));
    assert_eq!(
        coded_diagnostic::catalog::check_page(name, text, on_disk),
        []
    );
}

#[test]
fn test_the_docs_anchor_each_code_on_the_crates_page() {
    let (name, docs) = super::DOCS;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        docs.url("demo-gap"),
        format!(
            "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/{name}.md#demo-gap"
        )
    );
}
