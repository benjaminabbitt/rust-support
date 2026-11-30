//! A `Failure` as a consumer outside this crate builds it: through its
//! constructors only, every way a literal was written before.

use cli_support::{Exit, Failure};
use coded_diagnostic::{Diagnostic, Report};

fn refusals() -> Vec<Box<dyn Diagnostic>> {
    vec![
        Box::new(Report::new("demo-first")),
        Box::new(Report::new("demo-second")),
    ]
}

#[test]
fn test_a_boxed_cause_an_exit_and_refusals_are_a_failure_without_a_literal() {
    let cause: Box<dyn Diagnostic> = Box::new(Report::new("demo-broke"));
    let failure = Failure::boxed(cause, Exit::REFUSED).with_refusals(refusals());
    assert_eq!(failure.cause.code(), "demo-broke");
    assert_eq!(failure.exit, Exit::REFUSED);
    let codes: Vec<&str> = failure.refusals.iter().map(|r| r.code()).collect();
    assert_eq!(codes, ["demo-first", "demo-second"]);
    assert!(!failure.is_bug());
}

#[test]
fn test_a_failure_with_no_refusals_is_boxed_alone() {
    let failure = Failure::boxed(Box::new(Report::new("demo-broke")), Exit::FAILED);
    assert!(failure.refusals.is_empty());
    assert_eq!(failure.backtrace, None);
}

#[test]
fn test_a_bug_keeps_its_backtrace_field_readable() {
    let failure = Failure::bug(Report::new("demo-defect"));
    assert!(failure.backtrace.is_some());
}
