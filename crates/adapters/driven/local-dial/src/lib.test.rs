//! The pinned channel against servers of the test's own (tonic's, with
//! the standard health service), and the bearer interceptor.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use bearer_token::Token;
use local_record::{EndpointError, Keepalive, PublicCert, TlsIdentity};
use local_tls::{mint, CertNames};
use tokio::sync::{mpsc, oneshot};
use tonic::service::Interceptor;
use tonic::transport::{Identity, Server, ServerTlsConfig};
use tonic_health::pb::health_client::HealthClient;
use tonic_health::pb::HealthCheckRequest;

use super::{pinned_channel, BearerInterceptor, ConnectKind, DialError};

presentation::english_for!(&[crate::EN_US.1]);

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The most a test waits for what must happen, never a pause: a failing run
/// ends in this, a passing one far sooner.
const BOUND: Duration = Duration::from_secs(30);

/// A connect timeout short enough to wait out and long enough for a
/// handshake on a loaded host.
const SHORT_CONNECT: Duration = Duration::from_millis(500);

fn now() -> std::time::SystemTime {
    std::time::SystemTime::now()
}

fn identity_for(ip: IpAddr) -> TlsIdentity {
    mint(&CertNames::dialing(ip), now(), Duration::from_secs(3_600)).expect("a certificate")
}

fn token() -> Token {
    Token::from_bytes([0x5a; 32])
}

/// A TLS server presenting `identity`, serving the standard health service
/// on `ip` and a port the system gives; each call's `authorization` header
/// is sent to `calls`. Stopped when dropped.
struct Served {
    addr: SocketAddr,
    calls: mpsc::UnboundedReceiver<Option<String>>,
    _stop: oneshot::Sender<()>,
}

async fn serve(identity: &TlsIdentity, ip: IpAddr) -> Served {
    let listener = tokio::net::TcpListener::bind((ip, 0))
        .await
        .expect("a port");
    let addr = listener.local_addr().unwrap();
    let (calls_tx, calls) = mpsc::unbounded_channel();
    let (stop, stopped) = oneshot::channel::<()>();
    let (_reporter, health) = tonic_health::server::health_reporter();
    let tls = ServerTlsConfig::new().identity(Identity::from_pem(
        identity.public().to_pem(),
        identity.key_pem(),
    ));
    let record = move |request: tonic::Request<()>| {
        let header = request
            .metadata()
            .get("authorization")
            .map(|v| v.to_str().unwrap().to_string());
        let _ = calls_tx.send(header);
        Ok(request)
    };
    tokio::spawn(
        Server::builder()
            .tls_config(tls)
            .unwrap()
            .layer(tonic::service::InterceptorLayer::new(record))
            .add_service(health)
            .serve_with_incoming_shutdown(
                tokio_stream::wrappers::TcpListenerStream::new(listener),
                async {
                    let _ = stopped.await;
                },
            ),
    );
    Served {
        addr,
        calls,
        _stop: stop,
    }
}

fn url(addr: SocketAddr) -> String {
    format!("https://{addr}")
}

async fn dial(
    addr: SocketAddr,
    pinned: &TlsIdentity,
) -> Result<tonic::transport::Channel, DialError> {
    tokio::time::timeout(
        BOUND,
        pinned_channel(
            &url(addr),
            pinned.public(),
            Duration::from_secs(10),
            Keepalive::default(),
        ),
    )
    .await
    .expect("the dial ends")
}

async fn check(
    channel: tonic::transport::Channel,
    interceptor: BearerInterceptor,
) -> Result<(), tonic::Status> {
    HealthClient::with_interceptor(channel, interceptor)
        .check(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .map(|_| ())
}

#[tokio::test]
async fn test_a_client_that_pins_the_servers_certificate_connects_and_calls() {
    let identity = identity_for(LOOPBACK);
    let served = serve(&identity, LOOPBACK).await;
    let channel = dial(served.addr, &identity)
        .await
        .expect("the pinned certificate is trusted");
    check(channel, BearerInterceptor::new(&token()))
        .await
        .expect("a call over the pinned channel");
}

#[tokio::test]
async fn test_a_client_that_pins_another_certificate_refuses_the_server() {
    let served_identity = identity_for(LOOPBACK);
    let served = serve(&served_identity, LOOPBACK).await;
    // The same address and names, another key: not the one pinned.
    let other = identity_for(LOOPBACK);
    let refused = dial(served.addr, &other)
        .await
        .expect_err("another certificate");
    assert!(
        matches!(
            refused,
            DialError::Connect {
                kind: ConnectKind::Rejected,
                ..
            }
        ),
        "{refused:?}"
    );
}

#[tokio::test]
async fn test_the_pinned_certificate_must_answer_to_the_host_dialed() {
    // A certificate for another loopback address than the one served and
    // dialed: pinned, and still refused, for the name it is checked against
    // is the host in the endpoint.
    let for_another_address = identity_for(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)));
    let served = serve(&for_another_address, LOOPBACK).await;
    let refused = dial(served.addr, &for_another_address)
        .await
        .expect_err("the certificate names another address");
    assert!(matches!(refused, DialError::Connect { .. }), "{refused:?}");
}

