use std::net::SocketAddr;

use super::require_loopback;
use crate::ServeError;

fn addr(text: &str) -> SocketAddr {
    text.parse().expect("an address")
}

#[test]
fn test_loopback_addresses_are_accepted_with_any_port() {
    for text in [
        "127.0.0.1:0",
        "127.0.0.1:4242",
        "127.0.0.2:1",
        "127.255.255.254:65535",
        "[::1]:0",
        "[::1]:4242",
    ] {
        assert_eq!(require_loopback(addr(text)), Ok(()), "{text}");
    }
}

#[test]
fn test_unspecified_addresses_are_refused() {
    for text in ["0.0.0.0:0", "0.0.0.0:4242", "[::]:0", "[::]:4242"] {
        assert_eq!(
            require_loopback(addr(text)),
            Err(ServeError::NotLoopback {
                addr: text.to_string()
            }),
            "{text}"
        );
    }
}

#[test]
fn test_addresses_that_are_not_loopback_are_refused() {
    for text in [
        "192.0.2.1:0",
        "10.0.0.1:4242",
        "172.16.0.1:1",
        "169.254.1.1:1",
        "128.0.0.1:1",
        "126.255.255.255:1",
        "255.255.255.255:1",
        "[2001:db8::1]:0",
        "[fe80::1]:0",
        "[::2]:0",
        // IPv4-mapped: refused whatever the mapped address is.
        "[::ffff:127.0.0.1]:0",
        "[::ffff:10.0.0.1]:0",
    ] {
        assert_eq!(
            require_loopback(addr(text)),
            Err(ServeError::NotLoopback {
                addr: text.to_string()
            }),
            "{text}"
        );
    }
}
