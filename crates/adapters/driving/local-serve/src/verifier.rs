//! What a valid bearer is: the embedding application's judgement, behind a
//! trait. The gate reads the header; a [`BearerVerifier`] decides.

use std::future::Future;
use std::pin::Pin;

use bearer_token::{Token, TokenDigest};
use tonic::codegen::http::Extensions;

/// A verifier's answer in flight.
pub type Judging<'a> = Pin<Box<dyn Future<Output = Verdict> + Send + 'a>>;

/// A verifier's answer.
#[derive(Debug)]
pub enum Verdict {
    /// Admit the request. Everything in these extensions is merged into the
    /// request's, so a service behind the gate recovers who was admitted
    /// (`request.extensions().get::<Caller>()`), whatever type the
    /// application chose for it.
    Admit(Extensions),
    /// Refuse it. The caller is answered with a bare UNAUTHENTICATED that
    /// names no reason; the verdict carries none, so nothing can leak.
    Refuse,
}

/// The application's judgement of a presented bearer. This crate keeps the
/// mechanics (TLS, the header, the open health paths, the bare refusal) and
/// decides nothing about which bearers are valid.
///
/// The gate puts a request to the verifier only when it carries exactly one
/// `authorization` header, of the `Bearer` scheme (any case) and one space,
/// with something after it. The verifier receives that remainder whole: a
/// secret, to be compared in constant time and never logged or kept.
pub trait BearerVerifier: Send + Sync + 'static {
    /// Judge `bearer`, the credential the request presented.
    fn verify<'a>(&'a self, bearer: &'a str) -> Judging<'a>;
}

/// A shared verifier judges as the one it shares does.
impl BearerVerifier for std::sync::Arc<dyn BearerVerifier> {
    fn verify<'a>(&'a self, bearer: &'a str) -> Judging<'a> {
        (**self).verify(bearer)
    }
}

/// The one-bearer judgement: admits the bearer whose digest it holds
/// ([`TokenDigest::matches`], constant time), as an identity-less admission.
/// It holds the digest and nothing else; the token is never kept.
#[derive(Clone)]
pub struct DigestVerifier {
    digest: TokenDigest,
}

impl DigestVerifier {
    /// The verifier of the instance that minted the token `digest` is of.
    pub fn new(digest: TokenDigest) -> DigestVerifier {
        DigestVerifier { digest }
    }
}

impl BearerVerifier for DigestVerifier {
    fn verify<'a>(&'a self, bearer: &'a str) -> Judging<'a> {
        let admitted = Token::from_text(bearer).is_ok_and(|t| self.digest.matches(&t));
        Box::pin(std::future::ready(if admitted {
            Verdict::Admit(Extensions::new())
        } else {
            Verdict::Refuse
        }))
    }
}

#[cfg(test)]
#[path = "verifier.test.rs"]
mod tests;
