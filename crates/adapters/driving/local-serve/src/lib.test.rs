//! The server over the wire: a pinned client, a real TLS handshake, a
//! bearer, each against a server of the tests' own services. The gate's
//! decisions in isolation, the address policy and the limits' values are
//! their own modules' tests.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use local_dial::BearerInterceptor;
use local_tls::{mint, CertNames};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tonic::transport::{ClientTlsConfig, Endpoint};
use tonic_health::pb::health_check_response::ServingStatus as Wire;
use tonic_health::pb::health_client::HealthClient;
use tonic_health::pb::HealthCheckRequest;

use crate::probe::{
    call, identity, nobody_answers, serve, serve_with, token, until_refused, World, BOUND,
    LOOPBACK, STREAM_GAP,
};
use http_body_util::BodyExt;
use local_record::{Keepalive, PublicCert, TlsIdentity};

use crate::{DigestVerifier, Limits, LocalServer, ServeError, ServingStatus};

presentation::english_for!(&[crate::EN_US.1]);

fn health_client(
    world: &World,
    channel: tonic::transport::Channel,
) -> HealthClient<
    tonic::service::interceptor::InterceptedService<tonic::transport::Channel, BearerInterceptor>,
> {
    HealthClient::with_interceptor(channel, BearerInterceptor::new(&world.token))
}

fn check(service: &str) -> HealthCheckRequest {
    HealthCheckRequest {
        service: service.to_string(),
    }
}

// --- the bearer, over the wire ---

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_the_right_bearer_is_served_over_tls() {
    let world = serve().await;
    let channel = world.channel().await;
    let reply = call(&channel, "/probe.Probe/Echo", Some(&world.bearer()))
        .await
        .unwrap();
    assert_eq!(reply.status.as_deref(), Some("0"), "{reply:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_wrong_missing_or_malformed_bearer_gets_a_bare_unauthenticated() {
    let mut world = serve().await;
    let channel = world.channel().await;
    let good = world.token.to_text().to_string();
    let other = bearer_token::Token::from_bytes([0x5b; 32])
        .to_authorization()
        .to_string();
    let cases: Vec<(&str, Option<String>)> = vec![
        ("missing", None),
        ("wrong", Some(other)),
        ("another scheme", Some(format!("Basic {good}"))),
        ("a token alone", Some(good.clone())),
        ("malformed", Some("Bearer nope".to_string())),
        ("empty", Some(String::new())),
    ];
    for (what, authorization) in cases {
        let reply = call(&channel, "/probe.Probe/Echo", authorization.as_deref())
            .await
            .unwrap();
        assert_eq!(
            reply,
            crate::probe::Reply {
                status: Some("16".to_string()),
                message: None,
                body: Vec::new()
            },
            "{what}"
        );
    }
    assert!(
        world.arrivals.try_recv().is_err(),
        "no refused call reached a service"
    );
}

// The standard liveness probe is open: a client that has no token (a probe
// of whether anything serves) is told SERVING once the server is bound, and
// told it by every service name the reporter holds. Every other call is still
// refused (see the gate's tests, and the wrong-bearer test above).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_health_probe_without_a_token_is_serving_once_bound() {
    let world = serve().await;
    let channel = world.channel().await;
    let bare = HealthClient::new(channel.clone())
        .check(check(""))
        .await
        .expect("a bare health probe is answered")
        .into_inner();
    assert_eq!(bare.status(), Wire::Serving);
    let served = health_client(&world, channel)
        .check(check(""))
        .await
        .expect("health with the bearer")
        .into_inner();
    assert_eq!(served.status(), Wire::Serving);
}

// What a bare health probe sees is what the reporter says: the status of a
// named service follows the handle, and an unknown service is NOT_FOUND.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_bare_health_probe_sees_the_status_the_handle_set() {
    let world = serve().await;
    let channel = world.channel().await;
    let reporter = world.server.as_ref().unwrap().health();
    reporter
        .set_service_status("probe.Probe", ServingStatus::NotServing)
        .await;
    let mut bare = HealthClient::new(channel);
    assert_eq!(
        bare.check(check("probe.Probe"))
            .await
            .unwrap()
            .into_inner()
            .status(),
        Wire::NotServing
    );
    assert_eq!(
        bare.check(check("no.Such"))
            .await
            .expect_err("unknown")
            .code(),
        tonic::Code::NotFound
    );
}

