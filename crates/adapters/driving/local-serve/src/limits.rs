//! The limits a server serves with, each a named constant with its reason.

use std::num::NonZeroU32;
use std::time::Duration;

use local_record::Keepalive;

/// How long the open calls have to finish when a server is stopped without a
/// grace of its own ([`crate::LocalServer::stop`]).
pub const STOP_GRACE: Duration = Duration::from_secs(3);

/// How long a call may take before it is cut (CANCELLED): a call held longer
/// is held by a handler that will not answer, and keeps its connection, its
/// place and its copy of the services. A call may ask for less (`grpc-timeout`),
/// never more. A streaming call is timed until its headers, not over its
/// stream.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// How many streams one connection may have open (HTTP/2's
/// `SETTINGS_MAX_CONCURRENT_STREAMS`, advertised to every client). A local
/// client holds a handful at once; the protocol's default lets one
/// connection hold far more than a local instance serves any client.
pub const MAX_CONCURRENT_STREAMS: u32 = 32;

/// How long a peer has to finish its TLS handshake. The peers are local
/// processes: a handshake takes milliseconds, and the bearer is checked only
/// after it, so a peer that stalls here is holding a connection open with no
/// credential. Handshakes run concurrently: a stalled one delays no other.
pub const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// The limits a server serves with. [`Limits::default`] is the named
/// constants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    pub request_timeout: Duration,
    pub max_concurrent_streams: NonZeroU32,
    pub tls_handshake_timeout: Duration,
    /// HTTP/2 PING keepalive: a client that stops answering without closing
    /// (a paused process, a connection dropped silently) is found and its
    /// connection closed, so the streams it held end.
    pub keepalive: Keepalive,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            request_timeout: REQUEST_TIMEOUT,
            max_concurrent_streams: NonZeroU32::new(MAX_CONCURRENT_STREAMS).unwrap(),
            tls_handshake_timeout: TLS_HANDSHAKE_TIMEOUT,
            keepalive: Keepalive::default(),
        }
    }
}

#[cfg(test)]
#[path = "limits.test.rs"]
mod tests;
