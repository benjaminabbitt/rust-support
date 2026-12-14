//! How a local transport finds out that its peer is gone: HTTP/2 PING
//! keepalive, one setting for every server and client of the transport. A peer
//! that stops answering without closing (a process that was paused, a host that
//! slept, a connection a bridge dropped silently) is turned into a closed
//! connection, so what holds a stream open to it learns it is gone.

use std::time::Duration;

/// How long a connection is quiet before a PING is sent on it.
pub const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);

/// How long a PING has to be answered before the connection is dropped. A peer
/// is found gone within [`KEEPALIVE_INTERVAL`] plus this.
pub const KEEPALIVE_TIMEOUT: Duration = Duration::from_secs(10);

/// The keepalive a server serves with and a client dials with. The default is
/// the named constants. A client also pings a connection that has no stream
/// open (`keep_alive_while_idle`): an idle channel is a peer that may be gone
/// too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Keepalive {
    /// How long a connection is quiet before a PING.
    pub interval: Duration,
    /// How long a PING has to be answered.
    pub timeout: Duration,
}

impl Keepalive {
    /// A keepalive that pings every `interval` and waits `timeout`.
    pub fn new(interval: Duration, timeout: Duration) -> Keepalive {
        Keepalive { interval, timeout }
    }

    /// The longest a peer that went silent is believed alive.
    pub fn detects_within(&self) -> Duration {
        self.interval + self.timeout
    }
}

impl Default for Keepalive {
    fn default() -> Keepalive {
        Keepalive {
            interval: KEEPALIVE_INTERVAL,
            timeout: KEEPALIVE_TIMEOUT,
        }
    }
}

#[cfg(test)]
#[path = "keepalive.test.rs"]
mod tests;
