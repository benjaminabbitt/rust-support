//! The bearer gate: a tower layer over every service the server serves.

use tonic::body::Body;
use tonic::codegen::http::{Request, Response};
use tonic::codegen::{BoxFuture, Context, Poll, Service};

use bearer_token::Zeroizing;

use std::sync::Arc;

use crate::verifier::{BearerVerifier, Verdict};

/// The layer that admits a request only if its [`BearerVerifier`] does. The
/// layer holds the verifier and nothing else: no credential is kept, here or
/// in the server.
///
/// - The request must carry exactly one `authorization` header, `Bearer
///   <credential>` (the scheme in any case, one space, a credential that is
///   not empty); the credential is put to the verifier, which admits it or
///   not. What it admits is then in the request's extensions.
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
    verifier: Arc<dyn BearerVerifier>,
}

impl BearerLayer {
    /// The gate whose judgement of a bearer is `verifier`'s.
    pub fn new(verifier: impl BearerVerifier) -> BearerLayer {
        BearerLayer {
            verifier: Arc::new(verifier),
        }
    }
}

impl<S> tower::Layer<S> for BearerLayer {
    type Service = BearerService<S>;

    fn layer(&self, inner: S) -> BearerService<S> {
        BearerService {
            inner,
            verifier: Arc::clone(&self.verifier),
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
    verifier: Arc<dyn BearerVerifier>,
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
        let Some(bearer) = presented(&request) else {
            return Box::pin(std::future::ready(Ok(refused())));
        };
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);
        let verifier = Arc::clone(&self.verifier);
        Box::pin(async move {
            let mut request = request;
            match verifier.verify(&bearer).await {
                Verdict::Admit(extensions) => {
                    request.extensions_mut().extend(extensions);
                    inner.call(request).await
                }
                Verdict::Refuse => Ok(refused()),
            }
        })
    }
}

/// What the request presents: the credential after `Bearer ` in its one
/// `authorization` header, or none. Copied, so the verifier's future does not
/// borrow the request it then hands on.
fn presented(request: &Request<Body>) -> Option<Zeroizing<String>> {
    let mut values = request
        .headers()
        .get_all(bearer_token::AUTHORIZATION_HEADER)
        .iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return None;
    };
    let (scheme, credential) = value.to_str().ok()?.split_once(' ')?;
    (scheme.eq_ignore_ascii_case(bearer_token::AUTHORIZATION_SCHEME) && !credential.is_empty())
        .then(|| Zeroizing::new(credential.to_string()))
}

/// The one answer to a request not admitted: a bare UNAUTHENTICATED.
fn refused() -> Response<Body> {
    tonic::Status::unauthenticated("").into_http::<Body>()
}

#[cfg(test)]
#[path = "gate.test.rs"]
mod tests;
