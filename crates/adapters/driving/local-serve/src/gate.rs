//! The bearer gate: a tower layer over every service the server serves.

use tonic::body::Body;
use tonic::codegen::http::{Request, Response};
use tonic::codegen::{BoxFuture, Context, Poll, Service};

use bearer_token::TokenDigest;

/// The layer that admits a request only if it presents the bearer whose
/// digest it holds. It holds the digest and nothing else: the token is never
/// kept, here or in the server.
///
/// - The request must carry exactly one `authorization` header, `Bearer <64
///   lowercase hex digits>` ([`bearer_token::parse_authorization`]), whose
///   token hashes to the digest, compared in constant time.
/// - The standard health service's two methods (`Check`, `Watch`) are the one
///   exception: they reach the service with or without a bearer.
/// - Every other request (no header, a second header, another scheme, a
///   malformed or wrong token) is answered by the layer itself, never
///   reaching the service, with the same bare UNAUTHENTICATED: a trailers-only
///   gRPC response, status 16 with NO message and no body and no
///   `www-authenticate`, so nothing in it says which of those it was, or
///   whether the service the request named exists.
#[derive(Clone)]
pub struct BearerLayer {
    digest: TokenDigest,
}

impl BearerLayer {
    /// The gate of the instance that minted the token `digest` is of.
    pub fn new(digest: TokenDigest) -> BearerLayer {
        BearerLayer { digest }
    }
}

impl<S> tower::Layer<S> for BearerLayer {
    type Service = BearerService<S>;

    fn layer(&self, inner: S) -> BearerService<S> {
        BearerService {
            inner,
            digest: self.digest.clone(),
        }
    }
}

/// The two methods of the standard health service, the only paths the gate
/// lets through without a bearer: whether anything serves is the question of
/// a client that has no credential yet, and the answer (a status per service
/// name) names nothing a caller could not learn by dialing.
const OPEN_PATHS: [&str; 2] = [
    "/grpc.health.v1.Health/Check",
    "/grpc.health.v1.Health/Watch",
];

/// A service behind the bearer gate.
#[derive(Clone)]
pub struct BearerService<S> {
    inner: S,
    digest: TokenDigest,
}

impl<S> Service<Request<Body>> for BearerService<S>
where
    S: Service<Request<Body>, Response = Response<Body>> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = Response<Body>;
    type Error = S::Error;
    type Future = BoxFuture<Self::Response, Self::Error>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        if OPEN_PATHS.contains(&request.uri().path()) {
            let clone = self.inner.clone();
            let mut inner = std::mem::replace(&mut self.inner, clone);
            return Box::pin(inner.call(request));
        }
        let mut values = request
            .headers()
            .get_all(bearer_token::AUTHORIZATION_HEADER)
            .iter();
        let admitted = match (values.next(), values.next()) {
            (Some(v), None) => v
                .to_str()
                .ok()
                .and_then(|t| bearer_token::parse_authorization(t).ok())
                .is_some_and(|t| self.digest.matches(&t)),
            _ => false,
        };
        if !admitted {
            return Box::pin(std::future::ready(Ok(
                tonic::Status::unauthenticated("").into_http::<Body>()
            )));
        }
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);
        Box::pin(inner.call(request))
    }
}

#[cfg(test)]
#[path = "gate.test.rs"]
mod tests;
