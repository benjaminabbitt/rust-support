use std::time::Duration;

use super::{Limits, MAX_CONCURRENT_STREAMS, REQUEST_TIMEOUT, STOP_GRACE, TLS_HANDSHAKE_TIMEOUT};

#[test]
fn test_the_default_limits_are_the_named_constants() {
    let limits = Limits::default();
    assert_eq!(limits.request_timeout, REQUEST_TIMEOUT);
    assert_eq!(limits.tls_handshake_timeout, TLS_HANDSHAKE_TIMEOUT);
    assert_eq!(limits.max_concurrent_streams.get(), MAX_CONCURRENT_STREAMS);
}

#[test]
fn test_the_named_constants_are_these_values() {
    assert_eq!(STOP_GRACE, Duration::from_secs(3));
    assert_eq!(REQUEST_TIMEOUT, Duration::from_secs(30));
    assert_eq!(MAX_CONCURRENT_STREAMS, 32);
    assert_eq!(TLS_HANDSHAKE_TIMEOUT, Duration::from_secs(5));
}