#[tokio::test]
async fn test_no_root_but_the_pinned_certificate_is_trusted() {
    // Two servers, two certificates, one pin: the one it is is reached and
    // the other is not, though both are self-signed for the same address.
    let a = identity_for(LOOPBACK);
    let b = identity_for(LOOPBACK);
    let served_a = serve(&a, LOOPBACK).await;
    let served_b = serve(&b, LOOPBACK).await;
    assert!(dial(served_a.addr, &a).await.is_ok());
    assert!(dial(served_b.addr, &b).await.is_ok());
    assert!(dial(served_a.addr, &b).await.is_err());
    assert!(dial(served_b.addr, &a).await.is_err());
}

#[tokio::test]
async fn test_a_plaintext_endpoint_is_refused_before_anything_is_dialed() {
    let identity = identity_for(LOOPBACK);
    // Nothing listens at the port, and the refusal is not a connect error.
    let refused = pinned_channel(
        "http://127.0.0.1:9",
        identity.public(),
        SHORT_CONNECT,
        Keepalive::default(),
    )
    .await
    .expect_err("plaintext");
    assert_eq!(
        refused,
        DialError::Endpoint {
            cause: EndpointError::Plaintext {
                endpoint: "http://127.0.0.1:9".to_string()
            }
        }
    );
}

#[tokio::test]
async fn test_an_endpoint_that_is_not_a_url_of_host_and_port_is_refused() {
    let identity = identity_for(LOOPBACK);
    for text in [
        "",
        "127.0.0.1:9",
        "https://127.0.0.1",
        "https://127.0.0.1:0",
        "https://127.0.0.1:9/x",
        "ftp://127.0.0.1:9",
    ] {
        let refused = pinned_channel(text, identity.public(), SHORT_CONNECT, Keepalive::default())
            .await
            .expect_err(text);
        assert!(
            matches!(refused, DialError::Endpoint { .. }),
            "{text}: {refused:?}"
        );
    }
}

#[tokio::test]
async fn test_nothing_listening_is_a_connect_error() {
    let identity = identity_for(LOOPBACK);
    let free = {
        let listener = tokio::net::TcpListener::bind((LOOPBACK, 0)).await.unwrap();
        listener.local_addr().unwrap()
    };
    let refused = dial(free, &identity).await.expect_err("nobody listens");
    assert_eq!(
        refused,
        DialError::Connect {
            endpoint: url(free),
            kind: ConnectKind::Refused
        }
    );
}

/// What a failed dial renders as holds none of tonic's `Debug` output (its
/// type names, the operating system's error struct, the address twice): the
/// message is the catalog's sentence and a word from a bounded set.
#[tokio::test]
async fn test_a_failed_dial_renders_without_the_transports_debug_output() {
    let identity = identity_for(LOOPBACK);
    let free = {
        let listener = tokio::net::TcpListener::bind((LOOPBACK, 0)).await.unwrap();
        listener.local_addr().unwrap()
    };
    let refused = dial(free, &identity).await.expect_err("nobody listens");
    let rendered = refused.english();
    assert_eq!(
        rendered,
        format!(
            "could not connect to {} with the pinned certificate: refused",
            url(free)
        )
    );
    for debug in ["tonic", "ConnectError", "Os {", "Custom", "kind:", "code:"] {
        assert!(!rendered.contains(debug), "{debug}: {rendered}");
    }
}

