use super::PublicCert;
use crate::CertError;

/// A DER SEQUENCE holding three bytes, and its base64.
const SEQUENCE_DER: [u8; 5] = [0x30, 0x03, 0x01, 0x02, 0x03];
const SEQUENCE_B64: &str = "MAMBAgM=";

fn cert() -> PublicCert {
    PublicCert::from_der(SEQUENCE_DER.to_vec()).unwrap()
}

#[test]
fn test_a_der_sequence_is_a_certificate_and_anything_else_is_not() {
    assert_eq!(cert().der(), &SEQUENCE_DER);
    assert_eq!(
        PublicCert::from_der(Vec::new()),
        Err(CertError::Malformed { length: 0 })
    );
    assert_eq!(
        PublicCert::from_der(vec![0x31, 0]),
        Err(CertError::Malformed { length: 2 }),
        "a SET is not a SEQUENCE"
    );
    assert_eq!(
        PublicCert::from_der(vec![0x00, 0x30]),
        Err(CertError::Malformed { length: 2 }),
        "the SEQUENCE tag is the first byte"
    );
}

#[test]
fn test_the_base64_is_standard_padded_and_on_one_line() {
    assert_eq!(cert().to_base64(), SEQUENCE_B64);
    let long = PublicCert::from_der([&[0x30u8][..], &[0xfbu8; 200][..]].concat()).unwrap();
    let text = long.to_base64();
    assert!(!text.contains('\n'), "{text}");
    assert!(
        text.contains('+') || text.contains('/'),
        "the standard alphabet: {text}"
    );
    assert_eq!(PublicCert::from_base64(&text), Ok(long));
}

#[test]
fn test_a_certificate_round_trips_through_its_base64() {
    assert_eq!(PublicCert::from_base64(SEQUENCE_B64), Ok(cert()));
}

#[test]
fn test_base64_that_is_not_a_certificate_is_malformed_and_not_echoed() {
    for text in [
        "",
        "not base64!",
        // Base64 of [0x31, 0x00]: a SET.
        "MQA=",
        // Unpadded, urlsafe and spaced forms are not the standard one.
        "MAMBAgM",
        "MA MBAgM=",
        "MAMBAgM=\n",
    ] {
        assert_eq!(
            PublicCert::from_base64(text),
            Err(CertError::Malformed {
                length: text.len() as u64
            }),
            "{text:?}"
        );
    }
}

#[test]
fn test_the_pem_wraps_the_base64_at_64_columns() {
    assert_eq!(
        cert().to_pem(),
        format!("-----BEGIN CERTIFICATE-----\n{SEQUENCE_B64}\n-----END CERTIFICATE-----\n")
    );
    let big = PublicCert::from_der([&[0x30u8][..], &[7u8; 100][..]].concat()).unwrap();
    let pem = big.to_pem();
    let lines: Vec<&str> = pem.lines().collect();
    assert_eq!(lines.first(), Some(&"-----BEGIN CERTIFICATE-----"));
    assert_eq!(lines.last(), Some(&"-----END CERTIFICATE-----"));
    let body = &lines[1..lines.len() - 1];
    assert_eq!(body.len(), 3, "{body:?}");
    assert_eq!(body[0].len(), 64);
    assert_eq!(body[1].len(), 64);
    assert_eq!(body.concat(), big.to_base64());
    assert!(pem.ends_with("-----END CERTIFICATE-----\n"));
}

#[test]
fn test_a_certificates_debug_is_its_size_alone() {
    assert_eq!(format!("{:?}", cert()), "PublicCert(5 bytes)");
}
