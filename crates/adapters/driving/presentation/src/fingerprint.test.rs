//! The fingerprint: which problems are the same one.

use coded_diagnostic::Report;

use super::Fingerprint;

fn gap(file: &str, line: u32, noise: &str) -> Report {
    Report::new("demo-gap")
        .arg("file", file)
        .arg("line", line)
        .arg("noise", noise)
        .with_identity(["file", "line"])
}

// The golden value: FNV-1a-128 of `demo-gap`, then for each identity name a
// NUL, the name, a NUL, the kind byte and the value (`demo-gap\0file\0sa.rs\0line\0u3`),
// computed apart from this crate. A change to it makes every fingerprint a
// consumer stored a different problem.
#[test]
fn test_a_fingerprint_is_pinned_by_its_golden_value() {
    let print = Fingerprint::of(&gap("a.rs", 3, "x")).expect("an identity");
    assert_eq!(print.to_string(), "v1:dea8dec8311a437106971a4348e6f360");
}

#[test]
fn test_a_changed_identity_arg_is_another_problem() {
    let print = Fingerprint::of(&gap("a.rs", 4, "x")).expect("an identity");
    assert_eq!(print.to_string(), "v1:dea8dec8381a437106971a4348e6fbfd");
}

#[test]
fn test_an_arg_outside_the_identity_does_not_change_it() {
    assert_eq!(
        Fingerprint::of(&gap("a.rs", 3, "x")),
        Fingerprint::of(&gap("a.rs", 3, "something else entirely"))
    );
}

#[test]
fn test_another_code_is_another_problem() {
    let other = Report::new("demo-hole")
        .arg("file", "a.rs")
        .arg("line", 3u32)
        .with_identity(["file", "line"]);
    assert_ne!(
        Fingerprint::of(&other),
        Fingerprint::of(&gap("a.rs", 3, "x"))
    );
}

#[test]
fn test_a_diagnostic_that_names_no_identity_has_no_fingerprint() {
    assert_eq!(
        Fingerprint::of(&Report::new("demo-gap").arg("file", "a.rs")),
        None
    );
}

#[test]
fn test_an_identity_name_the_diagnostic_lacks_is_hashed_as_missing() {
    let missing = Report::new("demo-gap")
        .arg("file", "a.rs")
        .with_identity(["file", "nope"]);
    let print = Fingerprint::of(&missing).expect("an identity");
    assert_eq!(print.to_string(), "v1:e49c29ff33c1816ee2bca820bb6e6cf5");
}

#[test]
fn test_the_kind_of_an_arg_is_part_of_what_is_hashed() {
    let text = Report::new("demo-gap").arg("n", "3").with_identity(["n"]);
    let number = Report::new("demo-gap").arg("n", 3u32).with_identity(["n"]);
    assert_ne!(Fingerprint::of(&text), Fingerprint::of(&number));
}

#[test]
fn test_a_fingerprint_is_written_as_its_text() {
    let print = Fingerprint::of(&gap("a.rs", 3, "x")).expect("an identity");
    assert_eq!(
        serde_json::to_string(&print).unwrap(),
        "\"v1:dea8dec8311a437106971a4348e6f360\""
    );
}

/// A list is hashed as its errors' codes in order, each followed by a NUL
/// (`demo-gap\0errors\0ldemo-first\0demo-then\0`, computed apart from this
/// crate): the same errors in another order are another problem, since the
/// first is the one that started it.
#[test]
fn test_a_list_is_hashed_as_its_codes_in_order() {
    let listed = |codes: [&'static str; 2]| {
        Report::new("demo-gap")
            .arg(
                "errors",
                coded_diagnostic::Arg::list(&codes.map(Report::new)),
            )
            .with_identity(["errors"])
    };
    let print = Fingerprint::of(&listed(["demo-first", "demo-then"])).expect("an identity");
    assert_eq!(print.to_string(), "v1:1de87dd7a051b41345e18aa4503e6be1");
    assert_ne!(
        Fingerprint::of(&listed(["demo-then", "demo-first"])),
        Some(print)
    );
}
