//! The errors' English and the catalog.

use coded_diagnostic::Diagnostic;

presentation::english_for!(&[crate::EN_US.1]);

use super::{diagnostic_samples, ConnectKind, DialError};

fn arg_names(d: &dyn Diagnostic) -> Vec<&str> {
    d.args().into_iter().map(|(name, _)| name).collect()
}

#[test]
fn test_a_connection_that_failed_names_the_endpoint_and_why() {
    let connect = DialError::Connect {
        endpoint: "https://127.0.0.1:9".to_string(),
        kind: ConnectKind::Refused,
    };
    assert_eq!(
        connect.english(),
        "could not connect to https://127.0.0.1:9 with the pinned certificate: refused"
    );
    assert_eq!(connect.code(), coded_diagnostic::code!("connect"));
    assert_eq!(arg_names(&connect), ["endpoint", "kind"]);
}

/// The cause is one word of a bounded set, each its own.
#[test]
fn test_each_kind_of_connect_failure_is_its_own_word() {
    let words: Vec<String> = [
        ConnectKind::Refused,
        ConnectKind::Closed,
        ConnectKind::TimedOut,
        ConnectKind::Rejected,
        ConnectKind::Unfinished,
    ]
    .into_iter()
    .map(|kind| {
        DialError::Connect {
            endpoint: "https://127.0.0.1:9".to_string(),
            kind,
        }
        .english()
        .rsplit(": ")
        .next()
        .unwrap()
        .to_string()
    })
    .collect();
    assert_eq!(
        words,
        ["refused", "closed", "timed-out", "rejected", "unfinished"]
    );
}

#[test]
fn test_a_refused_endpoint_carries_the_endpoint_errors_own_code_and_args_as_its_cause() {
    let endpoint = DialError::Endpoint {
        cause: local_record::EndpointError::Plaintext {
            endpoint: "http://127.0.0.1:9".to_string(),
        },
    };
    assert_eq!(endpoint.code(), coded_diagnostic::code!("endpoint"));
    assert_eq!(arg_names(&endpoint), ["cause"]);
}

#[test]
fn test_every_error_has_a_catalog_message_with_exactly_its_args() {
    use fluent_syntax::ast::{Entry, Expression, InlineExpression, PatternElement};

    let resource = fluent_syntax::parser::parse(crate::EN_US.1).expect("the catalog parses");
    let samples = diagnostic_samples();
    let mut catalog: Vec<&str> = resource
        .body
        .iter()
        .filter_map(|e| match e {
            Entry::Message(m) => Some(m.id.name),
            _ => None,
        })
        .collect();
    catalog.sort_unstable();
    let mut sampled: Vec<&str> = samples.iter().map(|s| s.code()).collect();
    sampled.sort_unstable();
    assert_eq!(catalog, sampled, "catalog messages and samples");
    for sample in samples {
        // Display is the key and args, never English.
        assert_eq!(
            sample.to_string(),
            coded_diagnostic::Report::of(&*sample).to_string(),
            "{}",
            sample.code()
        );
        let message = resource
            .body
            .iter()
            .find_map(|e| match e {
                Entry::Message(m) if m.id.name == sample.code() => Some(m),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no message for {}", sample.code()));
        let mut used: Vec<&str> = message
            .value
            .iter()
            .flat_map(|p| &p.elements)
            .filter_map(|el| match el {
                PatternElement::Placeable {
                    expression: Expression::Inline(InlineExpression::VariableReference { id }),
                } => Some(id.name),
                _ => None,
            })
            .collect();
        used.sort_unstable();
        used.dedup();
        let mut args = arg_names(&*sample);
        args.sort_unstable();
        assert_eq!(used, args, "{}", sample.code());
    }
}

/// The catalog is exported under the crate's package name, and every code
/// is under that name, with its message using exactly its args.
#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        coded_diagnostic::catalog::check(name, text, &diagnostic_samples()),
        []
    );
}

/// The generated page is what the catalog makes: after a change to the
/// catalog, `just regen-diagnostic-pages`.
#[test]
fn test_the_diagnostics_page_is_current() {
    let (name, text) = super::EN_US;
    let on_disk = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../docs/diagnostics/",
        env!("CARGO_PKG_NAME"),
        ".md"
    ));
    assert_eq!(
        coded_diagnostic::catalog::check_page(name, text, on_disk),
        []
    );
}

#[test]
fn test_the_docs_anchor_each_code_on_the_crates_page() {
    let (name, docs) = super::DOCS;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        docs.url("demo-gap"),
        format!(
            "https://github.com/benjaminabbitt/rust-support/blob/main/docs/diagnostics/{name}.md#demo-gap"
        )
    );
}
