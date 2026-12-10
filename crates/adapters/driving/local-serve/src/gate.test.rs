//! The gate in isolation: a request goes in, and either the service behind
//! it answers or the gate does. No socket; the TLS server's own tests hold
//! the gate to every service over the wire.

use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use bearer_token::Token;
use http_body_util::BodyExt;
use tonic::body::Body;
use tonic::codegen::http::{HeaderMap, HeaderValue, Request, Response, StatusCode};
use tonic::codegen::{Context, Poll};
use tower::{service_fn, Layer, Service, ServiceExt};

use super::BearerLayer;
use crate::{BearerVerifier, DigestVerifier, Verdict};

fn token() -> Token {
    Token::from_bytes([0x5a; 32])
}

/// What the gate answered: status, headers and the body's bytes.
type Reply = (StatusCode, HeaderMap, Vec<u8>);

/// The gate over a service that counts its calls and answers 200 with
/// `x-inner: yes`.
fn gated(
    calls: &Arc<AtomicUsize>,
) -> impl Service<Request<Body>, Response = Response<Body>, Error = Infallible> + Clone {
    let calls = Arc::clone(calls);
    BearerLayer::new(DigestVerifier::new(token().digest())).layer(service_fn(
        move |_request: Request<Body>| {
            calls.fetch_add(1, Ordering::SeqCst);
            async {
                Ok::<_, Infallible>(
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("x-inner", "yes")
                        .body(Body::empty())
                        .unwrap(),
                )
            }
        },
    ))
}

/// A call to a service's method with these `authorization` headers, in order.
fn request(authorization: &[HeaderValue]) -> Request<Body> {
    let mut request = Request::post("/probe.Probe/Echo")
        .header("content-type", "application/grpc")
        .body(Body::empty())
        .unwrap();
    for value in authorization {
        request.headers_mut().append("authorization", value.clone());
    }
    request
}

fn value(text: &str) -> HeaderValue {
    HeaderValue::from_str(text).unwrap()
}

async fn reply(
    gate: impl Service<Request<Body>, Response = Response<Body>, Error = Infallible>,
    request: Request<Body>,
) -> Reply {
    let (parts, body) = gate.oneshot(request).await.unwrap().into_parts();
    let bytes = body.collect().await.unwrap().to_bytes().to_vec();
    (parts.status, parts.headers, bytes)
}

