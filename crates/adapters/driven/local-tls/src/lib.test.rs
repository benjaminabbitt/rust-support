//! A minted certificate, judged the way a client judges it: by rustls's own
//! verifier of a server certificate, with the certificate as the only trust
//! root, at an instant of the test's choosing.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustls::client::danger::ServerCertVerifier;
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, Error, RootCertStore};

use local_record::TlsIdentity;

use super::{mint, CertNames, MintError, BACKDATE};

/// 2030-01-01T00:00:00Z, in seconds.
const NOW: u64 = 1_893_456_000;
const DAY: Duration = Duration::from_secs(86_400);

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn minted_for(names: &CertNames, lifetime: Duration) -> TlsIdentity {
    mint(names, at(NOW), lifetime).expect("a certificate is minted")
}

fn loopback() -> TlsIdentity {
    minted_for(&CertNames::dialing(LOOPBACK), DAY)
}

/// What a client concludes of `minted`, pinned as its only root, for the
/// server it dialed at `name`, at `secs` after the epoch.
fn verdict(minted: &TlsIdentity, name: ServerName<'static>, secs: u64) -> Result<(), Error> {
    let der = CertificateDer::from(minted.public().der().to_vec());
    let mut roots = RootCertStore::empty();
    roots.add(der.clone()).expect("a root the verifier accepts");
    let verifier = WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        Arc::new(rustls::crypto::ring::default_provider()),
    )
    .build()
    .expect("a verifier");
    verifier
        .verify_server_cert(
            &der,
            &[],
            &name,
            &[],
            UnixTime::since_unix_epoch(Duration::from_secs(secs)),
        )
        .map(|_| ())
}

fn ip(ip: IpAddr) -> ServerName<'static> {
    ServerName::IpAddress(ip.into())
}

fn dns(name: &'static str) -> ServerName<'static> {
    ServerName::try_from(name).expect("a dns name")
}

fn not_valid_for_the_name(error: &Error) -> bool {
    matches!(
        error,
        Error::InvalidCertificate(
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
        )
    )
}

fn expired(error: &Error) -> bool {
    matches!(
        error,
        Error::InvalidCertificate(
            CertificateError::Expired | CertificateError::ExpiredContext { .. }
        )
    )
}

fn not_yet_valid(error: &Error) -> bool {
    matches!(
        error,
        Error::InvalidCertificate(
            CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. }
        )
    )
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// The client dials an address, and a client that dials an IP address checks
/// the certificate's IP entries: a certificate that names the address only as
/// DNS text would be refused. The address a client dials is in an IP entry.
#[test]
fn test_the_dialed_address_is_an_ip_san_a_client_accepts() {
    for dialed in [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)),
    ] {
        let minted = minted_for(&CertNames::dialing(dialed), DAY);
        assert_eq!(verdict(&minted, ip(dialed), NOW), Ok(()), "{dialed}");
    }
}

#[test]
fn test_the_certificate_answers_to_the_dialed_address_and_no_other() {
    let minted = loopback();
    for other in [
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
        IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
    ] {
        let refused = verdict(&minted, ip(other), NOW).expect_err("another address");
        assert!(not_valid_for_the_name(&refused), "{other}: {refused:?}");
    }
    let by_name = verdict(&minted, dns("localhost"), NOW).expect_err("a name it does not carry");
    assert!(not_valid_for_the_name(&by_name), "{by_name:?}");
}

#[test]
fn test_the_certificate_answers_to_every_name_it_is_given() {
    let other_v4 = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7));
    let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
    let names = CertNames::dialing(LOOPBACK)
        .with_ip(other_v4)
        .with_ip(v6)
        .with_dns("demo.internal");
    let minted = minted_for(&names, DAY);
    for ok in [ip(LOOPBACK), ip(other_v4), ip(v6), dns("demo.internal")] {
        assert_eq!(verdict(&minted, ok.clone(), NOW), Ok(()), "{ok:?}");
    }
    let refused = verdict(&minted, ip(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 8))), NOW)
        .expect_err("an address it was not given");
    assert!(not_valid_for_the_name(&refused), "{refused:?}");
    let refused =
        verdict(&minted, dns("other.internal"), NOW).expect_err("a name it was not given");
    assert!(not_valid_for_the_name(&refused), "{refused:?}");
}

#[test]
fn test_the_names_always_hold_the_dialed_address() {
    let names = CertNames::dialing(LOOPBACK);
    assert_eq!(names.ips(), vec![LOOPBACK]);
    assert_eq!(names.dns(), Vec::<String>::new());
    let more = names.with_dns("demo.internal");
    assert_eq!(
        more.ips(),
        vec![LOOPBACK],
        "a DNS name does not replace the address"
    );
}

#[test]
fn test_names_are_sorted_and_none_is_twice() {
    let names = CertNames::dialing(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)))
        .with_ip(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)))
        .with_ip(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)))
        .with_dns("b.internal")
        .with_dns("a.internal")
        .with_dns("b.internal");
    assert_eq!(
        names.ips(),
        vec![
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2))
        ]
    );
    assert_eq!(
        names.dns(),
        vec!["a.internal".to_string(), "b.internal".to_string()]
    );
}

