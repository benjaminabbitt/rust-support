//! A local transport's server: tonic services over TLS on one loopback
//! address, for the other processes of the same machine.
//!
//! - **Loopback only.** An unspecified address (`0.0.0.0`, `[::]`) and any
//!   address that is not loopback are refused before anything is bound
//!   ([`require_loopback`]); a server listens on the one address it is
//!   given, port 0 asking the system for a free port ([`LocalServer::local_addr`]).
//! - **TLS only.** The server's own certificate ([`TlsIdentity`]) is
//!   presented and a client pins it as its sole trust root; there is no mutual
//!   TLS and no plaintext: a client that does not speak TLS gets no answer.
//! - **One gate, in front of everything but the health probe; the
//!   application judges the bearer.** Every request to every service (a path
//!   no service answers included) passes the [`BearerLayer`] first. The layer
//!   reads the header; the [`BearerVerifier`] the application supplies decides
//!   whether the bearer is valid, and may put an identity into the request's
//!   extensions for the services. A refusal is a bare
//!   UNAUTHENTICATED that says nothing of why. Services check no credential
//!   of their own. The one exception is the standard `grpc.health.v1.Health`
//!   service (`Check` and `Watch`): the liveness probe of every listener of
//!   the family is answered to a caller with no token.
//! - **Services of any type.** [`ServerBuilder::add_service`] takes any
//!   generated tonic service; the standard `grpc.health.v1` service is always
//!   beside them (open, as above), SERVING once bound ([`LocalServer::health`] sets the status
//!   of each service).
//! - **Limits** ([`Limits`]): a request timeout, a cap on the streams of one
//!   connection, a TLS handshake timeout and HTTP/2 PING keepalive
//!   ([`local_record::Keepalive`]: a peer that stops answering without closing
//!   is found within thirty to sixty seconds and its connection closed, so
//!   the streams it held end). Handshakes run concurrently, so a
//!   peer that never handshakes delays no other. [`LocalServer::limits`]
//!   reports the limits a running server serves with. The request timeout
//!   bounds a unary call whole, but a streaming call only until its response
//!   headers: a stream that has answered its headers is not cut at the
//!   timeout, however long it then runs.
//! - **Stopping.** [`LocalServer::stop_within`] stops accepting at once, gives
//!   the calls open `grace` to finish, then ends every connection still open
//!   (a call still in its handler is cut), and returns only once the copies of
//!   the services the tower stack holds are released (each clone of a service
//!   and each call in flight). What a handler hands on is not counted: an
//!   `Arc` of state moved into a future the handler spawned may outlive the
//!   return, so a program that closes its store on the return must also end
//!   the futures its handlers spawn.
//!
//! The server spawns its work on the runtime that awaits
//! [`ServerBuilder::serve`], and needs a multi-thread runtime (or its own) if a
//! service blocks.

mod cut;
mod error;
mod gate;
mod limits;
mod loopback;
mod track;
mod verifier;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{oneshot, watch};
use tokio_stream::StreamExt;
use tonic::body::Body;
use tonic::codegen::http::{Request, Response};
use tonic::codegen::Service;
use tonic::server::NamedService;
use tonic::service::RoutesBuilder;
use tonic::transport::{Identity, Server, ServerTlsConfig};

use crate::cut::{Cuttable, Switch};
use crate::track::{Live, TrackLayer};

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{ServeError, DOCS, EN_US};
pub use gate::{BearerLayer, BearerService};
pub use limits::{
    Limits, MAX_CONCURRENT_STREAMS, REQUEST_TIMEOUT, STOP_GRACE, TLS_HANDSHAKE_TIMEOUT,
};
pub use local_record::TlsIdentity;
pub use loopback::require_loopback;
pub use tonic_health::server::HealthReporter;
pub use tonic_health::ServingStatus;
pub use verifier::{BearerVerifier, DigestVerifier, Judging, Verdict};

/// What a server is made of before it serves.
pub struct ServerBuilder {
    addr: SocketAddr,
    identity: TlsIdentity,
    bearer: Arc<dyn BearerVerifier>,
    limits: Limits,
    routes: RoutesBuilder,
}

impl ServerBuilder {
    /// Serve with these limits instead of the default ([`Limits::default`]).
    pub fn limits(mut self, limits: Limits) -> ServerBuilder {
        self.limits = limits;
        self
    }

    /// Serve `service` too, under its own name. Any generated tonic service
    /// serves; one named like a service already added (or like
    /// `grpc.health.v1.Health`) is a mistake of the caller's, and the one
    /// added last answers.
    pub fn add_service<S>(mut self, service: S) -> ServerBuilder
    where
        S: Service<Request<Body>, Response = Response<Body>, Error = std::convert::Infallible>
            + NamedService
            + Clone
            + Send
            + Sync
            + 'static,
        S::Future: Send + 'static,
    {
        self.routes.add_service(service);
        self
    }

