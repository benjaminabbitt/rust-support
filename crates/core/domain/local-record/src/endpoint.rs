//! An endpoint URL: where a local instance serves, `https://<host>:<port>`.

use crate::EndpointError;

/// Where an endpoint URL says to dial.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Dial {
    /// The host, an IPv6 literal without its brackets.
    pub host: String,
    /// Never 0.
    pub port: u16,
}

impl Dial {
    /// The URL a client channel is built from: `https://<host>:<port>`, an
    /// IPv6 literal bracketed.
    pub fn url(&self) -> String {
        let host = &self.host;
        match host.contains(':') {
            true => format!("https://[{host}]:{}", self.port),
            false => format!("https://{host}:{}", self.port),
        }
    }
}

/// The URL for the instance at `host` and `port`: `https://<host>:<port>`,
/// an IPv6 literal bracketed. Port 0 is a request to bind, never a place to
/// dial: [`EndpointError::PortZero`].
pub fn endpoint_url(host: &str, port: u16) -> Result<String, EndpointError> {
    let url = Dial {
        host: host.to_string(),
        port,
    }
    .url();
    match port {
        0 => Err(EndpointError::PortZero { endpoint: url }),
        _ => Ok(url),
    }
}

/// The dial an endpoint URL names: `https://`, a host, a port (not 0) and
/// nothing else (no userinfo, no path). `http://` is
/// [`EndpointError::Plaintext`]; another well-formed scheme is
/// [`EndpointError::Scheme`]; everything else is
/// [`EndpointError::Malformed`].
pub fn parse_endpoint(text: &str) -> Result<Dial, EndpointError> {
    let malformed = || EndpointError::Malformed {
        endpoint: text.to_string(),
    };
    let (scheme, rest) = text.split_once("://").ok_or_else(malformed)?;
    let secure = match scheme {
        "http" => false,
        "https" => true,
        other
            if !other.is_empty()
                && other
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) =>
        {
            return Err(EndpointError::Scheme {
                scheme: other.to_string(),
            })
        }
        _ => return Err(malformed()),
    };
    let (host, port) = match rest.strip_prefix('[') {
        Some(bracketed) => {
            let (host, after) = bracketed.split_once(']').ok_or_else(malformed)?;
            (host, after.strip_prefix(':').ok_or_else(malformed)?)
        }
        None => rest.rsplit_once(':').ok_or_else(malformed)?,
    };
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._:".contains(c));
    let port: u16 = port.parse().map_err(|_| malformed())?;
    if !host_ok {
        return Err(malformed());
    }
    match (port, secure) {
        (0, _) => Err(EndpointError::PortZero {
            endpoint: text.to_string(),
        }),
        (_, false) => Err(EndpointError::Plaintext {
            endpoint: text.to_string(),
        }),
        (port, true) => Ok(Dial {
            host: host.to_string(),
            port,
        }),
    }
}

#[cfg(test)]
#[path = "endpoint.test.rs"]
mod tests;
