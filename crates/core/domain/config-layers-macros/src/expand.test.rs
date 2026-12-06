use proc_macro2::TokenStream;
use quote::quote;

use super::{
    located, path, BAD_HOLE, BAD_OVERLAY_NAME, EMPTY_VIRTUAL, HOLE_NOT_WHOLE_SEGMENT,
    TOO_FEW_ARGUMENTS, UNMATCHED_BRACE, UNUSED_ARGUMENT,
};

/// The expansion, as tokens, of `path!(input)`.
fn expanded(input: TokenStream) -> String {
    path(input).unwrap().to_string()
}

fn same(expected: TokenStream, input: TokenStream) {
    assert_eq!(expanded(input), expected.to_string());
}

#[test]
fn a_literal_path_expands_to_keys_and_indexes() {
    same(
        quote!(::config_layers::Path::root()
            .key("agents")
            .key("batch")
            .index(0usize)),
        quote!("agents.batch[0]"),
    );
}

#[test]
fn the_root_expands_to_the_root() {
    same(quote!(::config_layers::Path::root()), quote!(""));
}

#[test]
fn a_quoted_key_is_one_key_even_a_star_or_a_hash_one() {
    same(
        quote!(::config_layers::Path::root()
            .key("a.b")
            .key("#env")
            .key("*")),
        quote!("\"a.b\".\"#env\".\"*\""),
    );
}

#[test]
fn a_bare_star_is_the_wildcard() {
    same(
        quote!(::config_layers::Path::root().key("agents").wildcard()),
        quote!("agents.*"),
    );
}

#[test]
fn a_named_capture_is_one_whole_key_from_the_callers_scope() {
    same(
        quote!(::config_layers::Path::root()
            .key("agents")
            .key(&name)
            .overlay(ENV)),
        quote!("agents.{name}.#env"),
    );
}

#[test]
fn a_positional_capture_takes_the_next_expression() {
    same(
        quote!(::config_layers::Path::root()
            .key("agents")
            .key(&(agent.name()))
            .overlay(ENV)),
        quote!("agents.{}.#env", agent.name()),
    );
}

#[test]
fn the_built_in_overlay_is_the_crates_own_const() {
    same(
        quote!(::config_layers::Path::root()
            .key("auth")
            .overlay(::config_layers::USED)
            .key("env")),
        quote!("auth.#used.env"),
    );
}

#[test]
fn an_overlay_is_the_const_of_its_name_upper_cased() {
    same(
        quote!(::config_layers::Path::root().overlay(ENGINE).key("auth")),
        quote!("#engine.auth"),
    );
}

#[test]
fn a_doubled_brace_is_a_literal_one() {
    same(
        quote!(::config_layers::Path::root().key("a{b}")),
        quote!("a{{b}}"),
    );
}

#[test]
fn a_malformed_path_is_the_doc_path_error_at_the_byte_of_the_original() {
    let err = path(quote!("a..b")).unwrap_err();
    assert_eq!(err.to_string(), "doc-path-empty-key path=a..b at=2");
}

#[test]
fn a_hole_before_the_fault_does_not_shift_its_byte() {
    // `agents.{name}.` is 14 bytes: the fault is at byte 14 of the literal.
    let err = path(quote!("agents.{name}..env")).unwrap_err();
    assert_eq!(
        err.to_string(),
        "doc-path-empty-key path=agents.{name}..env at=14"
    );
}

#[test]
fn what_is_not_a_whole_segment_or_a_name_is_refused_with_its_message_and_byte() {
    let cases = [
        (quote!("agents.x{name}"), HOLE_NOT_WHOLE_SEGMENT, 7),
        (quote!("\"a{name}\""), HOLE_NOT_WHOLE_SEGMENT, 0),
        (quote!("ok.#{name}"), HOLE_NOT_WHOLE_SEGMENT, 3),
        (quote!("a.{0}"), BAD_HOLE, 2),
        (quote!("a.{name:?}"), BAD_HOLE, 2),
        (quote!("a.{ not an ident }"), BAD_HOLE, 2),
        (quote!("a.{}"), TOO_FEW_ARGUMENTS, 2),
        (quote!("a.b", extra), UNUSED_ARGUMENT, 0),
        (quote!("a.#en-v"), BAD_OVERLAY_NAME, 2),
        (quote!("a.#"), EMPTY_VIRTUAL, 2),
        (quote!("a.{name"), UNMATCHED_BRACE, 2),
        (quote!("a}"), UNMATCHED_BRACE, 0),
    ];
    for (input, message, at) in cases {
        let err = path(input.clone()).unwrap_err();
        assert_eq!(err.to_string(), located(message, at), "{input}");
    }
}

#[test]
fn a_literal_is_required() {
    assert!(path(quote!(not_a_literal)).is_err());
}
