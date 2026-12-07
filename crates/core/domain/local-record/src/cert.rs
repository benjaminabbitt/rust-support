//! A certificate as a record and a client hold it: public DER.

use crate::CertError;

/// A server's certificate, DER: public. A client pins it as its sole trust
/// root; the private key never leaves the process that serves.
#[derive(Clone, PartialEq, Eq)]
pub struct PublicCert(Vec<u8>);

impl PublicCert {
    /// A certificate from its DER. An X.509 certificate is a DER SEQUENCE
    /// (first byte `0x30`); anything else, and nothing, is
    /// [`CertError::Malformed`].
    pub fn from_der(der: Vec<u8>) -> Result<PublicCert, CertError> {
        match der.first() {
            Some(&0x30) => Ok(PublicCert(der)),
            _ => Err(CertError::Malformed {
                length: der.len() as u64,
            }),
        }
    }

    /// The DER.
    pub fn der(&self) -> &[u8] {
        &self.0
    }

    /// The DER as standard base64 on one line, as the record holds it.
    pub fn to_base64(&self) -> String {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.encode(&self.0)
    }

    /// The certificate of a base64 text, or [`CertError::Malformed`] (the
    /// error carries the text's length, never the text).
    pub fn from_base64(text: &str) -> Result<PublicCert, CertError> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .ok()
            .and_then(|d| PublicCert::from_der(d).ok())
            .ok_or(CertError::Malformed {
                length: text.len() as u64,
            })
    }

    /// The PEM: `CERTIFICATE` armor around the base64, 64 columns, one final
    /// newline.
    pub fn to_pem(&self) -> String {
        let body = self.to_base64();
        let mut pem = String::from("-----BEGIN CERTIFICATE-----\n");
        for line in body.as_bytes().chunks(64) {
            pem.push_str(&String::from_utf8_lossy(line));
            pem.push('\n');
        }
        pem.push_str("-----END CERTIFICATE-----\n");
        pem
    }
}

impl std::fmt::Debug for PublicCert {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PublicCert({} bytes)", self.0.len())
    }
}

#[cfg(test)]
#[path = "cert.test.rs"]
mod tests;
