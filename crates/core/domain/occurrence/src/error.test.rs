use super::{diagnostic_samples, OccurrenceError, EN_US};

#[test]
fn every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = EN_US;
    assert_eq!(name, "occurrence");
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
    assert_eq!(codes.len(), 7);
}

#[test]
fn test_the_args_ride_with_the_code() {
    let e = OccurrenceError::TraceParentTooShort { length: 9 };
    assert_eq!(e.to_string(), "occurrence-traceparent-too-short length=9");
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

#[test]
fn test_the_locales_hold_the_en_us_catalog_under_the_crates_name() {
    let (name, locales) = super::LOCALES;
    assert_eq!(name, "occurrence");
    assert!(locales.iter().any(|(locale, _)| *locale == "en-US"));
}