// Only the health probe is open: a call to any other method, with no token, is
// still the bare UNAUTHENTICATED, health being bound or not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_another_call_without_a_token_is_still_unauthenticated_beside_the_open_probe() {
    let world = serve().await;
    let channel = world.channel().await;
    let bare_health = HealthClient::new(channel.clone()).check(check("")).await;
    assert!(bare_health.is_ok());
    let reply = call(&channel, "/probe.Probe/Echo", None).await.unwrap();
    assert_eq!(reply.status.as_deref(), Some("16"), "{reply:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_the_health_handle_sets_the_status_of_a_service() {
    let world = serve().await;
    let channel = world.channel().await;
    let mut client = health_client(&world, channel);
    let reporter = world.server.as_ref().unwrap().health();
    for (status, wire) in [
        (ServingStatus::NotServing, Wire::NotServing),
        (ServingStatus::Serving, Wire::Serving),
    ] {
        reporter
            .clone()
            .set_service_status("probe.Probe", status)
            .await;
        let reported = client
            .check(check("probe.Probe"))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(reported.status(), wire);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_path_no_service_answers_is_unauthenticated_without_the_bearer_and_unimplemented_with_it(
) {
    let world = serve().await;
    let channel = world.channel().await;
    let without = call(&channel, "/no.Such/Method", None).await.unwrap();
    assert_eq!(without.status.as_deref(), Some("16"), "{without:?}");
    let with = call(&channel, "/no.Such/Method", Some(&world.bearer()))
        .await
        .unwrap();
    assert_eq!(with.status.as_deref(), Some("12"), "{with:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_services_of_any_type_are_served_beside_each_other_and_health() {
    let world = serve().await;
    let channel = world.channel().await;
    for path in ["/probe.Probe/Echo", "/other.Other/Echo"] {
        let reply = call(&channel, path, Some(&world.bearer())).await.unwrap();
        assert_eq!(reply.status.as_deref(), Some("0"), "{path}");
    }
    assert!(health_client(&world, channel)
        .check(check(""))
        .await
        .is_ok());
}

// --- the certificate, over the wire ---

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_client_that_pins_another_certificate_refuses_the_server() {
    let world = serve().await;
    assert!(world.pinning(&world.identity).await.is_ok());
    assert!(world.pinning(&identity()).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_client_that_pins_no_certificate_cannot_connect() {
    let world = serve().await;
    // TLS on, no certificate of its own to trust, no roots of any kind.
    let unpinned = Endpoint::from_shared(world.url())
        .unwrap()
        .tls_config(ClientTlsConfig::new().domain_name("127.0.0.1"))
        .unwrap()
        .connect()
        .await;
    assert!(unpinned.is_err(), "a client with no pin connected");
    assert!(world.pinning(&world.identity).await.is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_an_expired_certificate_is_refused_by_a_client_that_pins_it() {
    let ten_years_ago = UNIX_EPOCH + Duration::from_secs(1_577_836_800);
    let expired = mint(
        &CertNames::dialing(LOOPBACK),
        ten_years_ago,
        Duration::from_secs(86_400),
    )
    .unwrap();
    let server = LocalServer::builder(
        SocketAddr::new(LOOPBACK, 0),
        expired.clone(),
        DigestVerifier::new(token().digest()),
    )
    .serve()
    .await
    .expect("a server may present what it likes: the client decides");
    let dial = local_dial::pinned_channel(
        &format!("https://{}", server.local_addr()),
        expired.public(),
        Duration::from_secs(10),
        Keepalive::default(),
    )
    .await;
    assert!(dial.is_err(), "an expired certificate was trusted");
    server.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_plaintext_client_gets_no_answer_and_reaches_no_service() {
    let mut world = serve().await;
    let plain = Endpoint::from_shared(format!("http://{}", world.addr())).unwrap();
    let outcome = match plain.connect().await {
        Ok(channel) => call(&channel, "/probe.Probe/Echo", Some(&world.bearer()))
            .await
            .map(|_| ()),
        Err(e) => Err(e.to_string()),
    };
    assert!(outcome.is_err(), "{outcome:?}");
    assert!(
        world.arrivals.try_recv().is_err(),
        "nothing reached a service"
    );
    // The TLS control, on the same server, is served.
    let channel = world.channel().await;
    let reply = call(&channel, "/probe.Probe/Echo", Some(&world.bearer()))
        .await
        .unwrap();
    assert_eq!(reply.status.as_deref(), Some("0"));
}

// --- the address ---

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_only_a_loopback_address_is_served_and_nothing_else_is_bound() {
    let identity = identity();
    for text in [
        "0.0.0.0:0",
        "[::]:0",
        "192.0.2.1:0",
        "10.0.0.1:0",
        "[2001:db8::1]:0",
    ] {
        let addr: SocketAddr = text.parse().unwrap();
        let refused = LocalServer::builder(
            addr,
            identity.clone(),
            DigestVerifier::new(token().digest()),
        )
        .serve()
        .await
        .err()
        .expect("refused");
        assert_eq!(
            refused,
            ServeError::NotLoopback {
                addr: text.to_string()
            },
            "{text}"
        );
    }
}

/// The bind is exact: a server asked for 127.0.0.1 accepts TCP there and on no
/// other address of the machine, not another loopback address of the 127/8
/// block and not the IPv6 loopback.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_the_server_accepts_on_the_one_loopback_address_it_binds_and_no_other() {
    let world = serve().await;
    let port = world.addr().port();
    assert_eq!(
        world.addr().ip(),
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        "the address asked for"
    );
    assert_ne!(port, 0, "the port the system gave");
    let reach = |ip: IpAddr| TcpStream::connect((ip, port));
    assert!(
        reach(IpAddr::V4(Ipv4Addr::LOCALHOST)).await.is_ok(),
        "the bound address"
    );
    assert!(
        reach(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)))
            .await
            .is_err(),
        "another loopback address"
    );
    assert!(
        reach(IpAddr::V6(Ipv6Addr::LOCALHOST)).await.is_err(),
        "the IPv6 loopback"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_two_servers_on_port_zero_get_two_ports() {
    let a = serve().await;
    let b = serve().await;
    assert_ne!(a.addr().port(), b.addr().port());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_an_address_that_is_taken_is_a_typed_bind_error() {
    let world = serve().await;
    let taken = world.addr();
    let refused = LocalServer::builder(taken, identity(), DigestVerifier::new(token().digest()))
        .serve()
        .await
        .err()
        .expect("the address is in use");
    assert!(
        matches!(&refused, ServeError::Bind { addr, .. } if *addr == taken.to_string()),
        "{refused:?}"
    );
}

// --- the identity ---

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_an_unusable_identity_is_a_typed_error_and_nothing_listens() {
    let refused = LocalServer::builder(
        SocketAddr::new(LOOPBACK, 0),
        TlsIdentity::new(PublicCert::from_der(vec![0x30, 0x00]).unwrap(), "not a key"),
        DigestVerifier::new(token().digest()),
    )
    .serve()
    .await
    .err()
    .expect("refused");
    assert!(matches!(refused, ServeError::Tls), "{refused:?}");
}

/// What an unusable identity renders as is the catalog's sentence alone: none
/// of tonic's `Debug` output (its error and its private cause's type names)
/// and nothing of the key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_an_unusable_identity_renders_without_the_transports_debug_output() {
    let refused = LocalServer::builder(
        SocketAddr::new(LOOPBACK, 0),
        TlsIdentity::new(PublicCert::from_der(vec![0x30, 0x00]).unwrap(), "not a key"),
        DigestVerifier::new(token().digest()),
    )
    .serve()
    .await
    .err()
    .expect("refused");
    let rendered = refused.english();
    assert_eq!(
        rendered,
        "the server's identity cannot be used: its certificate or its private key was not accepted"
    );
    for debug in ["tonic", "Transport", "ParseError", "Error(", "not a key"] {
        assert!(!rendered.contains(debug), "{debug}: {rendered}");
    }
}

// --- the limits ---

/// A peer that connects and says nothing is dropped at the handshake
/// timeout, before any credential is asked of it, and not before it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_peer_that_never_handshakes_is_dropped_at_the_handshake_timeout() {
    let timeout = Duration::from_millis(300);
    let world = serve_with(Limits {
        tls_handshake_timeout: timeout,
        ..Limits::default()
    })
    .await;
    // The clock starts before the connection is made: the server's starts when
    // it accepts, never earlier than this.
    let started = Instant::now();
    let mut silent = TcpStream::connect(world.addr()).await.unwrap();
    let mut byte = [0u8; 1];
    let ended = tokio::time::timeout(BOUND, silent.read(&mut byte))
        .await
        .expect("the server ends the silent connection in time");
    assert!(matches!(ended, Ok(0) | Err(_)), "{ended:?}");
    assert!(started.elapsed() >= timeout, "dropped before the timeout");
}

/// Handshakes run concurrently: a peer holding its handshake open delays no
/// other client.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_peer_that_never_handshakes_delays_no_other_client() {
    let world = serve_with(Limits {
        tls_handshake_timeout: BOUND,
        ..Limits::default()
    })
    .await;
    let _silent = TcpStream::connect(world.addr()).await.unwrap();
    let channel = world.channel().await;
    let reply = call(&channel, "/probe.Probe/Echo", Some(&world.bearer()))
        .await
        .unwrap();
    assert_eq!(reply.status.as_deref(), Some("0"));
}

/// A call whose handler never answers is cut at the request timeout, not held
/// until the client gives up.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_call_held_in_its_handler_is_cut_at_the_request_timeout() {
    let world = serve_with(Limits {
        request_timeout: Duration::from_millis(300),
        ..Limits::default()
    })
    .await;
    let channel = world.channel().await;
    let started = Instant::now();
    let cut = tokio::time::timeout(
        BOUND,
        call(&channel, "/probe.Probe/Hang", Some(&world.bearer())),
    )
    .await
    .expect("the server cuts the call before the test gives up")
    .expect("a response, not a broken connection");
    assert_eq!(cut.status.as_deref(), Some("1"), "CANCELLED: {cut:?}");
    assert!(started.elapsed() >= Duration::from_millis(300));
}

/// The request timeout bounds a streaming call only until its response
/// headers: a stream whose trailers arrive after the timeout is delivered,
/// and a unary call held as long is cut (above).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_streaming_call_is_timed_until_its_headers_not_over_its_stream() {
    let timeout = Duration::from_millis(300);
    assert!(STREAM_GAP > timeout * 2, "the stream outlives the timeout");
    let world = serve_with(Limits {
        request_timeout: timeout,
        ..Limits::default()
    })
    .await;
    let channel = world.channel().await;
    let request = tonic::codegen::http::Request::post("/probe.Probe/Stream")
        .header("content-type", "application/grpc")
        .header("te", "trailers")
        .header("authorization", world.bearer())
        .body(tonic::body::Body::empty())
        .unwrap();
    let started = Instant::now();
    let response = tokio::time::timeout(BOUND, tower::ServiceExt::oneshot(channel, request))
        .await
        .expect("the headers arrive")
        .expect("a response");
    assert_eq!(response.status(), 200);
    let collected = tokio::time::timeout(BOUND, response.into_body().collect())
        .await
        .expect("the stream ends")
        .expect("the stream is delivered whole");
    assert!(started.elapsed() >= STREAM_GAP, "the trailers came early");
    let trailers = collected.trailers().cloned().expect("trailers");
    assert_eq!(trailers.get("grpc-status").unwrap(), "0", "{trailers:?}");
}

/// A server reports the limits it runs with: the ones the builder was given.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_server_built_with_limits_reports_them() {
    let limits = Limits {
        request_timeout: Duration::from_millis(1234),
        max_concurrent_streams: std::num::NonZeroU32::new(7).unwrap(),
        tls_handshake_timeout: Duration::from_millis(567),
        keepalive: Keepalive::new(Duration::from_millis(321), Duration::from_millis(45)),
    };
    let world = serve_with(limits).await;
    assert_eq!(world.server.as_ref().unwrap().limits(), &limits);
}

/// A server built without limits reports the defaults.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_server_built_without_limits_reports_the_defaults() {
    let server = LocalServer::builder(
        SocketAddr::new(LOOPBACK, 0),
        identity(),
        DigestVerifier::new(token().digest()),
    )
    .serve()
    .await
    .expect("the server starts");
    assert_eq!(server.limits(), &Limits::default());
}

/// The cap on one connection's streams is HTTP/2's own setting, which the
/// server tells every client first of all: read here from a client that speaks
/// TLS and the HTTP/2 preface by hand.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_the_server_advertises_the_stream_limit() {
    use rustls::pki_types::{CertificateDer, ServerName};
    use std::sync::Arc;

    const MAX_CONCURRENT_STREAMS: u16 = 0x3;
    let world = serve_with(Limits {
        max_concurrent_streams: std::num::NonZeroU32::new(7).unwrap(),
        ..Limits::default()
    })
    .await;
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(world.identity.public().der().to_vec()))
        .unwrap();
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec()];
    let tcp = TcpStream::connect(world.addr()).await.unwrap();
    let mut tls = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(ServerName::IpAddress(LOOPBACK.into()), tcp)
        .await
        .expect("the handshake");
    // The client preface, and an empty SETTINGS frame of its own.
    tls.write_all(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n")
        .await
        .unwrap();
    tls.write_all(&[0, 0, 0, 4, 0, 0, 0, 0, 0]).await.unwrap();
    let advertised = tokio::time::timeout(BOUND, async {
        loop {
            let mut head = [0u8; 9];
            tls.read_exact(&mut head).await.unwrap();
            let len = u32::from_be_bytes([0, head[0], head[1], head[2]]) as usize;
            let mut payload = vec![0u8; len];
            tls.read_exact(&mut payload).await.unwrap();
            let (kind, flags) = (head[3], head[4]);
            // A SETTINGS frame that is not an acknowledgement.
            if kind == 4 && flags & 1 == 0 {
                return payload
                    .chunks(6)
                    .find(|e| u16::from_be_bytes([e[0], e[1]]) == MAX_CONCURRENT_STREAMS)
                    .map(|e| u32::from_be_bytes([e[2], e[3], e[4], e[5]]));
            }
        }
    })
    .await
    .expect("the server's settings arrive");
    assert_eq!(advertised, Some(7));
}