#[tokio::test]
async fn test_a_server_that_never_answers_the_handshake_is_given_up_on_at_the_connect_timeout() {
    // Accepts the connection and says nothing: the dial ends at the timeout
    // given, not when the server does (never).
    let silent = tokio::net::TcpListener::bind((LOOPBACK, 0)).await.unwrap();
    let addr = silent.local_addr().unwrap();
    let identity = identity_for(LOOPBACK);
    let started = std::time::Instant::now();
    let refused = tokio::time::timeout(
        BOUND,
        pinned_channel(
            &url(addr),
            identity.public(),
            SHORT_CONNECT,
            Keepalive::default(),
        ),
    )
    .await
    .expect("the dial ends at its own timeout, not the test's bound")
    .expect_err("a handshake nobody answers");
    assert!(
        matches!(
            refused,
            DialError::Connect {
                kind: ConnectKind::Unfinished,
                ..
            }
        ),
        "{refused:?}"
    );
    assert!(started.elapsed() >= SHORT_CONNECT, "not before the timeout");
    drop(silent);
}

#[tokio::test]
async fn test_a_certificate_that_is_no_certificate_cannot_be_a_root() {
    // A DER SEQUENCE that is not an X.509 certificate passes PublicCert's
    // own check and is refused as a root.
    let not_x509 = PublicCert::from_der(vec![0x30, 0x00]).unwrap();
    let identity = identity_for(LOOPBACK);
    let served = serve(&identity, LOOPBACK).await;
    let refused = tokio::time::timeout(
        BOUND,
        pinned_channel(
            &url(served.addr),
            &not_x509,
            Duration::from_secs(10),
            Keepalive::default(),
        ),
    )
    .await
    .expect("ends")
    .expect_err("not a root");
    assert!(
        matches!(refused, DialError::Tls { .. } | DialError::Connect { .. }),
        "{refused:?}"
    );
}

#[test]
fn test_the_interceptor_presents_the_token_as_a_bearer_authorization() {
    let mut interceptor = BearerInterceptor::new(&token());
    let request = interceptor.call(tonic::Request::new(())).unwrap();
    assert_eq!(
        request
            .metadata()
            .get("authorization")
            .unwrap()
            .to_str()
            .unwrap(),
        token().to_authorization().to_string()
    );
}

#[test]
fn test_the_interceptor_replaces_an_authorization_the_request_carries() {
    let mut interceptor = BearerInterceptor::new(&token());
    let mut request = tonic::Request::new(());
    request
        .metadata_mut()
        .insert("authorization", "Bearer something-else".parse().unwrap());
    let request = interceptor.call(request).unwrap();
    let values: Vec<_> = request.metadata().get_all("authorization").iter().collect();
    assert_eq!(values.len(), 1, "one authorization, not two");
    assert_eq!(
        values[0].to_str().unwrap(),
        token().to_authorization().as_str()
    );
}

#[test]
fn test_the_bearer_header_is_sensitive_so_no_layer_shows_it() {
    let mut interceptor = BearerInterceptor::new(&token());
    let request = interceptor.call(tonic::Request::new(())).unwrap();
    assert!(request
        .metadata()
        .get("authorization")
        .unwrap()
        .is_sensitive());
}

#[test]
fn test_the_interceptors_debug_shows_none_of_the_token() {
    let shown = format!("{:?}", BearerInterceptor::new(&token()));
    assert!(!shown.contains("5a5a"), "{shown}");
    assert!(!shown.contains("Bearer "), "{shown}");
    assert!(shown.contains("redacted"), "{shown}");
}

#[tokio::test]
async fn test_the_bearer_reaches_the_server_in_the_authorization_header() {
    let identity = identity_for(LOOPBACK);
    let mut served = serve(&identity, LOOPBACK).await;
    let channel = dial(served.addr, &identity).await.unwrap();
    check(channel, BearerInterceptor::new(&token()))
        .await
        .unwrap();
    assert_eq!(
        served.calls.recv().await,
        Some(Some(token().to_authorization().to_string()))
    );
}

#[tokio::test]
async fn test_a_channel_without_the_interceptor_presents_no_bearer() {
    let identity = identity_for(LOOPBACK);
    let mut served = serve(&identity, LOOPBACK).await;
    let channel = dial(served.addr, &identity).await.unwrap();
    HealthClient::new(channel)
        .check(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .unwrap();
    assert_eq!(served.calls.recv().await, Some(None));
}

/// An error whose cause is another, as the transport's are.
#[derive(Debug)]
struct Wrapping(Box<dyn std::error::Error + 'static>);

impl std::fmt::Display for Wrapping {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("wrapping")
    }
}

impl std::error::Error for Wrapping {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.0)
    }
}

