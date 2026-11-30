use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use occurrence::{Mint, OccurrenceId};

use super::SystemMint;

#[test]
fn test_system_mint_occurrence_ids_are_strictly_ordered() {
    let mint = SystemMint::new();
    let ids: Vec<OccurrenceId> = (0..5000).map(|_| mint.occurrence()).collect();
    assert!(ids.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn test_system_mint_occurrence_ids_are_ordered_across_threads_of_one_process() {
    let a = SystemMint::new().occurrence();
    let b = std::thread::spawn(|| SystemMint::new().occurrence())
        .join()
        .unwrap();
    assert!(a < b);
}

#[test]
fn test_system_mint_occurrence_ids_are_version_7_stamped_with_now() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let id = SystemMint::new().occurrence();
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(OccurrenceId::from_bytes(*id.as_bytes()).unwrap(), id);
    assert!(
        (before..=after + 1).contains(&id.unix_ms()),
        "{}",
        id.unix_ms()
    );
}

#[test]
fn test_system_mint_trace_ids_are_random_and_never_zero() {
    let mint = SystemMint::new();
    let ids: HashSet<[u8; 16]> = (0..200).map(|_| mint.trace_id().0).collect();
    assert_eq!(ids.len(), 200);
    assert!(!ids.contains(&[0; 16]));
}

#[test]
fn test_system_mint_span_ids_are_random_and_never_zero() {
    let mint = SystemMint::new();
    let ids: HashSet<[u8; 8]> = (0..200).map(|_| mint.span_id().0).collect();
    assert_eq!(ids.len(), 200);
    assert!(!ids.contains(&[0; 8]));
}

#[test]
fn test_system_mint_trace_and_span_ids_do_not_share_bytes() {
    let mint = SystemMint::new();
    let trace = mint.trace_id().0;
    let span = mint.span_id().0;
    assert_ne!(trace[..8], span);
}

#[test]
fn test_nonzero_draws_again_after_an_all_zero_draw() {
    // Force the case the OS's randomness never produces in practice.
    let mut draws = [[0u8; 4], [0, 0, 7, 0]].into_iter();
    let bytes: [u8; 4] =
        super::nonzero(|buf: &mut [u8]| buf.copy_from_slice(&draws.next().unwrap()));
    assert_eq!(bytes, [0, 0, 7, 0]);
}