/// A client that stops answering without closing is found: a connection that is
/// open and quiet is pinged, and when its PING goes unanswered the server closes
/// it. The client here is a paused one: TLS and the HTTP/2 preface by hand, then
/// it reads and never answers a frame. Without keepalive it would be held for as
/// long as the socket lives.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_peer_that_stops_answering_pings_is_found_and_closed() {
    use rustls::pki_types::{CertificateDer, ServerName};
    use std::sync::Arc;

    const PING: u8 = 6;
    let keepalive = Keepalive::new(Duration::from_millis(100), Duration::from_millis(100));
    let world = serve_with(Limits {
        keepalive,
        ..Limits::default()
    })
    .await;
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from(world.identity.public().der().to_vec()))
        .unwrap();
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec()];
    let tcp = TcpStream::connect(world.addr()).await.unwrap();
    let mut tls = tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(ServerName::IpAddress(LOOPBACK.into()), tcp)
        .await
        .expect("the handshake");
    tls.write_all(b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n")
        .await
        .unwrap();
    tls.write_all(&[0, 0, 0, 4, 0, 0, 0, 0, 0]).await.unwrap();
    // Read what the server sends, answering nothing: not its settings, not its
    // pings. The connection is closed on it, within a bound.
    let mut pings = 0;
    let closed = tokio::time::timeout(BOUND, async {
        loop {
            let mut head = [0u8; 9];
            if tls.read_exact(&mut head).await.is_err() {
                return;
            }
            let len = u32::from_be_bytes([0, head[0], head[1], head[2]]) as usize;
            let mut payload = vec![0u8; len];
            if tls.read_exact(&mut payload).await.is_err() {
                return;
            }
            if head[3] == PING && head[4] & 1 == 0 {
                pings += 1;
            }
        }
    })
    .await;
    assert!(
        closed.is_ok(),
        "the server closed the connection of a peer that answers nothing"
    );
    assert!(pings >= 1, "it pinged the quiet connection first");
}

