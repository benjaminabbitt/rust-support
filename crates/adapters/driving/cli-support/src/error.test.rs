//! The crate's catalog, as every crate with codes holds it.

use super::{diagnostic_samples, DOCS, EN_US, LOCALES};

#[test]
fn every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = EN_US;
    assert_eq!(name, "cli-support");
    assert_eq!(
        coded_diagnostic::catalog::check(name, text, &diagnostic_samples()),
        []
    );
}

#[test]
fn test_the_usage_error_and_its_fix_have_their_own_codes() {
    let codes: Vec<String> = diagnostic_samples()
        .iter()
        .map(|d| d.code().to_string())
        .collect();
    assert_eq!(codes, ["cli-support-usage-fix", "cli-support-usage"]);
}

/// The generated page is what the catalog makes: after a change to the
/// catalog, `just regen-diagnostic-pages`.
#[test]
fn test_the_diagnostics_page_is_current() {
    let (name, text) = EN_US;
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
    let (name, docs) = DOCS;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        docs.url("cli-support-usage"),
        "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/cli-support.md#cli-support-usage"
    );
}

#[test]
fn test_the_locales_hold_the_en_us_catalog_under_the_crates_name() {
    let (name, locales) = LOCALES;
    assert_eq!(name, "cli-support");
    assert!(locales.iter().any(|(locale, _)| *locale == "en-US"));
}