#[tokio::test]
async fn test_the_right_bearer_reaches_the_service_and_its_answer_comes_back() {
    let calls = Arc::new(AtomicUsize::new(0));
    let (status, headers, _) = reply(
        gated(&calls),
        request(&[value(&token().to_authorization())]),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("x-inner").unwrap(), "yes");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn test_the_scheme_may_be_in_any_case() {
    let calls = Arc::new(AtomicUsize::new(0));
    for scheme in ["bearer", "BEARER", "bEaReR"] {
        let (_, headers, _) = reply(
            gated(&calls),
            request(&[value(&format!("{scheme} {}", *token().to_text()))]),
        )
        .await;
        assert_eq!(headers.get("x-inner").unwrap(), "yes", "{scheme}");
    }
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}

/// Every way a request fails to present the bearer, and what it presents.
fn refusals() -> Vec<(&'static str, Vec<HeaderValue>)> {
    let good = token().to_text().to_string();
    let mut flipped = *token().as_bytes();
    flipped[31] ^= 1;
    let one_bit_off = Token::from_bytes(flipped).to_text().to_string();
    let digest_text: String = token()
        .digest()
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    vec![
        ("no authorization", vec![]),
        (
            "another token",
            vec![value(&Token::from_bytes([0x5b; 32]).to_authorization())],
        ),
        (
            "a token one bit off",
            vec![value(&format!("Bearer {one_bit_off}"))],
        ),
        (
            "the digest in place of the token",
            vec![value(&format!("Bearer {digest_text}"))],
        ),
        ("an empty value", vec![value("")]),
        ("the scheme alone", vec![value("Bearer")]),
        ("the scheme and a space", vec![value("Bearer ")]),
        ("a token alone", vec![value(&good)]),
        ("another scheme", vec![value(&format!("Basic {good}"))]),
        ("no space", vec![value(&format!("Bearer{good}"))]),
        ("two spaces", vec![value(&format!("Bearer  {good}"))]),
        ("a trailing space", vec![value(&format!("Bearer {good} "))]),
        (
            "an uppercase token",
            vec![value(&format!("Bearer {}", good.to_uppercase()))],
        ),
        (
            "a short token",
            vec![value(&format!("Bearer {}", &good[..63]))],
        ),
        (
            "bytes that are not text",
            vec![HeaderValue::from_bytes(b"Bearer \xff\xfe").unwrap()],
        ),
        (
            "two authorization headers, both right",
            vec![
                value(&token().to_authorization()),
                value(&token().to_authorization()),
            ],
        ),
        (
            "two authorization headers, the right one first",
            vec![value(&token().to_authorization()), value("Bearer nope")],
        ),
        (
            "two authorization headers, the right one last",
            vec![value("Bearer nope"), value(&token().to_authorization())],
        ),
    ]
}

#[tokio::test]
async fn test_every_other_request_gets_one_bare_unauthenticated_and_never_reaches_the_service() {
    let calls = Arc::new(AtomicUsize::new(0));
    let (baseline_status, baseline_headers, baseline_body) =
        reply(gated(&calls), request(&[])).await;
    // A trailers-only gRPC response: HTTP 200 carrying status 16, and nothing
    // that says why: no message, no body, no challenge.
    assert_eq!(baseline_status, StatusCode::OK);
    assert_eq!(baseline_headers.get("grpc-status").unwrap(), "16");
    assert_eq!(
        baseline_headers.get("content-type").unwrap(),
        "application/grpc"
    );
    assert!(
        baseline_headers.get("grpc-message").is_none(),
        "{baseline_headers:?}"
    );
    assert!(
        baseline_headers.get("www-authenticate").is_none(),
        "{baseline_headers:?}"
    );
    assert!(baseline_headers.get("x-inner").is_none());
    assert!(baseline_body.is_empty());
    for (what, authorization) in refusals() {
        let (status, headers, body) = reply(gated(&calls), request(&authorization)).await;
        assert_eq!(
            (status, &headers, &body),
            (baseline_status, &baseline_headers, &baseline_body),
            "{what}: a refusal that differs says why"
        );
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "the service was never called"
    );
}

#[tokio::test]
async fn test_the_gate_guards_a_path_whether_or_not_a_service_answers_there() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut unknown = request(&[]);
    *unknown.uri_mut() = "/no.Such/Method".parse().unwrap();
    let (_, headers, _) = reply(gated(&calls), unknown).await;
    assert_eq!(headers.get("grpc-status").unwrap(), "16");
}

/// A service that is not ready the first time it is asked, and counts the
/// asking: a layer that does not pass readiness on is told apart by it.
#[derive(Clone)]
struct Slow(Arc<AtomicUsize>);

impl Service<Request<Body>> for Slow {
    type Response = Response<Body>;
    type Error = Infallible;
    type Future = std::future::Ready<Result<Response<Body>, Infallible>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _request: Request<Body>) -> Self::Future {
        std::future::ready(Ok(Response::new(Body::empty())))
    }
}

#[tokio::test]
async fn test_the_gate_is_ready_when_the_service_behind_it_is() {
    let polls = Arc::new(AtomicUsize::new(0));
    let mut service =
        BearerLayer::new(DigestVerifier::new(token().digest())).layer(Slow(Arc::clone(&polls)));
    service.ready().await.unwrap();
    assert_eq!(polls.load(Ordering::SeqCst), 2, "asked until it said yes");
}

/// A call to `path` with no `authorization` at all.
fn bare(path: &str) -> Request<Body> {
    Request::post(path)
        .header("content-type", "application/grpc")
        .body(Body::empty())
        .unwrap()
}

// The standard health service is open to a caller with no token: its two
// methods reach the service. Nothing else is.
#[tokio::test]
async fn test_a_health_method_without_a_token_reaches_the_service() {
    for path in [
        "/grpc.health.v1.Health/Check",
        "/grpc.health.v1.Health/Watch",
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let (status, headers, _) = reply(gated(&calls), bare(path)).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(headers.get("x-inner").unwrap(), "yes", "{path}");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "{path}");
    }
}

