use super::{diagnostic_samples, EN_US};

#[test]
fn every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = EN_US;
    assert_eq!(name, "tidemark-files");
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
    assert_eq!(codes.len(), 17);
}

#[test]
fn a_parse_error_carries_the_format_and_the_parsers_words() {
    assert_eq!(
        super::FilesError::parse("demo", "expected value at line 1"),
        super::FilesError::Parse {
            format: "demo".into(),
            ext_err_txt: "expected value at line 1".into(),
        }
    );
}
