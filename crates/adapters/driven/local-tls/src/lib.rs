//! A self-signed identity for a local transport, minted in process: ECDSA
//! P-256 on ring (never aws-lc), the certificate not a CA and for server
//! authentication only. A client pins the certificate as its SOLE trust
//! root ([`local_record::PublicCert`], carried in the record); the key stays
//! in the process that serves.
//!
//! - **Names.** A client verifies the certificate against the address it
//!   DIALED, and a numeric address is matched against an IP address entry
//!   of the certificate, never a DNS name: so [`CertNames`] always holds the
//!   dialed address, as an IP entry, and cannot be built without one. More
//!   addresses and DNS names ride beside it.
//! - **Time.** The instant ("now") and the lifetime are arguments: nothing
//!   here reads a clock. The window is explicit (rcgen's default starts in
//!   1975 and ends in 4096): it starts [`BACKDATE`] before `now`, for the
//!   skew between the minting process's clock and a client's, and ends
//!   `lifetime` after it.

mod error;

use std::net::IpAddr;
use std::time::{Duration, SystemTime};

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{MintError, DOCS, EN_US};
use local_record::{PublicCert, TlsIdentity};

/// How long before `now` a certificate's validity starts.
pub const BACKDATE: Duration = Duration::from_secs(300);

/// The names a certificate answers to: the address a client dials, as an IP
/// entry, and any more.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CertNames {
    ips: std::collections::BTreeSet<IpAddr>,
    dns: std::collections::BTreeSet<String>,
}

impl CertNames {
    /// The names of a certificate for the instance at `dialed`, the address a
    /// client dials.
    pub fn dialing(dialed: IpAddr) -> CertNames {
        CertNames {
            ips: [dialed].into(),
            dns: Default::default(),
        }
    }

    /// These names and another IP address.
    pub fn with_ip(mut self, ip: IpAddr) -> CertNames {
        self.ips.insert(ip);
        self
    }

    /// These names and a DNS name. A name a certificate cannot carry is
    /// [`MintError::Name`] at mint, not here.
    pub fn with_dns(mut self, name: impl Into<String>) -> CertNames {
        self.dns.insert(name.into());
        self
    }

    /// The IP addresses, sorted, none twice: never none.
    pub fn ips(&self) -> Vec<IpAddr> {
        self.ips.iter().copied().collect()
    }

    /// The DNS names, sorted, none twice.
    pub fn dns(&self) -> Vec<String> {
        self.dns.iter().cloned().collect()
    }
}

/// A fresh self-signed identity (certificate and key) for `names`, valid from
/// [`BACKDATE`] before `now` until `lifetime` after it. Each call makes a new
/// key. [`MintError::Window`] when a date past what a certificate can hold
/// results; [`MintError::Name`] for a DNS name it cannot carry.
pub fn mint(
    names: &CertNames,
    now: SystemTime,
    lifetime: Duration,
) -> Result<TlsIdentity, MintError> {
    use rcgen::{
        CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, Ia5String, IsCa,
        KeyPair, KeyUsagePurpose, SanType,
    };
    let secs = match now.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_secs()).unwrap_or(i64::MAX),
    };
    let window = || MintError::Window {
        now: secs,
        lifetime: lifetime.as_secs(),
    };
    let date = |s: Option<i64>| {
        s.and_then(|s| time::OffsetDateTime::from_unix_timestamp(s).ok())
            .ok_or_else(window)
    };
    let not_before = date(secs.checked_sub(BACKDATE.as_secs() as i64))?;
    let not_after = date(
        i64::try_from(lifetime.as_secs())
            .ok()
            .and_then(|l| secs.checked_add(l)),
    )?;
    let mut params = CertificateParams::default();
    params.not_before = not_before;
    params.not_after = not_after;
    params.distinguished_name = DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, "local transport");
    params.is_ca = IsCa::ExplicitNoCa;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.subject_alt_names = names.ips().into_iter().map(SanType::IpAddress).collect();
    for name in names.dns() {
        let dns = Ia5String::try_from(name.clone()).map_err(|e| MintError::Name {
            name: name.clone(),
            ext_err_txt: e.to_string(),
        })?;
        params.subject_alt_names.push(SanType::DnsName(dns));
    }
    let generate = |e: rcgen::Error| MintError::Generate {
        ext_err_txt: e.to_string(),
    };
    let key = KeyPair::generate().map_err(generate)?;
    let cert = params.self_signed(&key).map_err(generate)?;
    let public = PublicCert::from_der(cert.der().to_vec()).map_err(|e| MintError::Generate {
        ext_err_txt: e.to_string(),
    })?;
    Ok(TlsIdentity::new(public, key.serialize_pem()))
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
