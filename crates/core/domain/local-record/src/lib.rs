//! The record a local transport's instance publishes so a client on the same
//! machine finds it, pins its certificate and presents its bearer; and the
//! endpoint URL's parsing. Pure: the file it travels in is the instance
//! crate's.
//!
//! - A [`Record`] holds the four things a client needs, the instance's `pid`,
//!   its `endpoint` ([`Dial`]), its certificate ([`PublicCert`], the client's
//!   sole trust root) and its bearer ([`bearer_token::Token`]), and the
//!   consumer's own fields beside them, `X`, through the consumer's codec
//!   ([`RecordExtra`]).
//! - The wire is one JSON object, [`FORMAT`] 1, so a client in any language
//!   reads it (a TypeScript extension host included). Core fields sit at the
//!   top; the consumer's sit under `extra`, so none can shadow a core field.
//!   Bytes that are not a record, a cut-off one included, read as none, never
//!   as an error and never half-trusted.
//! - An endpoint is `https://<host>:<port>` and nothing else: no plaintext,
//!   no path, no port 0 ([`parse_endpoint`]).
//!
//! - The keepalive every server and client of the transport uses is one
//!   setting ([`Keepalive`]): HTTP/2 PING, so a peer that goes silent without
//!   closing is found within thirty to sixty seconds.
//!
//! A [`TlsIdentity`] (certificate and key) is the one type from the mint that
//! makes it to the server that serves with it.
//!
//! The record holds the bearer: whoever can read the file can talk to the
//! instance. Its `Debug` withholds the bearer.

mod cert;
mod endpoint;
mod error;
mod identity;
mod keepalive;
mod record;

pub use cert::PublicCert;
pub use endpoint::{endpoint_url, parse_endpoint, Dial};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{CertError, EndpointError, DOCS, EN_US};
pub use identity::TlsIdentity;
pub use keepalive::{Keepalive, KEEPALIVE_INTERVAL, KEEPALIVE_TIMEOUT};
pub use record::{Fields, Record, RecordExtra, FORMAT};
