//! A server's identity: its certificate and its private key.

use zeroize::Zeroizing;

use crate::PublicCert;

/// What a server presents and signs with: the public certificate (which a
/// record carries and a client pins) and the private key (PKCS#8 PEM), which
/// stays in the process that serves. The key is a secret: `Debug` withholds
/// it, and the memory that holds it is wiped when the identity is dropped. One type from the mint that makes it to the server that serves with it.
#[derive(Clone, PartialEq, Eq)]
pub struct TlsIdentity {
    public: PublicCert,
    key_pem: Zeroizing<String>,
}

impl TlsIdentity {
    /// The identity of `public` and the PEM of its private key. Whether they
    /// belong together is found out when a server is started.
    pub fn new(public: PublicCert, key_pem: impl Into<String>) -> TlsIdentity {
        TlsIdentity {
            public,
            key_pem: Zeroizing::new(key_pem.into()),
        }
    }

    /// The certificate: public, for the record and for a client to pin.
    pub fn public(&self) -> &PublicCert {
        &self.public
    }

    /// The private key, PKCS#8 PEM.
    pub fn key_pem(&self) -> &str {
        &self.key_pem
    }

    /// The certificate's PEM ([`PublicCert::to_pem`]).
    pub fn cert_pem(&self) -> String {
        self.public.to_pem()
    }
}

impl std::fmt::Debug for TlsIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TlsIdentity({:?}, key redacted)", self.public)
    }
}

#[cfg(test)]
#[path = "identity.test.rs"]
mod tests;
