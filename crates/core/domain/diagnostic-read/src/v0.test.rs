//! What today's unstamped shapes say, from literals as the writers write
//! them.

use coded_diagnostic::Severity;
use serde_json::{from_str, json};

use super::V0;
use crate::Diag;

fn diag(text: &str) -> Diag {
    let old: V0 = from_str(text).expect("a v0 shape");
    Diag::try_from(old).expect("migrates")
}

#[test]
fn test_an_envelope_is_an_error_with_its_code_args_and_message() {
    let diag = diag(
        r#"{"code":"a-b","args":{"n":1,"cause":{"code":"c","args":{},"message":"m"}},"message":"it"}"#,
    );
    assert_eq!(diag.level, Severity::Error);
    assert_eq!(diag.code, "a-b");
    assert_eq!(diag.message, "it");
    assert_eq!(diag.ext.args["n"], json!(1));
    assert_eq!(diag.ext.args["cause"]["code"], json!("c"));
    assert_eq!(diag.source, None);
    assert!(diag.children.is_empty());
    assert_eq!(diag.ext.tidemark, None);
    assert_eq!(diag.rendered, None);
}

#[test]
fn test_an_envelope_without_args_has_none() {
    let diag = diag(r#"{"code":"a","message":"m"}"#);
    assert!(diag.ext.args.is_empty());
}

#[test]
fn test_a_fix_is_a_help_child_and_a_refusal_an_error_child_with_its_own_fix() {
    let diag = diag(
        r#"{"code":"a","args":{},"message":"m","fix":"do x","refusals":[
            {"code":"r","args":{"k":"v"},"message":"rm","fix":"do y"}]}"#,
    );
    let [fix, refusal] = diag.children.as_slice() else {
        panic!("{:?}", diag.children)
    };
    assert_eq!(
        (fix.level, fix.code.as_deref(), fix.message.as_str()),
        (Severity::Help, None, "do x")
    );
    assert_eq!(
        (
            refusal.level,
            refusal.code.as_deref(),
            refusal.message.as_str()
        ),
        (Severity::Error, Some("r"), "rm")
    );
    assert_eq!(refusal.children.len(), 1);
    assert_eq!(refusal.children[0].level, Severity::Help);
    assert_eq!(refusal.children[0].message, "do y");
}

#[test]
fn test_a_notice_is_a_warning_said_by_its_program_with_its_remedy_as_help() {
    let diag = diag(r#"{"prog":"p","code":"p-n","warning":"careful","remedy":"stop"}"#);
    assert_eq!(diag.level, Severity::Warning);
    assert_eq!(diag.source.as_deref(), Some("p"));
    assert_eq!(diag.code, "p-n");
    assert_eq!(diag.message, "careful");
    assert!(diag.ext.args.is_empty());
    assert_eq!(diag.children.len(), 1);
    assert_eq!(diag.children[0].message, "stop");
    assert_eq!(diag.children[0].level, Severity::Help);
}

#[test]
fn test_a_notice_with_an_empty_remedy_has_no_help() {
    let diag = diag(r#"{"prog":"p","code":"p-n","warning":"careful","remedy":""}"#);
    assert!(diag.children.is_empty());
}

#[test]
fn test_a_notice_is_told_from_an_envelope_by_its_warning() {
    let old: V0 = from_str(r#"{"prog":"p","code":"c","warning":"w"}"#).unwrap();
    assert!(matches!(old, V0::Notice(_)));
    let old: V0 = from_str(r#"{"code":"c","args":{},"message":"w"}"#).unwrap();
    assert!(matches!(old, V0::Envelope(_)));
}
