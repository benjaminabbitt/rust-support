use super::TlsIdentity;
use crate::PublicCert;

const KEY: &str = "-----BEGIN PRIVATE KEY-----\nc2VjcmV0LWtleS1ib2R5\n-----END PRIVATE KEY-----\n"; // gitleaks:allow

fn cert() -> PublicCert {
    PublicCert::from_der(vec![0x30, 0x03, 1, 2, 3]).unwrap()
}

#[test]
fn test_an_identity_is_its_certificate_and_its_key() {
    let identity = TlsIdentity::new(cert(), KEY);
    assert_eq!(identity.public(), &cert());
    assert_eq!(identity.key_pem(), KEY);
}

#[test]
fn test_the_certificates_pem_is_the_certificates() {
    let identity = TlsIdentity::new(cert(), KEY);
    assert_eq!(identity.cert_pem(), cert().to_pem());
}

#[test]
fn test_identities_are_equal_when_certificate_and_key_are() {
    assert_eq!(TlsIdentity::new(cert(), KEY), TlsIdentity::new(cert(), KEY));
    assert_ne!(
        TlsIdentity::new(cert(), KEY),
        TlsIdentity::new(cert(), "other")
    );
    let other = PublicCert::from_der(vec![0x30, 0x00]).unwrap();
    assert_ne!(TlsIdentity::new(cert(), KEY), TlsIdentity::new(other, KEY));
}

#[test]
fn test_the_key_is_in_no_debug_rendering() {
    let identity = TlsIdentity::new(cert(), KEY);
    let shown = format!("{identity:?} {identity:#?}");
    assert!(!shown.contains("PRIVATE"), "{shown}");
    assert!(!shown.contains("c2VjcmV0"), "{shown}");
    assert!(shown.to_lowercase().contains("redacted"), "{shown}");
}

#[test]
fn test_the_key_is_held_in_a_wiped_on_drop_string() {
    let identity = TlsIdentity::new(cert(), KEY);
    let held: &zeroize::Zeroizing<String> = &identity.key_pem;
    assert_eq!(held.as_str(), KEY);
}