    /// Bind, and serve: the socket is bound and a client that connects finds
    /// the server when this returns. [`ServeError::NotLoopback`] for an
    /// address that is not loopback, [`ServeError::Tls`] for an identity
    /// that is not usable, [`ServeError::Bind`] for an address that cannot be
    /// bound; none of them leaves anything listening.
    pub async fn serve(mut self) -> Result<LocalServer, ServeError> {
        require_loopback(self.addr)?;
        let tls = ServerTlsConfig::new()
            .identity(Identity::from_pem(
                self.identity.cert_pem(),
                self.identity.key_pem(),
            ))
            .timeout(self.limits.tls_handshake_timeout);
        let live = Arc::new(Live::default());
        let mut server = Server::builder()
            .tls_config(tls)
            .map_err(|_| ServeError::Tls)?
            .timeout(self.limits.request_timeout)
            .max_concurrent_streams(self.limits.max_concurrent_streams.get())
            .http2_keepalive_interval(Some(self.limits.keepalive.interval))
            .http2_keepalive_timeout(Some(self.limits.keepalive.timeout))
            .layer(TrackLayer(Arc::clone(&live)))
            .layer(BearerLayer::new(self.bearer));
        let bind = |e: std::io::Error| ServeError::Bind {
            addr: self.addr.to_string(),
            ext_err_txt: e.to_string(),
        };
        let listener = tokio::net::TcpListener::bind(self.addr)
            .await
            .map_err(bind)?;
        let addr = listener.local_addr().map_err(bind)?;
        let (health, health_service) = tonic_health::server::health_reporter();
        health.set_service_status("", ServingStatus::Serving).await;
        self.routes.add_service(health_service);

        let (switch, flipped) = watch::channel(false);
        let incoming = tokio_stream::wrappers::TcpListenerStream::new(listener)
            .map(move |io| io.map(|io| Cuttable::new(io, flipped.clone())));
        let (stop, stopping) = oneshot::channel::<()>();
        let (ended_tx, ended) = oneshot::channel();
        let router = server.add_routes(self.routes.routes());
        tokio::spawn(async move {
            let result = router
                .serve_with_incoming_shutdown(incoming, async {
                    // Told to stop, or the server dropped: both end the serving.
                    let _ = stopping.await;
                })
                .await;
            let _ = ended_tx.send(result.map_err(|e| format!("{e:?}")));
        });
        Ok(LocalServer {
            addr,
            health,
            stop: Some(stop),
            switch,
            ended,
            live,
            limits: self.limits,
        })
    }
}

/// A server that is serving: its socket is bound. Dropping it stops it at
/// once, calls and all; [`LocalServer::stop`] stops it gracefully.
pub struct LocalServer {
    addr: SocketAddr,
    health: HealthReporter,
    stop: Option<oneshot::Sender<()>>,
    /// Dropped with the server, which cuts every connection: a closed switch
    /// is a cut one ([`cut`]), and nobody is left to hold them.
    switch: Switch,
    ended: oneshot::Receiver<Result<(), String>>,
    live: Arc<Live>,
    /// The limits the server was configured with in `serve`, the one value it
    /// runs on.
    limits: Limits,
}

impl LocalServer {
    /// A server for the services added, at `addr`, with `identity`, admitting
    /// the requests `verifier` admits. [`DigestVerifier`] is the single-bearer
    /// judgement.
    pub fn builder(
        addr: SocketAddr,
        identity: TlsIdentity,
        verifier: impl BearerVerifier,
    ) -> ServerBuilder {
        ServerBuilder {
            addr,
            identity,
            bearer: Arc::new(verifier),
            limits: Limits::default(),
            routes: RoutesBuilder::default(),
        }
    }

    /// The address the server is bound to: the one asked for, the port the
    /// system gave when it was 0.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// The limits the server runs with: those given to
    /// [`ServerBuilder::limits`], else [`Limits::default`]. For a consumer to
    /// test that the limits it asked for took effect.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// The handle on the `grpc.health.v1` service, to say whether each
    /// service is really working. The server as a whole (the empty service
    /// name) is SERVING once bound.
    pub fn health(&self) -> HealthReporter {
        self.health.clone()
    }

    /// [`LocalServer::stop_within`] [`STOP_GRACE`].
    pub async fn stop(self) -> Result<(), ServeError> {
        self.stop_within(STOP_GRACE).await
    }

    /// Stop serving: no new connection is accepted from this moment, the calls
    /// open get `grace` to finish, then every connection still open is ended.
    /// Returns only once the copies of the services the tower stack holds are
    /// released: each clone of a service and each call in flight, counted by
    /// the server itself. State a handler hands to a future it spawned (an `Arc`
    /// moved into it) is not counted and may outlive this: that future is the
    /// program's to end. A client that
    /// holds a connection open, idle or in a call that never answers, never
    /// holds this past `grace` and the moment the cut connections take to end.
    pub async fn stop_within(mut self, grace: Duration) -> Result<(), ServeError> {
        let addr = self.addr.to_string();
        let stopped = |ext_err_txt: String| ServeError::Stop {
            addr: addr.clone(),
            ext_err_txt,
        };
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let ended = match tokio::time::timeout(grace, &mut self.ended).await {
            Ok(ended) => ended,
            Err(_) => {
                let _ = self.switch.send(true);
                (&mut self.ended).await
            }
        };
        // The serving ended; the tower stack's copies of the services, which
        // outlive it a moment, end.
        self.live.until_none().await;
        ended
            .map_err(|_| stopped("the server ended without saying how".to_string()))?
            .map_err(stopped)
    }
}

#[cfg(test)]
#[path = "probe.test.rs"]
mod probe;

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
