use super::*;

#[test]
fn test_severity_default_is_error() {
    assert_eq!(Severity::default(), Severity::Error);
}

#[test]
fn test_severity_order_runs_from_trace_to_fatal() {
    assert!(Severity::Trace < Severity::Debug);
    assert!(Severity::Debug < Severity::Info);
    assert!(Severity::Info < Severity::Warn);
    assert!(Severity::Warn < Severity::Error);
    assert!(Severity::Error < Severity::Fatal);
}

#[test]
fn test_severity_all_lists_every_level_least_severe_first() {
    let mut sorted = Severity::ALL.to_vec();
    sorted.sort();
    assert_eq!(sorted, Severity::ALL);
    assert_eq!(Severity::ALL.len(), 6);
}

#[test]
fn test_severity_text_is_open_telemetry_s_uppercase_word() {
    let names: Vec<&str> = Severity::ALL.iter().map(|s| s.as_str()).collect();
    assert_eq!(names, ["TRACE", "DEBUG", "INFO", "WARN", "ERROR", "FATAL"]);
}

#[test]
fn test_severity_number_is_the_first_of_open_telemetry_s_range() {
    let numbers: Vec<u8> = Severity::ALL.iter().map(|s| s.number()).collect();
    assert_eq!(numbers, [1, 5, 9, 13, 17, 21]);
}

#[test]
fn test_severity_display_is_its_text() {
    for s in Severity::ALL {
        assert_eq!(s.to_string(), s.as_str());
    }
}

#[test]
fn test_severity_parse_reads_back_every_text() {
    for s in Severity::ALL {
        assert_eq!(Severity::parse(s.as_str()), Some(s));
    }
}

#[test]
fn test_severity_parse_refuses_other_text() {
    for text in [
        "", "error", "Warn", "WARNING", " INFO", "BUG", "help", "note",
    ] {
        assert_eq!(Severity::parse(text), None, "{text:?}");
    }
}