// --- stopping ---

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_stop_with_nothing_open_is_ok_and_nobody_answers_after() {
    let mut world = serve().await;
    let addr = world.addr();
    world
        .server
        .take()
        .unwrap()
        .stop()
        .await
        .expect("a clean stop");
    nobody_answers(addr, &world.identity).await;
}

/// A call open when the stop begins is waited for: it finishes within the
/// grace and is answered, not cut. The stop is known to have begun once
/// nobody accepts a connection any more; only then is the call let go.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_stop_waits_for_a_call_that_finishes_within_the_grace() {
    let mut world = serve().await;
    let addr = world.addr();
    let channel = world.channel().await;
    let bearer = world.bearer();
    let held =
        tokio::spawn(async move { call(&channel, "/probe.Probe/Hold", Some(&bearer)).await });
    world
        .arrivals
        .recv()
        .await
        .expect("the call is in its handler");
    let stopping = tokio::spawn(world.server.take().unwrap().stop_within(BOUND));
    until_refused(addr).await;
    world.shared.release.notify_one();
    let answered = held.await.unwrap().expect("the call is answered, not cut");
    assert_eq!(answered.status.as_deref(), Some("0"), "{answered:?}");
    stopping
        .await
        .unwrap()
        .expect("the stop ends once the call has");
    assert_eq!(
        Arc::strong_count(&world.shared),
        1,
        "the tower stack's copies of the services are released"
    );
}

