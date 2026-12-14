//! What the server's tests serve and call with: services of their own that
//! answer, hold or never answer a call and count their copies; a world of a
//! minted identity, a bearer and a running server; and a raw call over the
//! pinned channel, which shows a response's status and nothing a generated
//! client would hide.

use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use bearer_token::Token;
use http_body_util::BodyExt;
use local_record::{Keepalive, TlsIdentity};
use local_tls::{mint, CertNames};
use tokio::sync::{mpsc, Notify};
use tonic::body::Body;
use tonic::codegen::http::{Request, Response};
use tonic::codegen::{BoxFuture, Context, Poll, Service};
use tonic::transport::Channel;
use tower::ServiceExt;

use crate::{DigestVerifier, Limits, LocalServer};

pub const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The most a test waits for what must happen, never a pause: a failing run
/// ends in this, a passing one far sooner.
pub const BOUND: Duration = Duration::from_secs(30);

/// What the services of a test share: where a call that arrives says so, and
/// what lets a held call go. A call in its handler holds a copy of this, so
/// its count says how many copies of the services are alive.
pub struct Shared {
    pub arrived: mpsc::UnboundedSender<String>,
    pub release: Notify,
}

/// How long `Stream` waits between its headers and its trailers, and so how
/// long a streaming call outlives the headers it answered at once.
pub const STREAM_GAP: Duration = Duration::from_millis(900);

/// A service named `$service` with four methods: `Echo` answers at once,
/// `Hold` says it arrived and answers once released, `Hang` says it arrived
/// and never answers, `Stream` answers its headers at once and its trailers
/// [`STREAM_GAP`] later. Any other method is UNIMPLEMENTED.
macro_rules! probe {
    ($name:ident, $service:literal) => {
        #[derive(Clone)]
        pub struct $name {
            pub shared: Arc<Shared>,
        }

        impl tonic::server::NamedService for $name {
            const NAME: &'static str = $service;
        }

        impl Service<Request<Body>> for $name {
            type Response = Response<Body>;
            type Error = Infallible;
            type Future = BoxFuture<Response<Body>, Infallible>;

            fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
                Poll::Ready(Ok(()))
            }

            fn call(&mut self, request: Request<Body>) -> Self::Future {
                let shared = Arc::clone(&self.shared);
                let path = request.uri().path().to_string();
                Box::pin(answer(shared, path))
            }
        }
    };
}

probe!(Probe, "probe.Probe");
probe!(Other, "other.Other");

async fn answer(shared: Arc<Shared>, path: String) -> Result<Response<Body>, Infallible> {
    let ok = || Ok(tonic::Status::ok("").into_http::<Body>());
    match path.rsplit('/').next() {
        Some("Echo") => ok(),
        Some("Hold") => {
            let _ = shared.arrived.send(path);
            shared.release.notified().await;
            ok()
        }
        Some("Hang") => {
            let _ = shared.arrived.send(path);
            std::future::pending::<()>().await;
            ok()
        }
        Some("Stream") => Ok(slow_stream()),
        _ => Ok(tonic::Status::unimplemented("").into_http::<Body>()),
    }
}

/// An OK response whose headers go at once and whose trailers, which end
/// the call, come [`STREAM_GAP`] later.
fn slow_stream() -> Response<Body> {
    use tonic::codegen::Bytes;

    let trailers = async {
        tokio::time::sleep(STREAM_GAP).await;
        let mut trailers = tonic::codegen::http::HeaderMap::new();
        trailers.insert("grpc-status", "0".parse().unwrap());
        Some(Ok::<_, Infallible>(trailers))
    };
    let body =
        http_body_util::Full::new(Bytes::from_static(&[0, 0, 0, 0, 0])).with_trailers(trailers);
    let mut response = Response::new(Body::new(body));
    response
        .headers_mut()
        .insert("content-type", "application/grpc".parse().unwrap());
    response
}

/// A minted identity, a bearer, and a server of `Probe` and `Other` serving
/// with them at a loopback port the system gave.
pub struct World {
    pub server: Option<LocalServer>,
    pub identity: TlsIdentity,
    pub token: Token,
    pub shared: Arc<Shared>,
    pub arrivals: mpsc::UnboundedReceiver<String>,
}

pub fn token() -> Token {
    Token::from_bytes([0x5a; 32])
}