#[test]
fn test_a_certificate_is_valid_from_the_backdate_before_now_until_the_lifetime_after() {
    assert_eq!(BACKDATE, Duration::from_secs(300));
    let minted = loopback();
    let start = NOW - BACKDATE.as_secs();
    let end = NOW + DAY.as_secs();
    let at_ = |secs| verdict(&minted, ip(LOOPBACK), secs);
    assert_eq!(at_(start + 1), Ok(()), "just inside the start");
    assert_eq!(at_(NOW), Ok(()), "now");
    assert_eq!(at_(end - 1), Ok(()), "just inside the end");
    let early = at_(start - 1).expect_err("before the backdated start");
    assert!(not_yet_valid(&early), "{early:?}");
    let late = at_(end + 1).expect_err("past the lifetime");
    assert!(expired(&late), "{late:?}");
}

#[test]
fn test_an_expired_certificate_is_expired_to_a_client_that_pins_it() {
    // TlsIdentity ten years before the instant a client checks it at.
    let old = mint(
        &CertNames::dialing(LOOPBACK),
        at(NOW - 10 * 365 * 86_400),
        DAY,
    )
    .unwrap();
    let late = verdict(&old, ip(LOOPBACK), NOW).expect_err("long expired");
    assert!(expired(&late), "{late:?}");
}

#[test]
fn test_the_lifetime_is_the_callers() {
    let names = CertNames::dialing(LOOPBACK);
    let month = Duration::from_secs(30 * 86_400);
    let short = minted_for(&names, Duration::from_secs(3_600));
    let long = minted_for(&names, month);
    let after_an_hour_and_a_day = NOW + 3_600 + 86_400;
    assert!(expired(
        &verdict(&short, ip(LOOPBACK), after_an_hour_and_a_day).expect_err("an hour is over")
    ));
    assert_eq!(
        verdict(&long, ip(LOOPBACK), after_an_hour_and_a_day),
        Ok(())
    );
    assert_eq!(
        verdict(&long, ip(LOOPBACK), NOW + month.as_secs() - 1),
        Ok(())
    );
    assert!(expired(
        &verdict(&long, ip(LOOPBACK), NOW + month.as_secs() + 1).expect_err("a month is over")
    ));
}

#[test]
fn test_now_is_the_callers_and_nothing_here_reads_a_clock() {
    let names = CertNames::dialing(LOOPBACK);
    let earlier = mint(&names, at(NOW), DAY).unwrap();
    let later = mint(&names, at(NOW + 10 * 86_400), DAY).unwrap();
    assert_eq!(verdict(&earlier, ip(LOOPBACK), NOW), Ok(()));
    assert!(expired(
        &verdict(&earlier, ip(LOOPBACK), NOW + 10 * 86_400).unwrap_err()
    ));
    assert!(not_yet_valid(
        &verdict(&later, ip(LOOPBACK), NOW).unwrap_err()
    ));
    assert_eq!(verdict(&later, ip(LOOPBACK), NOW + 10 * 86_400), Ok(()));
}

#[test]
fn test_the_certificate_is_ecdsa_p256_for_server_authentication() {
    let der = loopback();
    let der = der.public().der();
    // The serverAuth key purpose, OID 1.3.6.1.5.5.7.3.1.
    assert!(contains(
        der,
        &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01]
    ));
    // The clientAuth key purpose, OID 1.3.6.1.5.5.7.3.2, is not there.
    assert!(!contains(
        der,
        &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x02]
    ));
    // ECDSA with SHA-256, OID 1.2.840.10045.4.3.2 (a P-256 key).
    assert!(contains(
        der,
        &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]
    ));
}

#[test]
fn test_each_mint_is_a_new_key_and_certificate() {
    let names = CertNames::dialing(LOOPBACK);
    let a = minted_for(&names, DAY);
    let b = minted_for(&names, DAY);
    assert_ne!(a.public(), b.public());
    assert_ne!(a.key_pem(), b.key_pem());
    assert!(a.key_pem().starts_with("-----BEGIN PRIVATE KEY-----"));
}

#[test]
fn test_a_window_no_certificate_date_can_hold_is_a_typed_refusal() {
    let ten_thousand_years = Duration::from_secs(10_000 * 365 * 86_400);
    let refused = mint(&CertNames::dialing(LOOPBACK), at(NOW), ten_thousand_years)
        .expect_err("a date in the year 11970");
    assert_eq!(
        refused,
        MintError::Window {
            now: NOW as i64,
            lifetime: ten_thousand_years.as_secs()
        }
    );
    let forever = mint(&CertNames::dialing(LOOPBACK), at(NOW), Duration::MAX).expect_err("forever");
    assert!(matches!(forever, MintError::Window { .. }), "{forever:?}");
}

#[test]
fn test_a_dns_name_a_certificate_cannot_carry_is_a_typed_refusal() {
    // A DNS name is ASCII (an IA5String): a letter past it cannot be carried.
    let not_ascii = "not ascii \u{e9}";
    let refused = mint(
        &CertNames::dialing(LOOPBACK).with_dns(not_ascii),
        at(NOW),
        DAY,
    )
    .expect_err("not an ASCII name");
    assert!(
        matches!(&refused, MintError::Name { name, .. } if name == not_ascii),
        "{refused:?}"
    );
}