/// A call held past the grace is cut, and the stop returns only once every
/// copy of the services, the call's own included, is released. The grace
/// really elapses first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_stop_cuts_a_call_held_past_the_grace_and_releases_every_copy_of_the_services() {
    let grace = Duration::from_millis(300);
    let mut world = serve().await;
    let addr = world.addr();
    let channel = world.channel().await;
    let bearer = world.bearer();
    let held =
        tokio::spawn(async move { call(&channel, "/probe.Probe/Hang", Some(&bearer)).await });
    world
        .arrivals
        .recv()
        .await
        .expect("the call is in its handler");
    let started = Instant::now();
    world
        .server
        .take()
        .unwrap()
        .stop_within(grace)
        .await
        .expect("the held call is cut and the stop ends");
    assert!(started.elapsed() >= grace, "the grace ran out first");
    assert_eq!(
        Arc::strong_count(&world.shared),
        1,
        "once the stop returns, nothing the server served holds the services"
    );
    let cut = held.await.expect("the caller ends");
    assert!(
        !matches!(&cut, Ok(reply) if reply.status.as_deref() == Some("0")),
        "the held call was cut: {cut:?}"
    );
    nobody_answers(addr, &world.identity).await;
}

/// A client that holds a connection open and says nothing does not hold the
/// stop for the grace.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_an_idle_connection_does_not_hold_the_stop_for_the_grace() {
    let grace = Duration::from_secs(20);
    let mut world = serve().await;
    let _idle = world.channel().await;
    let started = Instant::now();
    world
        .server
        .take()
        .unwrap()
        .stop_within(grace)
        .await
        .expect("a clean stop");
    assert!(
        started.elapsed() < grace / 2,
        "held for {:?}",
        started.elapsed()
    );
    assert_eq!(Arc::strong_count(&world.shared), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_server_that_is_dropped_stops_serving() {
    let mut world = serve().await;
    let addr = world.addr();
    drop(world.server.take());
    until_refused(addr).await;
    nobody_answers(addr, &world.identity).await;
}

/// `stop` is `stop_within` the default grace: a call held past it is cut, and
/// the grace really elapses.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_a_stop_gives_open_calls_the_default_grace_and_then_cuts_them() {
    let mut world = serve().await;
    let channel = world.channel().await;
    let bearer = world.bearer();
    let held =
        tokio::spawn(async move { call(&channel, "/probe.Probe/Hang", Some(&bearer)).await });
    world
        .arrivals
        .recv()
        .await
        .expect("the call is in its handler");
    let started = Instant::now();
    world
        .server
        .take()
        .unwrap()
        .stop()
        .await
        .expect("the held call is cut");
    assert!(
        started.elapsed() >= crate::STOP_GRACE,
        "stopped before the grace"
    );
    assert_eq!(Arc::strong_count(&world.shared), 1);
    assert!(!matches!(held.await.unwrap(), Ok(r) if r.status.as_deref() == Some("0")));
}

/// Dropping the server does not wait for anyone: a call still held is cut.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn test_dropping_the_server_cuts_a_call_still_held() {
    let mut world = serve().await;
    let channel = world.channel().await;
    let bearer = world.bearer();
    let held =
        tokio::spawn(async move { call(&channel, "/probe.Probe/Hang", Some(&bearer)).await });
    world
        .arrivals
        .recv()
        .await
        .expect("the call is in its handler");
    drop(world.server.take());
    let ended = tokio::time::timeout(BOUND, held)
        .await
        .expect("the held call is ended by the drop, not by the test giving up")
        .unwrap();
    assert!(!matches!(ended, Ok(r) if r.status.as_deref() == Some("0")));
}
