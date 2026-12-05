//! The shared glue: notices said in either format, the warning, the argument
//! readers and `emit`.

use std::fmt;

use clap::{Arg as ClapArg, ArgAction, Command};
use coded_diagnostic::{Arg, Diagnostic};
use presentation::{Catalog, Format};

use super::*;

/// A notice with a message and perhaps a remedy, as the application's are.
#[derive(Debug)]
struct Note(&'static str, &'static str);

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for Note {
    fn code(&self) -> &str {
        "note"
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("text", self.0.into()), ("remedy", self.1.into())]
    }
}

const FTL: &str =
    "note = { $text }{ $remedy ->\n   *[other] { \"\" }\n }\nnote-fix = { $remedy }\n";

fn catalog() -> Catalog {
    Catalog::en_us(&[("cli-support-test", FTL)]).expect("a catalog")
}

#[test]
fn test_a_remedy_is_the_code_with_fix_and_the_args() {
    let note = Note("a", "b");
    let fix = FixOf(&note, "note-fix".to_string());
    assert_eq!(fix.code(), "note-fix");
    assert_eq!(fix.args().len(), 2);
    assert_eq!(format!("{fix:?}"), "FixOf(note-fix)");
    assert!(fix.to_string().starts_with("note-fix"), "{fix}");
}

// A json notice names its code, so a reader can tell one notice from another
// without matching its words.
fn matches(line: &[&str]) -> clap::ArgMatches {
    Command::new("t")
        .arg(ClapArg::new("on").long("on").action(ArgAction::SetTrue))
        .arg(ClapArg::new("name").long("name"))
        .arg(
            ClapArg::new("tags")
                .long("tags")
                .value_delimiter(',')
                .action(ArgAction::Append),
        )
        .get_matches_from(line)
}

#[test]
fn test_arguments_are_read_by_name() {
    let given = matches(&["t", "--on", "--name", "x", "--tags", "a,b"]);
    assert!(flag(&given, "on"));
    assert_eq!(one(&given, "name"), Some("x".to_string()));
    assert_eq!(many(&given, "tags"), vec!["a".to_string(), "b".to_string()]);
}

#[test]
fn test_arguments_not_given_or_not_declared_read_as_empty() {
    let given = matches(&["t"]);
    assert!(!flag(&given, "on"));
    assert!(!flag(&given, "nope"));
    assert_eq!(one(&given, "name"), None);
    assert_eq!(one(&given, "nope"), None);
    assert!(many(&given, "tags").is_empty());
    assert!(many(&given, "nope").is_empty());
}

#[test]
fn test_a_call_answers_in_the_format_asked_for_else_the_default() {
    let given = matches(&["t"]);
    let asked = Call::new(&given, Some(Format::Json), Format::Text);
    assert_eq!(asked.format(), Format::Json);
    let unasked = Call::new(&given, None, Format::Text);
    assert_eq!(unasked.format(), Format::Text);
}

#[test]
fn test_a_failure_carries_its_cause_and_exit() {
    let failure = Failure::new(Note("x", ""), Exit::REFUSED);
    assert_eq!(failure.exit, Exit::REFUSED);
    assert_eq!(failure.cause.code(), "note");
}

// ---------------------------------------------------------------- characterization
//
// Pinned before the crate moves to the shared repository (A0): the exact
// bytes written on the error stream and the exit codes carried, so the move
// is a rename of code plus these tests.

/// A notice whose code the catalog does not know a `-fix` of.
#[derive(Debug)]
struct Plain;

impl fmt::Display for Plain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for Plain {
    fn code(&self) -> &str {
        "plain"
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("text", "no \"remedy\" here".into())]
    }
}

/// A writer that refuses everything: a closed stderr.
struct Closed;

