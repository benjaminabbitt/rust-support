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
//! - **The bearer** rides as `authorization: Bearer <token>`, sensitive
//!   (never shown by a tracing layer), and replaces any value the request
//!   already carried.

mod error;

use std::time::Duration;

use bearer_token::Token;
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{DialError, DOCS, EN_US};
use local_record::PublicCert;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::transport::Channel;

/// A channel to the instance at `endpoint` (`https://<host>:<port>`),
/// connected, trusting `cert` alone, its handshake and connection given
/// `connect_timeout`.
pub async fn pinned_channel(
    endpoint: &str,
    cert: &PublicCert,
    connect_timeout: Duration,
) -> Result<Channel, DialError> {
    use tonic::transport::{Certificate, ClientTlsConfig, Endpoint};
    let dial =
        local_record::parse_endpoint(endpoint).map_err(|cause| DialError::Endpoint { cause })?;
    let url = dial.url();
    let connect = |e: &dyn std::fmt::Debug| DialError::Connect {
        endpoint: url.clone(),
        ext_err_txt: format!("{e:?}"),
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
        .connect_timeout(connect_timeout);
    endpoint.connect().await.map_err(|e| connect(&e))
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
