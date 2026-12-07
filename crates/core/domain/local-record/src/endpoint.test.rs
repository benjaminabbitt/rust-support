use coded_diagnostic::Diagnostic;

use super::{endpoint_url, parse_endpoint, Dial};
use crate::EndpointError;

fn dial(host: &str, port: u16) -> Dial {
    Dial {
        host: host.to_string(),
        port,
    }
}

#[test]
fn test_an_endpoint_is_an_https_url_of_host_and_port() {
    assert_eq!(
        endpoint_url("127.0.0.1", 40123).unwrap(),
        "https://127.0.0.1:40123"
    );
    assert_eq!(endpoint_url("localhost", 7).unwrap(), "https://localhost:7");
    assert_eq!(endpoint_url("::1", 9).unwrap(), "https://[::1]:9");
}

#[test]
fn test_port_zero_is_no_endpoint() {
    assert_eq!(
        endpoint_url("127.0.0.1", 0),
        Err(EndpointError::PortZero {
            endpoint: "https://127.0.0.1:0".to_string()
        })
    );
    assert_eq!(
        endpoint_url("::1", 0),
        Err(EndpointError::PortZero {
            endpoint: "https://[::1]:0".to_string()
        })
    );
    for text in ["https://h:0", "http://h:0", "https://[::1]:0"] {
        assert_eq!(
            parse_endpoint(text),
            Err(EndpointError::PortZero {
                endpoint: text.to_string()
            }),
            "{text}"
        );
    }
    assert!(endpoint_url("h", 1).is_ok());
    assert!(parse_endpoint("https://h:1").is_ok());
}

#[test]
fn test_a_url_parses_back_to_the_dial_it_was_made_from() {
    for (host, port) in [("127.0.0.1", 40123), ("localhost", 65535), ("::1", 1)] {
        let url = endpoint_url(host, port).unwrap();
        let parsed = parse_endpoint(&url).unwrap();
        assert_eq!(parsed, dial(host, port));
        assert_eq!(parsed.url(), url);
    }
    assert_eq!(dial("fe80::1", 8).url(), "https://[fe80::1]:8");
}

#[test]
fn test_a_plaintext_endpoint_is_a_typed_refusal_not_a_dial() {
    for text in [
        "http://127.0.0.1:9",
        "http://[::1]:9",
        "http://h.example:65535",
    ] {
        let error = parse_endpoint(text).unwrap_err();
        assert_eq!(
            error,
            EndpointError::Plaintext {
                endpoint: text.to_string()
            },
            "{text}"
        );
        assert_eq!(error.code(), coded_diagnostic::code!("endpoint-plaintext"));
    }
}

#[test]
fn test_what_is_not_a_url_of_host_and_port_is_malformed() {
    for text in [
        "",
        "127.0.0.1:9",
        "https://",
        "https://:9",
        "https://h",
        "https://h:65536",
        "https://h:x",
        "https://h:-1",
        "https://h:9/path",
        "https://h:9/",
        "https://u@h:9",
        "https://[::1:9",
        "https://[::1]9",
        "https://h:9 ",
        "https://h :9",
        "/run/user/1000/a.sock",
        "http://h",
    ] {
        assert_eq!(
            parse_endpoint(text),
            Err(EndpointError::Malformed {
                endpoint: text.to_string()
            }),
            "{text:?}"
        );
    }
}

/// An empty scheme and a scheme with an illegal character are malformed, not
/// an unsupported scheme; only a well-formed other scheme is `Scheme`.
#[test]
fn test_a_scheme_other_than_http_and_https_is_a_scheme_error_only_when_well_formed() {
    for text in [
        "://h:9",
        "ht tp://h:9",
        "ht_tp://h:9",
        "ht/tp://h:9",
        "h\ttp://h:9",
    ] {
        assert_eq!(
            parse_endpoint(text),
            Err(EndpointError::Malformed {
                endpoint: text.to_string()
            }),
            "{text:?}"
        );
    }
    for scheme in ["ftp", "ws+x", "a-b", "a.b", "h2", "grpc"] {
        assert_eq!(
            parse_endpoint(&format!("{scheme}://h:9")),
            Err(EndpointError::Scheme {
                scheme: scheme.to_string()
            }),
            "{scheme}"
        );
    }
}

#[test]
fn test_the_scheme_is_https_in_lowercase_only() {
    assert_eq!(
        parse_endpoint("HTTPS://h:9"),
        Err(EndpointError::Scheme {
            scheme: "HTTPS".to_string()
        })
    );
}