impl std::io::Write for Closed {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("closed"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn test_the_remedy_of_a_notice_spells_the_args_of_the_notice() {
    let note = Note("a", "b");
    let fix = FixOf(&note, "note-fix".to_string());
    let args: Vec<String> = fix.args().iter().map(|(k, _)| (*k).to_string()).collect();
    assert_eq!(args, ["text", "remedy"]);
    assert_eq!(
        catalog().render(&fix).expect("a remedy"),
        "b",
        "the catalog's `note-fix` over the notice's args"
    );
}

#[test]
fn test_a_new_call_has_no_globals_and_every_field_at_its_default() {
    let given = matches(&["t"]);
    let call = Call::new(&given, None, Format::Json);
    assert!(!call.stdout_is_terminal);
    assert_eq!(call.globals, ());
    assert_eq!(call.explicit_format, None);
    assert_eq!(call.default_format, Format::Json);
    assert!(std::ptr::eq(call.matches, &given));
}

#[test]
fn test_the_explicit_format_wins_whatever_the_default() {
    let given = matches(&["t"]);
    for (explicit, default) in [
        (Format::Text, Format::Json),
        (Format::Json, Format::Text),
        (Format::Text, Format::Text),
    ] {
        assert_eq!(
            Call::new(&given, Some(explicit), default).format(),
            explicit
        );
    }
}

#[test]
fn test_a_failure_keeps_any_exit_it_is_given() {
    for exit in [
        Exit::OK,
        Exit::FAILED,
        Exit::REFUSED,
        Exit::FATAL_FINDINGS,
        Exit::signal(127),
    ] {
        assert_eq!(Failure::new(Note("x", ""), exit).exit, exit);
    }
}

#[test]
fn test_a_flag_is_false_for_a_value_argument_and_a_value_is_none_for_a_flag() {
    let given = matches(&["t", "--on", "--name", "x"]);
    assert!(!flag(&given, "name"), "a text argument is no flag");
    assert_eq!(one(&given, "on"), None, "a flag is no text");
    assert!(many(&given, "on").is_empty());
}

#[test]
fn test_one_of_a_repeated_argument_is_its_first_and_many_keeps_the_order() {
    let given = Command::new("t")
        .arg(ClapArg::new("tag").long("tag").action(ArgAction::Append))
        .get_matches_from(["t", "--tag", "b", "--tag", "a"]);
    assert_eq!(one(&given, "tag"), Some("b".to_string()));
    assert_eq!(many(&given, "tag"), ["b", "a"]);
}

#[test]
fn test_a_call_with_globals_carries_them_and_keeps_the_other_defaults() {
    let given = matches(&["t"]);
    let call = Call::with_globals(&given, Some(Format::Text), Format::Json, vec!["g"]);
    assert_eq!(call.globals, ["g"]);
    assert!(!call.stdout_is_terminal);
    assert_eq!(call.explicit_format, Some(Format::Text));
    assert_eq!(call.default_format, Format::Json);
    assert_eq!(call.format(), Format::Text);
    assert!(std::ptr::eq(call.matches, &given));
}

// ---------------------------------------------------------------- refusals (ruling 73i)
//
// A failure may carry several refusals; each is said as a failure alone is:
// its message and, where the catalog has its `-fix`, the remedy.

fn both_catalog() -> Catalog {
    Catalog::en_us(&[
        ("cli-support-test", FTL),
        ("cli-support-plain", "plain = { $text }\n"),
    ])
    .expect("a catalog")
}

fn refused(refusals: Vec<Box<dyn Diagnostic>>) -> Failure {
    Failure::new(Note("it broke", "mend it"), Exit::FATAL_FINDINGS).with_refusals(refusals)
}

fn two_refusals() -> Vec<Box<dyn Diagnostic>> {
    vec![Box::new(Note("first", "do one")), Box::new(Plain)]
}

fn said(failure: &Failure, format: Format) -> String {
    let mut err = Vec::new();
    let catalog = both_catalog();
    Voice::new("demo", format, &catalog)
        .say(Said::Failure(failure), &mut err)
        .expect("written");
    String::from_utf8(err).expect("utf-8")
}

#[test]
fn test_a_new_failure_has_no_refusals() {
    assert!(Failure::new(Note("x", ""), Exit::REFUSED)
        .refusals
        .is_empty());
    let boxed = Failure::boxed(Box::new(Plain), Exit::FAILED);
    assert_eq!((boxed.cause.code(), boxed.exit), ("plain", Exit::FAILED));
    assert!(boxed.refusals.is_empty());
}

#[test]
fn test_refusals_keep_the_order_they_are_added_in() {
    let failure = refused(two_refusals()).with_refusal(Note("last", ""));
    let codes: Vec<_> = failure.refusals.iter().map(|r| r.code()).collect();
    assert_eq!(codes, ["note", "plain", "note"]);
    assert_eq!(
        failure.refusals[2].to_string(),
        Note("last", "").to_string()
    );
    assert_eq!(
        failure.exit,
        Exit::FATAL_FINDINGS,
        "the exit is the failure's own"
    );
}

fn said_line(failure: &Failure) -> serde_json::Value {
    let catalog = both_catalog();
    serde_json::to_value(Voice::new("demo", Format::Json, &catalog).line(Said::Failure(failure)))
        .expect("a line serializes")
}

#[test]
fn test_a_failure_without_refusals_is_one_line_with_its_fix_as_an_info_child() {
    let line = said_line(&refused(Vec::new()));
    assert_eq!(line["source"], "demo");
    assert_eq!(line["code"], "note");
    assert_eq!(line["severity_text"], "ERROR");
    assert_eq!(line["message"], "it broke");
    assert_eq!(line["ext"]["exit"], 49);
    assert_eq!(line["children"].as_array().unwrap().len(), 1);
    assert_eq!(line["children"][0]["severity_text"], "INFO");
    assert_eq!(line["children"][0]["message"], "mend it");
    assert_eq!(
        said(&refused(Vec::new()), Format::Text),
        "demo: error: it broke\n  note: mend it\n"
    );
}

#[test]
fn test_a_failure_without_a_fix_message_has_no_info_child() {
    let failure = Failure::new(Plain, Exit::REFUSED);
    assert_eq!(said_line(&failure)["children"], serde_json::json!([]));
    assert_eq!(
        said(&failure, Format::Text),
        "demo: error: no \"remedy\" here\n"
    );
}

#[test]
fn test_refusals_under_json_are_children_in_order_each_with_its_own_fix() {
    let line = said_line(&refused(two_refusals()));
    let children = line["children"].as_array().unwrap();
    let said: Vec<(&str, &str)> = children
        .iter()
        .map(|c| {
            (
                c["severity_text"].as_str().unwrap(),
                c["message"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("INFO", "mend it"),
            ("ERROR", "first"),
            ("ERROR", "no \"remedy\" here")
        ]
    );
    assert_eq!(children[1]["code"], "note");
    assert_eq!(children[1]["children"][0]["message"], "do one");
    assert_eq!(children[2]["children"], serde_json::json!([]));
}

#[test]
fn test_refusals_under_text_are_indented_under_the_failure_each_with_its_fix() {
    assert_eq!(
        said(&refused(two_refusals()), Format::Text),
        concat!(
            "demo: error: it broke\n",
            "  note: mend it\n",
            "  error: first\n",
            "    note: do one\n",
            "  error: no \"remedy\" here\n"
        )
    );
}

#[test]
fn test_saying_a_failure_on_a_closed_stream_is_the_write_error() {
    let catalog = both_catalog();
    assert!(Voice::new("demo", Format::Text, &catalog)
        .say(Said::Failure(&refused(two_refusals())), &mut Closed)
        .is_err());
}
