//! A diagnostic's English as a test holds it.

use coded_diagnostic::{Arg, Report};

use super::english_in;

const DEMO: &str = "demo-failed = failed: { $errors }\n\
                    demo-busy = the store { $path } is busy\n";

/// A list is each error's English in order, so a test holding an error's
/// English sees the one that started it first and none hidden.
#[test]
fn test_a_list_is_each_errors_english_in_order() {
    let failed = Report::new("demo-failed").arg(
        "errors",
        Arg::list(&[
            Report::new("demo-busy").arg("path", "/db"),
            Report::new("demo-busy").arg("path", "/wal"),
        ]),
    );
    assert_eq!(
        english_in(&[DEMO], &failed),
        "failed: the store /db is busy; the store /wal is busy"
    );
}