pub fn identity() -> TlsIdentity {
    mint(
        &CertNames::dialing(LOOPBACK),
        std::time::SystemTime::now(),
        Duration::from_secs(3_600),
    )
    .expect("a certificate")
}

pub async fn serve_with(limits: Limits) -> World {
    let identity = identity();
    let (arrived, arrivals) = mpsc::unbounded_channel();
    let shared = Arc::new(Shared {
        arrived,
        release: Notify::new(),
    });
    let server = LocalServer::builder(
        SocketAddr::new(LOOPBACK, 0),
        identity.clone(),
        DigestVerifier::new(token().digest()),
    )
    .limits(limits)
    .add_service(Probe {
        shared: Arc::clone(&shared),
    })
    .add_service(Other {
        shared: Arc::clone(&shared),
    })
    .serve()
    .await
    .expect("the server starts");
    World {
        server: Some(server),
        identity,
        token: token(),
        shared,
        arrivals,
    }
}

pub async fn serve() -> World {
    serve_with(Limits::default()).await
}

impl World {
    pub fn addr(&self) -> SocketAddr {
        self.server.as_ref().expect("serving").local_addr()
    }

    pub fn url(&self) -> String {
        format!("https://{}", self.addr())
    }

    /// A channel pinning this world's certificate.
    pub async fn channel(&self) -> Channel {
        self.pinning(&self.identity)
            .await
            .expect("the pinned certificate is trusted")
    }

    /// A channel pinning `identity`: it connects only if that is the
    /// certificate the server presents.
    pub async fn pinning(&self, identity: &TlsIdentity) -> Result<Channel, local_dial::DialError> {
        tokio::time::timeout(
            BOUND,
            local_dial::pinned_channel(
                &self.url(),
                identity.public(),
                Duration::from_secs(10),
                Keepalive::default(),
            ),
        )
        .await
        .expect("the dial ends")
    }

    pub fn bearer(&self) -> String {
        self.token.to_authorization().to_string()
    }
}

/// What a raw call came back with: its gRPC status as the trailers-only
/// response states it, and the message and body it carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: Option<String>,
    pub message: Option<String>,
    pub body: Vec<u8>,
}

/// A call to `path` presenting `authorization` as given (none when `None`).
pub async fn call(
    channel: &Channel,
    path: &str,
    authorization: Option<&str>,
) -> Result<Reply, String> {
    let mut request = Request::post(path)
        .header("content-type", "application/grpc")
        .header("te", "trailers")
        .body(Body::empty())
        .unwrap();
    if let Some(value) = authorization {
        request
            .headers_mut()
            .insert("authorization", value.parse().unwrap());
    }
    let response = channel
        .clone()
        .oneshot(request)
        .await
        .map_err(|e| e.to_string())?;
    let (parts, body) = response.into_parts();
    let text = |name: &str| {
        parts
            .headers
            .get(name)
            .map(|v| v.to_str().unwrap().to_string())
    };
    let body = body
        .collect()
        .await
        .map_err(|e| e.to_string())?
        .to_bytes()
        .to_vec();
    Ok(Reply {
        status: text("grpc-status"),
        message: text("grpc-message"),
        body,
    })
}

/// Nobody presenting `identity` answers at `addr` (judged by the certificate,
/// never by the port staying free: a port freed in one process can be given
/// at once to another test's server, which a plain connect would take for this
/// one, so a test that asserts this serves with a certificate of its own).
pub async fn nobody_answers(addr: SocketAddr, identity: &TlsIdentity) {
    let dial = tokio::time::timeout(
        BOUND,
        local_dial::pinned_channel(
            &format!("https://{addr}"),
            identity.public(),
            Duration::from_secs(10),
            Keepalive::default(),
        ),
    )
    .await
    .expect("the dial ends");
    assert!(dial.is_err(), "somebody answers at {addr}");
}

/// Wait until `addr` accepts no connection: the listener is closed. (A
/// connection made on the way is dropped at once.)
pub async fn until_refused(addr: SocketAddr) {
    // Each connect is an await on the socket, which gives the runtime its turn.
    tokio::time::timeout(BOUND, async {
        while tokio::net::TcpStream::connect(addr).await.is_ok() {}
    })
    .await
    .expect("the listener closes");
}
