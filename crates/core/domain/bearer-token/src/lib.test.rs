//! The token, its digest and the header's codec.

use super::{
    parse_authorization, BearerError, Token, TokenDigest, AUTHORIZATION_HEADER,
    AUTHORIZATION_SCHEME,
};

/// SHA-256 of 32 zero bytes (a published test vector).
const ZEROS_SHA256: &str = "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925";

fn token(byte: u8) -> Token {
    Token::from_bytes([byte; 32])
}

/// A token that differs from `token(0)` in the bit `bit` of byte `at` only.
fn flipped(at: usize, bit: u8) -> Token {
    let mut bytes = [0u8; 32];
    bytes[at] ^= 1 << bit;
    Token::from_bytes(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn test_a_token_is_the_bytes_it_was_minted_from() {
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = i as u8;
    }
    assert_eq!(Token::from_bytes(bytes).as_bytes(), &bytes);
    assert_ne!(token(1), token(2));
    assert_eq!(token(1), token(1));
}

#[test]
fn test_a_tokens_text_is_64_lowercase_hexadecimal_digits() {
    let mut bytes = [0u8; 32];
    bytes[0] = 0x00;
    bytes[1] = 0x0f;
    bytes[2] = 0xa5;
    bytes[31] = 0xff;
    let text = Token::from_bytes(bytes).to_text().to_string();
    assert_eq!(text.len(), 64);
    assert_eq!(text, format!("000fa5{}ff", "0".repeat(56)));
}

#[test]
fn test_a_token_round_trips_through_its_text() {
    for byte in [0u8, 1, 0x7f, 0x80, 0xfe, 0xff] {
        let minted = token(byte);
        assert_eq!(Token::from_text(&minted.to_text()), Ok(minted));
    }
    let mut mixed = [0u8; 32];
    for (i, byte) in mixed.iter_mut().enumerate() {
        *byte = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    let minted = Token::from_bytes(mixed);
    assert_eq!(&*minted.to_text(), &hex(&mixed));
    assert_eq!(Token::from_text(&hex(&mixed)), Ok(minted));
}

#[test]
fn test_every_hexadecimal_digit_is_read_at_its_value() {
    let text = "0123456789abcdef".repeat(4);
    let read = Token::from_text(&text).expect("64 digits");
    assert_eq!(hex(read.as_bytes()), text);
}

#[test]
fn test_text_that_is_not_64_lowercase_hexadecimal_digits_is_malformed() {
    let good = "ab".repeat(32);
    let cases: Vec<(&str, String)> = vec![
        ("empty", String::new()),
        ("63 digits", good[..63].to_string()),
        ("65 digits", format!("{good}0")),
        ("128 digits", good.repeat(2)),
        ("uppercase", good.to_uppercase()),
        ("a digit past f", format!("{}g", &good[..63])),
        ("a leading space", format!(" {}", &good[..63])),
        ("a trailing newline", format!("{}\n", &good[..63])),
        ("a trailing space", format!("{} ", &good[..63])),
        ("a sign", format!("+{}", &good[..63])),
        ("a prefix", format!("0x{}", &good[..62])),
        // 64 BYTES that are not 64 digits: 31 two-byte characters and 2 more.
        (
            "multi-byte characters",
            format!("{}ab", "\u{e9}".repeat(31)),
        ),
        ("a NUL", format!("{}\0", &good[..63])),
    ];
    for (what, text) in cases {
        assert_eq!(
            Token::from_text(&text),
            Err(BearerError::MalformedToken {
                length: text.len() as u64
            }),
            "{what}"
        );
    }
}

#[test]
fn test_a_tokens_debug_shows_none_of_it() {
    let minted = token(0xab);
    let shown = format!("{minted:?} {minted:#?}");
    assert!(!shown.contains("abab"), "{shown}");
    assert!(!shown.contains("171"), "{shown} (a byte in decimal)");
    assert!(!shown.contains("0xab"), "{shown}");
    assert!(shown.to_lowercase().contains("redacted"), "{shown}");
}

#[test]
fn test_a_tokens_digest_is_its_sha256() {
    assert_eq!(hex(token(0).digest().as_bytes()), ZEROS_SHA256);
    assert_ne!(token(1).digest(), token(0).digest());
    assert_ne!(
        token(7).digest().as_bytes(),
        token(7).as_bytes(),
        "the digest is not the token"
    );
}

#[test]
fn test_a_digest_matches_its_token_and_no_other() {
    let digest = token(0).digest();
    assert!(digest.matches(&token(0)));
    assert!(!digest.matches(&token(1)));
    // One bit apart, at every position: a comparison that stopped at a prefix
    // or ignored a byte would admit one of these.
    for at in 0..32 {
        for bit in 0..8 {
            assert!(
                !digest.matches(&flipped(at, bit)),
                "byte {at} bit {bit} matched"
            );
        }
    }
}

#[test]
fn test_a_digest_is_32_bytes_or_nothing() {
    let whole = token(3).digest();
    assert_eq!(TokenDigest::from_slice(whole.as_bytes()), Some(whole));
    for len in [0usize, 1, 31, 33, 64] {
        assert_eq!(
            TokenDigest::from_slice(&vec![9u8; len]),
            None,
            "{len} bytes"
        );
    }
}

#[test]
fn test_the_header_is_authorization_and_the_scheme_is_bearer() {
    assert_eq!(AUTHORIZATION_HEADER, "authorization");
    assert_eq!(AUTHORIZATION_SCHEME, "Bearer");
}

#[test]
fn test_an_authorization_value_is_the_scheme_a_space_and_the_tokens_text() {
    let minted = token(0x5a);
    assert_eq!(
        &*minted.to_authorization(),
        &format!("Bearer {}", &*minted.to_text())
    );
}

#[test]
fn test_an_authorization_value_round_trips() {
    for byte in [0u8, 0x5a, 0xff] {
        let minted = token(byte);
        assert_eq!(parse_authorization(&minted.to_authorization()), Ok(minted));
    }
}

#[test]
fn test_the_scheme_is_matched_without_regard_to_case() {
    let text = token(0x5a).to_text().to_string();
    for scheme in ["bearer", "BEARER", "bEaReR"] {
        assert_eq!(
            parse_authorization(&format!("{scheme} {text}")),
            Ok(token(0x5a)),
            "{scheme}"
        );
    }
}

#[test]
fn test_a_value_that_is_not_bearer_and_one_token_is_refused() {
    let text = token(0x5a).to_text().to_string();
    let cases: Vec<(&str, String)> = vec![
        ("empty", String::new()),
        ("the scheme alone", "Bearer".to_string()),
        ("the scheme and a space", "Bearer ".to_string()),
        ("a token alone", text.clone()),
        ("another scheme", format!("Basic {text}")),
        ("a longer scheme", format!("Bearers {text}")),
        ("no space", format!("Bearer{text}")),
        ("two spaces", format!("Bearer  {text}")),
        ("a tab", format!("Bearer\t{text}")),
        ("a leading space", format!(" Bearer {text}")),
        ("a trailing space", format!("Bearer {text} ")),
        ("a trailing newline", format!("Bearer {text}\n")),
        ("trailing text", format!("Bearer {text}x")),
        ("two tokens", format!("Bearer {text} {text}")),
        ("a short token", format!("Bearer {}", &text[..63])),
        (
            "an uppercase token",
            format!("Bearer {}", text.to_uppercase()),
        ),
        (
            "a token that is not hex",
            format!("Bearer {}", "z".repeat(64)),
        ),
    ];
    for (what, value) in cases {
        assert_eq!(
            parse_authorization(&value),
            Err(BearerError::MalformedAuthorization {
                length: value.len() as u64
            }),
            "{what}"
        );
    }
}

/// `==` on a token is `subtle`'s constant-time comparison: the type implements
/// `ConstantTimeEq`, and `==` is exactly its answer for equal tokens and for
/// tokens that differ in any one bit (the first byte, the last, every bit).
#[test]
fn test_token_equality_is_the_constant_time_comparison() {
    use subtle::ConstantTimeEq;
    assert!(bool::from(token(7).ct_eq(&token(7))));
    assert!(token(7) == token(7));
    for at in [0usize, 15, 31] {
        for bit in 0..8 {
            let (a, b) = (token(0), flipped(at, bit));
            assert!(!bool::from(a.ct_eq(&b)), "byte {at} bit {bit}");
            assert!(a != b, "byte {at} bit {bit}");
            assert_eq!(a == b, bool::from(a.ct_eq(&b)));
        }
    }
}

/// A token wipes its bytes when dropped, and the texts it hands out are
/// wiped when theirs are: the types say so.
#[test]
fn test_a_token_and_its_texts_are_wiped_not_left_behind() {
    use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};
    fn wiped_on_drop<T: ZeroizeOnDrop>(_: &T) {}
    let mut minted = token(0xAB);
    wiped_on_drop(&minted);
    let text: Zeroizing<String> = minted.to_text();
    assert_eq!(&*text, &"ab".repeat(32));
    let header: Zeroizing<String> = minted.to_authorization();
    assert_eq!(&*header, &format!("Bearer {}", "ab".repeat(32)));
    minted.zeroize();
    assert_eq!(minted.as_bytes(), &[0u8; 32]);
}
