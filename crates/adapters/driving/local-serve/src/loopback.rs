//! The address policy: loopback alone.

use std::net::SocketAddr;

use crate::ServeError;

/// `addr` if it is a loopback address: `127.0.0.0/8` or `::1`. An
/// unspecified address (`0.0.0.0`, `[::]`), any other address of this
/// machine or the network, and an IPv4-mapped IPv6 address (`::ffff:a.b.c.d`,
/// loopback or not: which family a peer connects on is not a thing to guess)
/// are [`ServeError::NotLoopback`]. The port is not judged: 0 asks the system
/// for a free one.
pub fn require_loopback(addr: SocketAddr) -> Result<(), ServeError> {
    let loopback = match addr.ip() {
        std::net::IpAddr::V4(ip) => ip.is_loopback(),
        std::net::IpAddr::V6(ip) => ip.is_loopback(),
    };
    if loopback {
        Ok(())
    } else {
        Err(ServeError::NotLoopback {
            addr: addr.to_string(),
        })
    }
}

#[cfg(test)]
#[path = "loopback.test.rs"]
mod tests;
