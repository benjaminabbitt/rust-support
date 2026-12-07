use std::io::ErrorKind;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

use super::Cuttable;

/// A connected pair: the cuttable end, and the peer's.
async fn pair(switch: &watch::Sender<bool>) -> (Cuttable, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let peer = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let (accepted, _) = listener.accept().await.unwrap();
    (Cuttable::new(accepted, switch.subscribe()), peer)
}

#[tokio::test]
async fn test_a_connection_carries_bytes_both_ways_until_it_is_cut() {
    let (switch, _keep) = watch::channel(false);
    let (mut cuttable, mut peer) = pair(&switch).await;
    peer.write_all(b"ping").await.unwrap();
    let mut got = [0u8; 4];
    cuttable.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"ping");
    cuttable.write_all(b"pong").await.unwrap();
    cuttable.flush().await.unwrap();
    peer.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"pong");
}

#[tokio::test]
async fn test_a_read_waiting_for_bytes_fails_the_moment_the_switch_is_flipped() {
    let (switch, _keep) = watch::channel(false);
    let (mut cuttable, _peer) = pair(&switch).await;
    let waiting = tokio::spawn(async move {
        let mut byte = [0u8; 1];
        cuttable.read(&mut byte).await
    });
    switch.send(true).unwrap();
    let ended = waiting.await.unwrap();
    assert_eq!(ended.unwrap_err().kind(), ErrorKind::ConnectionAborted);
}

#[tokio::test]
async fn test_a_cut_connection_fails_every_write_and_flush() {
    let (switch, _keep) = watch::channel(false);
    let (mut cuttable, _peer) = pair(&switch).await;
    switch.send(true).unwrap();
    assert_eq!(
        cuttable.write(b"x").await.unwrap_err().kind(),
        ErrorKind::ConnectionAborted
    );
    assert_eq!(
        cuttable.flush().await.unwrap_err().kind(),
        ErrorKind::ConnectionAborted
    );
    let mut byte = [0u8; 1];
    assert_eq!(
        cuttable.read(&mut byte).await.unwrap_err().kind(),
        ErrorKind::ConnectionAborted
    );
}

#[tokio::test]
async fn test_a_switch_that_is_dropped_is_a_cut_for_nobody_is_left_to_hold_the_connection() {
    let (switch, _keep) = watch::channel(false);
    let (mut cuttable, _peer) = pair(&switch).await;
    drop(switch);
    let mut byte = [0u8; 1];
    assert_eq!(
        cuttable.read(&mut byte).await.unwrap_err().kind(),
        ErrorKind::ConnectionAborted
    );
}

#[tokio::test]
async fn test_shutting_a_connection_down_tells_the_peer_even_before_any_cut() {
    let (switch, _keep) = watch::channel(false);
    let (mut cuttable, mut peer) = pair(&switch).await;
    cuttable.shutdown().await.unwrap();
    let mut byte = [0u8; 1];
    assert_eq!(
        peer.read(&mut byte).await.unwrap(),
        0,
        "the peer sees the end"
    );
}

#[tokio::test]
async fn test_the_peer_is_told_the_connection_is_over_once_it_is_dropped() {
    let (switch, _keep) = watch::channel(false);
    let (cuttable, mut peer) = pair(&switch).await;
    drop(cuttable);
    let mut byte = [0u8; 1];
    assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
}
