//! The credential of a local transport: a 256-bit bearer token, the digest a
//! server keeps in its place, and the `authorization: Bearer <token>`
//! header's codec. Pure: no entropy, no clock, no I/O.
//!
//! - A [`Token`] is minted from 32 bytes the CALLER supplies (the caller owns
//!   the entropy source, so a test mints from a counter and a program from the
//!   operating system's randomness). Its text is 64 lowercase hexadecimal
//!   digits, and its `Debug` shows none of it.
//! - A server keeps only the [`TokenDigest`] (SHA-256), never the token, and
//!   compares in constant time ([`TokenDigest::matches`]).
//! - The header is `Bearer <token text>`: the scheme matched without regard
//!   to case, one space, the 64 digits and nothing else
//!   ([`parse_authorization`]). A value that is anything else is refused,
//!   and the refusal carries its length, never the value.
//!
//! A bearer keeps non-owners off a loopback socket (other users, web pages,
//! containers); it separates nothing among the owner's own processes, which
//! can all read the record that holds it.

mod error;

pub use zeroize::Zeroizing;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{BearerError, DOCS, EN_US};

/// The name of the header a bearer travels in, lowercase as gRPC metadata
/// spells it.
pub const AUTHORIZATION_HEADER: &str = "authorization";

/// The scheme of the header's value, as this crate writes it.
pub const AUTHORIZATION_SCHEME: &str = "Bearer";

/// A bearer token: 256 bits, shown to nobody. Its `Debug` is redacted.
#[derive(Clone, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct Token([u8; 32]);

/// Equality of two tokens is compared in constant time: how long it takes
/// never says how many bytes agreed. `==` is this comparison; there is no
/// other.
impl subtle::ConstantTimeEq for Token {
    fn ct_eq(&self, other: &Token) -> subtle::Choice {
        self.0.ct_eq(&other.0)
    }
}

impl PartialEq for Token {
    fn eq(&self, other: &Token) -> bool {
        use subtle::ConstantTimeEq;
        self.ct_eq(other).into()
    }
}

impl Eq for Token {}

impl Token {
    /// The token of these 32 bytes, which the caller drew from its own
    /// entropy source.
    pub fn from_bytes(bytes: [u8; 32]) -> Token {
        Token(bytes)
    }

    /// The 32 bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// The token as 64 lowercase hexadecimal digits: how a record holds it.
    /// Wiped when dropped, and written without an intermediate copy that
    /// would outlive it.
    pub fn to_text(&self) -> Zeroizing<String> {
        const DIGITS: &[u8; 16] = b"0123456789abcdef";
        let mut text = Zeroizing::new(String::with_capacity(64));
        for b in self.0 {
            text.push(DIGITS[usize::from(b >> 4)] as char);
            text.push(DIGITS[usize::from(b & 0x0f)] as char);
        }
        text
    }

    /// The token a text holds, or [`BearerError::MalformedToken`]: anything
    /// but exactly 64 lowercase hexadecimal digits.
    pub fn from_text(text: &str) -> Result<Token, BearerError> {
        let malformed = || BearerError::MalformedToken {
            length: text.len() as u64,
        };
        let d = text.as_bytes();
        if d.len() != 64 {
            return Err(malformed());
        }
        let hex = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        };
        let mut out = [0u8; 32];
        for (b, pair) in out.iter_mut().zip(d.chunks(2)) {
            *b = hex(pair[0]).ok_or_else(malformed)? * 16 + hex(pair[1]).ok_or_else(malformed)?;
        }
        Ok(Token(out))
    }

    /// The digest a server keeps in the token's place.
    pub fn digest(&self) -> TokenDigest {
        use sha2::Digest;
        TokenDigest(sha2::Sha256::digest(self.0).into())
    }

    /// The header value that presents this token: `Bearer <token text>`. A
    /// secret: it goes to the one request it authorizes and nowhere else.
    /// Wiped when dropped.
    pub fn to_authorization(&self) -> Zeroizing<String> {
        let mut value = Zeroizing::new(String::with_capacity(AUTHORIZATION_SCHEME.len() + 65));
        value.push_str(AUTHORIZATION_SCHEME);
        value.push(' ');
        value.push_str(&self.to_text());
        value
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(redacted)")
    }
}

/// SHA-256 of a token: all a server holds of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TokenDigest([u8; 32]);

impl TokenDigest {
    /// The digest `bytes` hold: exactly 32 bytes, else none.
    pub fn from_slice(bytes: &[u8]) -> Option<TokenDigest> {
        <[u8; 32]>::try_from(bytes).ok().map(TokenDigest)
    }

    /// The 32 bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Whether `token` hashes to this digest, compared in constant time: how
    /// long the comparison takes never says how many bytes agreed.
    pub fn matches(&self, token: &Token) -> bool {
        use subtle::ConstantTimeEq;
        self.0.ct_eq(&token.digest().0).into()
    }
}

/// The token a header value presents: `Bearer` (any case), one space, and 64
/// lowercase hexadecimal digits. Anything else, a second space, trailing
/// text or another scheme included, is [`BearerError::MalformedAuthorization`]
/// (an authorization that holds a malformed token is the same error: the
/// caller learns only that the value is not one).
pub fn parse_authorization(value: &str) -> Result<Token, BearerError> {
    let bad = || BearerError::MalformedAuthorization {
        length: value.len() as u64,
    };
    let (scheme, token) = value.split_once(' ').ok_or_else(bad)?;
    if !scheme.eq_ignore_ascii_case(AUTHORIZATION_SCHEME) {
        return Err(bad());
    }
    Token::from_text(token).map_err(|_| bad())
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
