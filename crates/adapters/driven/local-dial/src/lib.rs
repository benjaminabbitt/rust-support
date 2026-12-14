//! A client of a local transport's instance: a gRPC channel over TLS (ring,
//! never aws-lc) that trusts ONE certificate, and an interceptor that
//! presents the bearer.
//!
//! - **Pinning.** The instance's certificate (from its record) is the only
//!   trust root: no system roots, no embedded roots, nothing to fall back to.
//!   A server that presents any other certificate is refused at the
//!   handshake, as is the pinned certificate presented for another address
//!   than the one dialed.
//! - **The name checked is the host dialed.** The endpoint's host (an IP
//!   address, bracketed or not) is the name the certificate must answer to,
//!   which is why the certificate carries an IP entry for it
//!   (`local-tls`).
//! - **No downgrade.** An `http://` endpoint, or any URL that is not
//!   `https://<host>:<port>`, is refused before anything is dialed.
//! - **Keepalive.** The channel pings its connection (HTTP/2 PING,
//!   [`local_record::Keepalive`]), idle or not, so a server that stops
//!   answering without closing is found and the calls and streams on the
//!   channel fail within the keepalive's bound.
//! - **The bearer** rides as `authorization: Bearer <token>`, sensitive
//!   (never shown by a tracing layer), and replaces any value the request
//!   already carried.

mod error;

use std::time::Duration;

use bearer_token::Token;
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{ConnectKind, DialError, DOCS, EN_US};
use local_record::{Keepalive, PublicCert};
use tonic::metadata::{Ascii, MetadataValue};
use tonic::transport::Channel;

/// A channel to the instance at `endpoint` (`https://<host>:<port>`),
/// connected, trusting `cert` alone, its handshake and connection given
/// `connect_timeout`. The channel pings its connection by `keepalive`, idle or
/// not, so a server that stops answering without closing is found and the
/// calls on the channel fail instead of waiting for it. The setting is a
/// required argument, so no channel is dialed without one.
pub async fn pinned_channel(
    endpoint: &str,
    cert: &PublicCert,
    connect_timeout: Duration,
    keepalive: Keepalive,
) -> Result<Channel, DialError> {
    use tonic::transport::{Certificate, ClientTlsConfig, Endpoint};
    let dial =
        local_record::parse_endpoint(endpoint).map_err(|cause| DialError::Endpoint { cause })?;
    let url = dial.url();
    let connect = |e: &(dyn std::error::Error + 'static)| DialError::Connect {
        endpoint: url.clone(),
        kind: connect_kind(e),
    };
    let tls = ClientTlsConfig::new()
        .ca_certificate(Certificate::from_pem(cert.to_pem()))
        .domain_name(dial.host.clone())
        .timeout(connect_timeout);
    let endpoint = Endpoint::from_shared(url.clone())
        .map_err(|e| connect(&e))?
        .tls_config(tls)
        .map_err(|e| DialError::Tls {
            ext_err_txt: e.to_string(),
        })?
        .connect_timeout(connect_timeout)
        .http2_keep_alive_interval(keepalive.interval)
        .keep_alive_timeout(keepalive.timeout)
        .keep_alive_while_idle(true);
    endpoint.connect().await.map_err(|e| connect(&e))
}

/// What the transport's error says, as a [`ConnectKind`]: the operating
/// system's error somewhere in its chain of causes, read by kind, never by
/// text. A TLS refusal reaches here as `InvalidData` of that chain; a
/// handshake that outran its timeout carries no such error (tonic keeps its
/// type private) and is [`ConnectKind::Unfinished`].
fn connect_kind(error: &(dyn std::error::Error + 'static)) -> ConnectKind {
    use std::io::ErrorKind;
    let mut cause = Some(error);
    while let Some(e) = cause {
        if let Some(io) = e.downcast_ref::<std::io::Error>() {
            return match io.kind() {
                ErrorKind::ConnectionRefused => ConnectKind::Refused,
                ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::BrokenPipe
                | ErrorKind::UnexpectedEof => ConnectKind::Closed,
                ErrorKind::TimedOut => ConnectKind::TimedOut,
                ErrorKind::InvalidData | ErrorKind::InvalidInput => ConnectKind::Rejected,
                _ => ConnectKind::Unfinished,
            };
        }
        cause = e.source();
    }
    ConnectKind::Unfinished
}

/// Presents a bearer on every call: `authorization: Bearer <token>`, the
/// value marked sensitive, replacing any `authorization` already set. Its
/// `Debug` shows no part of the token.
#[derive(Clone)]
pub struct BearerInterceptor {
    value: MetadataValue<Ascii>,
}

impl BearerInterceptor {
    /// An interceptor that presents `token`.
    pub fn new(token: &Token) -> BearerInterceptor {
        let mut value: MetadataValue<Ascii> = token.to_authorization().parse().expect("ascii");
        value.set_sensitive(true);
        BearerInterceptor { value }
    }
}

impl tonic::service::Interceptor for BearerInterceptor {
    fn call(
        &mut self,
        mut request: tonic::Request<()>,
    ) -> Result<tonic::Request<()>, tonic::Status> {
        request
            .metadata_mut()
            .insert("authorization", self.value.clone());
        Ok(request)
    }
}

impl std::fmt::Debug for BearerInterceptor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BearerInterceptor(redacted)")
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
