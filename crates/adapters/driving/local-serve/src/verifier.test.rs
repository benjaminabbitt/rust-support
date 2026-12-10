use bearer_token::Token;

use super::{BearerVerifier, DigestVerifier, Verdict};

fn token() -> Token {
    Token::from_bytes([0x5a; 32])
}

#[tokio::test]
async fn test_the_digest_verifier_admits_its_token_and_nothing_else() {
    let verifier = DigestVerifier::new(token().digest());
    let good = token().to_text();
    assert!(matches!(verifier.verify(&good).await, Verdict::Admit(e) if e.is_empty()));
    let other = Token::from_bytes([0x5b; 32]).to_text();
    for bearer in ["", "nope", &other, &good[..63], &good.to_uppercase()] {
        assert!(
            matches!(verifier.verify(bearer).await, Verdict::Refuse),
            "{bearer:?}"
        );
    }
}
