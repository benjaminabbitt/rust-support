//! The parser's errors: an answer to print, or a usage error to say.

use clap::{Arg, ArgAction, Command};
use exit_code::Exit;

use super::{parse_failure, Parsed, Usage};

fn command() -> Command {
    Command::new("demo").version("1.2.3").about("a demo").arg(
        Arg::new("verbose")
            .long("verbose")
            .action(ArgAction::SetTrue),
    )
}

fn parsed(args: &[&str]) -> Parsed {
    let error = command()
        .try_get_matches_from(args.iter().copied())
        .expect_err("the parser stops");
    parse_failure(&error)
}

#[test]
fn test_help_is_an_answer_holding_the_help_text() {
    let Parsed::Answer(text) = parsed(&["demo", "--help"]) else {
        panic!("help is an answer");
    };
    assert!(text.contains("a demo"), "{text}");
    assert!(text.contains("--verbose"), "{text}");
    assert!(!text.contains('\u{1b}'), "no escape codes: {text:?}");
}

#[test]
fn test_the_version_is_an_answer() {
    assert_eq!(
        parsed(&["demo", "--version"]),
        Parsed::Answer("demo 1.2.3\n".to_string())
    );
}

#[test]
fn test_an_unknown_argument_is_a_usage_error_whose_message_has_no_error_prefix() {
    let Parsed::Usage(usage) = parsed(&["demo", "--bogus"]) else {
        panic!("a usage error");
    };
    assert_eq!(usage.message(), "unexpected argument '--bogus' found");
    assert_eq!(usage.exit(), Exit::REFUSED);
}

#[test]
fn test_the_usage_and_the_hint_are_the_fix() {
    let Parsed::Usage(usage) = parsed(&["demo", "--bogus"]) else {
        panic!("a usage error");
    };
    assert!(usage.hint().contains("Usage: demo"), "{}", usage.hint());
    assert!(usage.hint().contains("--help"), "{}", usage.hint());
    assert!(!usage.hint().starts_with('\n'), "{:?}", usage.hint());
    assert!(!usage.hint().ends_with('\n'), "{:?}", usage.hint());
}

#[test]
fn test_a_usage_error_names_its_code_and_args() {
    use coded_diagnostic::Diagnostic;
    let usage = Usage::new("m", "h", Exit::REFUSED);
    assert_eq!(usage.code(), "cli-support-usage");
    assert_eq!(usage.to_string(), "cli-support-usage ext_err_txt=m hint=h");
}

#[test]
fn test_a_missing_value_is_a_usage_error_too() {
    let command =
        Command::new("demo").arg(Arg::new("name").long("name").required(true).num_args(1));
    let error = command
        .try_get_matches_from(["demo"])
        .expect_err("a required argument");
    let Parsed::Usage(usage) = parse_failure(&error) else {
        panic!("a usage error");
    };
    assert!(usage.message().contains("--name"), "{}", usage.message());
    assert!(
        !usage.message().contains("Usage:"),
        "the usage is the hint's: {}",
        usage.message()
    );
}