#[test]
fn test_the_kind_is_read_from_the_operating_systems_error_in_the_chain_of_causes() {
    use std::io::{Error, ErrorKind};
    let cases = [
        (ErrorKind::ConnectionRefused, ConnectKind::Refused),
        (ErrorKind::ConnectionReset, ConnectKind::Closed),
        (ErrorKind::ConnectionAborted, ConnectKind::Closed),
        (ErrorKind::BrokenPipe, ConnectKind::Closed),
        (ErrorKind::UnexpectedEof, ConnectKind::Closed),
        (ErrorKind::TimedOut, ConnectKind::TimedOut),
        (ErrorKind::InvalidData, ConnectKind::Rejected),
        (ErrorKind::InvalidInput, ConnectKind::Rejected),
        (ErrorKind::PermissionDenied, ConnectKind::Unfinished),
    ];
    for (io, expected) in cases {
        let chain = Wrapping(Box::new(Wrapping(Box::new(Error::from(io)))));
        assert_eq!(super::connect_kind(&chain), expected, "{io:?}");
    }
    let no_io = Wrapping(Box::new(std::fmt::Error));
    assert_eq!(super::connect_kind(&no_io), ConnectKind::Unfinished);
}

/// A TCP proxy to `target` that can be paused: paused, it forwards nothing more
/// in either direction and closes nothing, as a peer that was frozen or a bridge
/// that dropped its traffic silently does.
struct Proxy {
    addr: SocketAddr,
    pause: tokio::sync::watch::Sender<bool>,
}

async fn proxy_to(target: SocketAddr) -> Proxy {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Resolves once the proxy is paused.
    async fn pause_requested(paused: &mut tokio::sync::watch::Receiver<bool>) {
        loop {
            let is_paused = *paused.borrow();
            if is_paused {
                return;
            }
            if paused.changed().await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    }

    async fn forward(
        mut from: tokio::net::tcp::OwnedReadHalf,
        mut to: tokio::net::tcp::OwnedWriteHalf,
        mut paused: tokio::sync::watch::Receiver<bool>,
    ) {
        let mut buffer = [0u8; 8192];
        loop {
            let read = tokio::select! {
                read = from.read(&mut buffer) => read,
                () = pause_requested(&mut paused) => {
                    // Held open and silent, for the test's life.
                    std::future::pending::<()>().await;
                    return;
                }
            };
            match read {
                Ok(0) | Err(_) => return,
                Ok(read) => {
                    if to.write_all(&buffer[..read]).await.is_err() {
                        return;
                    }
                }
            }
        }
    }

    let listener = tokio::net::TcpListener::bind((LOOPBACK, 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (pause, paused) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            let Ok(server) = tokio::net::TcpStream::connect(target).await else {
                continue;
            };
            let (client_read, client_write) = client.into_split();
            let (server_read, server_write) = server.into_split();
            tokio::spawn(forward(client_read, server_write, paused.clone()));
            tokio::spawn(forward(server_read, client_write, paused.clone()));
        }
    });
    Proxy { addr, pause }
}

/// A server that stops answering without closing is found by the channel: a
/// stream open on it ends (an error or its end) within the keepalive's bound
/// instead of waiting for a peer that is not there. The paused server is a real
/// one behind a proxy that holds its traffic and closes nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_server_that_stops_answering_ends_the_streams_open_on_it() {
    let identity = identity_for(LOOPBACK);
    let served = serve(&identity, LOOPBACK).await;
    let proxy = proxy_to(served.addr).await;
    let keepalive = Keepalive::new(Duration::from_millis(100), Duration::from_millis(100));
    let channel = tokio::time::timeout(
        BOUND,
        pinned_channel(
            &url(proxy.addr),
            identity.public(),
            Duration::from_secs(10),
            keepalive,
        ),
    )
    .await
    .expect("the dial ends")
    .expect("the pinned certificate is trusted");
    let mut watching = HealthClient::with_interceptor(channel, BearerInterceptor::new(&token()))
        .watch(HealthCheckRequest {
            service: String::new(),
        })
        .await
        .expect("a stream is opened")
        .into_inner();
    watching
        .message()
        .await
        .expect("the first status")
        .expect("a status");
    proxy.pause.send(true).unwrap();
    let ended = tokio::time::timeout(BOUND, watching.message())
        .await
        .expect("the stream ends instead of waiting on a server that went silent");
    assert!(
        !matches!(ended, Ok(Some(_))),
        "no more statuses came: {ended:?}"
    );
}