// What looks like the health service but is not it, and the service with no
// method, are refused like any other.
#[tokio::test]
async fn test_a_path_near_the_health_service_is_still_gated() {
    for path in [
        "/grpc.health.v1.HealthX/Check",
        "/grpc.health.v1.Health",
        "/grpc.health.v1.Healthy/Check",
        "/x/grpc.health.v1.Health/Check",
        "/grpc.health.v1.Health//Check",
        "/GRPC.health.v1.Health/Check",
        "/probe.Probe/Echo",
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let (status, _, _) = reply(gated(&calls), bare(path)).await;
        assert_eq!(
            status,
            StatusCode::OK,
            "{path}: a trailers-only gRPC answer"
        );
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "{path}: it did not reach the service"
        );
    }
}

/// What a custom verifier admits: the identity it put in the request's
/// extensions, for a downstream service to read.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Caller(String);

/// Admits the bearer `"run-7.secret"` as `Caller("runner run-7")`, and
/// counts what it was asked.
struct ByRun(Arc<std::sync::Mutex<Vec<String>>>);

impl BearerVerifier for ByRun {
    fn verify<'a>(&'a self, bearer: &'a str) -> crate::Judging<'a> {
        self.0.lock().unwrap().push(bearer.to_string());
        Box::pin(async move {
            if bearer == "run-7.secret" {
                let mut extensions = tonic::codegen::http::Extensions::new();
                extensions.insert(Caller("runner run-7".to_string()));
                Verdict::Admit(extensions)
            } else {
                Verdict::Refuse
            }
        })
    }
}

/// The custom gate over a service that answers with the `Caller` it finds in
/// the request's extensions as `x-caller`, and counts its calls.
fn gated_by_run(
    asked: &Arc<std::sync::Mutex<Vec<String>>>,
    calls: &Arc<AtomicUsize>,
) -> impl Service<Request<Body>, Response = Response<Body>, Error = Infallible> + Clone {
    let calls = Arc::clone(calls);
    BearerLayer::new(ByRun(Arc::clone(asked))).layer(service_fn(move |request: Request<Body>| {
        calls.fetch_add(1, Ordering::SeqCst);
        let caller = request
            .extensions()
            .get::<Caller>()
            .map_or("none".to_string(), |c| c.0.clone());
        async move {
            Ok::<_, Infallible>(
                Response::builder()
                    .header("x-caller", caller)
                    .body(Body::empty())
                    .unwrap(),
            )
        }
    }))
}

#[tokio::test]
async fn test_a_custom_verifiers_admission_reaches_the_service_with_its_identity() {
    let asked = Arc::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let (_, headers, _) = reply(
        gated_by_run(&asked, &calls),
        request(&[value("Bearer run-7.secret")]),
    )
    .await;
    assert_eq!(headers.get("x-caller").unwrap(), "runner run-7");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        *asked.lock().unwrap(),
        vec!["run-7.secret".to_string()],
        "the verifier is given what follows the scheme, whole"
    );
}

#[tokio::test]
async fn test_a_custom_verifiers_refusal_is_the_same_bare_unauthenticated() {
    let asked = Arc::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let (baseline_status, baseline_headers, baseline_body) =
        reply(gated_by_run(&asked, &calls), request(&[])).await;
    assert_eq!(baseline_headers.get("grpc-status").unwrap(), "16");
    assert!(baseline_headers.get("grpc-message").is_none());
    assert!(baseline_headers.get("x-caller").is_none());
    assert!(baseline_body.is_empty());
    for presented in [
        vec![value("Bearer run-8.secret")],
        vec![value("Basic run-7.secret")],
        vec![value("Bearer run-7.secret"), value("Bearer run-7.secret")],
    ] {
        let (status, headers, body) =
            reply(gated_by_run(&asked, &calls), request(&presented)).await;
        assert_eq!(
            (status, &headers, &body),
            (baseline_status, &baseline_headers, &baseline_body)
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        *asked.lock().unwrap(),
        vec!["run-8.secret".to_string()],
        "only a single Bearer header is put to the verifier"
    );
}

#[tokio::test]
async fn test_a_health_method_is_open_and_never_put_to_a_custom_verifier() {
    let asked = Arc::default();
    let calls = Arc::new(AtomicUsize::new(0));
    let (_, headers, _) = reply(
        gated_by_run(&asked, &calls),
        bare("/grpc.health.v1.Health/Check"),
    )
    .await;
    assert_eq!(headers.get("x-caller").unwrap(), "none");
    assert!(asked.lock().unwrap().is_empty());
}
