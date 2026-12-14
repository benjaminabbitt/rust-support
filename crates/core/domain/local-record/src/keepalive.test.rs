use std::time::Duration;

use super::{Keepalive, KEEPALIVE_INTERVAL, KEEPALIVE_TIMEOUT};

#[test]
fn test_the_default_is_the_named_constants() {
    let keepalive = Keepalive::default();
    assert_eq!(keepalive.interval, KEEPALIVE_INTERVAL);
    assert_eq!(keepalive.timeout, KEEPALIVE_TIMEOUT);
}

#[test]
fn test_the_named_constants_are_these_values() {
    assert_eq!(KEEPALIVE_INTERVAL, Duration::from_secs(30));
    assert_eq!(KEEPALIVE_TIMEOUT, Duration::from_secs(10));
}

/// A silent peer is found within thirty to sixty seconds with the defaults: the
/// ping's interval plus its timeout.
#[test]
fn test_a_silent_peer_is_found_within_thirty_to_sixty_seconds() {
    let within = Keepalive::default().detects_within();
    assert!(within >= Duration::from_secs(30), "{within:?}");
    assert!(within <= Duration::from_secs(60), "{within:?}");
}

#[test]
fn test_a_keepalive_of_the_callers_own_is_what_it_says() {
    let keepalive = Keepalive::new(Duration::from_millis(100), Duration::from_millis(50));
    assert_eq!(keepalive.interval, Duration::from_millis(100));
    assert_eq!(keepalive.timeout, Duration::from_millis(50));
    assert_eq!(keepalive.detects_within(), Duration::from_millis(150));
}
