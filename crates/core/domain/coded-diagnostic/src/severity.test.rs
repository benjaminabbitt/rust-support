use super::*;

#[test]
fn test_severity_default_is_error() {
    assert_eq!(Severity::default(), Severity::Error);
}

#[test]
fn test_severity_order_runs_from_help_to_bug() {
    assert!(Severity::Help < Severity::Note);
    assert!(Severity::Note < Severity::Warning);
    assert!(Severity::Warning < Severity::Error);
    assert!(Severity::Error < Severity::Bug);
}

#[test]
fn test_severity_all_lists_every_level_least_severe_first() {
    let mut sorted = Severity::ALL.to_vec();
    sorted.sort();
    assert_eq!(sorted, Severity::ALL);
    assert_eq!(Severity::ALL.len(), 5);
}

#[test]
fn test_severity_names_are_lowercase_words() {
    let names: Vec<&str> = Severity::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(names, ["help", "note", "warning", "error", "bug"]);
}

#[test]
fn test_severity_display_is_its_name() {
    for s in Severity::ALL {
        assert_eq!(s.to_string(), s.as_str());
    }
}

#[test]
fn test_severity_parse_reads_back_every_name() {
    for s in Severity::ALL {
        assert_eq!(Severity::parse(s.as_str()), Some(s));
    }
}

#[test]
fn test_severity_parse_refuses_other_text() {
    for text in ["", "Error", "WARNING", "warn", " note", "fatal"] {
        assert_eq!(Severity::parse(text), None, "{text:?}");
    }
}
