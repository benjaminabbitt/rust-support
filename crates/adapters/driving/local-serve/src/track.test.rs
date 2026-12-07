use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use tonic::body::Body;
use tonic::codegen::http::{Request, Response};
use tonic::codegen::{Context, Poll};
use tower::{Layer, Service, ServiceExt};

use super::{Guard, Live, TrackLayer};

fn count(live: &Live) -> usize {
    live.count.load(Ordering::SeqCst)
}

/// Whether `until_none` is still waiting, told by polling it once (a pending
/// wait loses the race against a branch that is always ready).
async fn waiting(live: &Live) -> bool {
    tokio::select! {
        biased;
        () = live.until_none() => false,
        () = async {} => true,
    }
}

#[tokio::test]
async fn test_a_guard_counts_while_it_and_its_clones_live() {
    let live = Arc::new(Live::default());
    assert_eq!(count(&live), 0);
    let one = Guard::new(&live);
    let two = one.clone();
    assert_eq!(count(&live), 2);
    drop(one);
    assert_eq!(count(&live), 1);
    drop(two);
    assert_eq!(count(&live), 0);
}

#[tokio::test]
async fn test_the_wait_for_none_is_pending_while_any_guard_lives_and_ends_with_the_last() {
    let live = Arc::new(Live::default());
    assert!(!waiting(&live).await, "no guard: nothing to wait for");
    let one = Guard::new(&live);
    let two = Guard::new(&live);
    assert!(waiting(&live).await);
    drop(one);
    assert!(waiting(&live).await, "one is left");
    let wait = {
        let live = Arc::clone(&live);
        tokio::spawn(async move { live.until_none().await })
    };
    drop(two);
    wait.await.expect("woken by the last guard");
}

/// The tracked service every test here uses: one type, so one instance of the
/// wrapper's code. It is not ready the first time it is asked.
fn tracked(
    live: &Arc<Live>,
) -> impl Service<Request<Body>, Response = Response<Body>, Error = Infallible> + Clone {
    TrackLayer(Arc::clone(live)).layer(Slow(Arc::new(AtomicUsize::new(0))))
}

#[tokio::test]
async fn test_a_tracked_service_and_each_clone_of_it_is_counted() {
    let live = Arc::new(Live::default());
    let service = tracked(&live);
    assert_eq!(count(&live), 1);
    let copy = service.clone();
    assert_eq!(count(&live), 2);
    drop(copy);
    drop(service);
    assert_eq!(count(&live), 0);
}

#[tokio::test]
async fn test_a_call_in_flight_is_counted_until_its_future_is_dropped() {
    let live = Arc::new(Live::default());
    let mut service = tracked(&live);
    service.ready().await.unwrap();
    let future = service.call(Request::new(Body::empty()));
    assert_eq!(count(&live), 2, "the service and the call");
    drop(service);
    assert_eq!(count(&live), 1, "the call alone");
    let response = future.await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(count(&live), 0, "a finished call is released");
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
async fn test_a_tracked_service_is_ready_when_the_service_it_wraps_is() {
    let live = Arc::new(Live::default());
    let polls = Arc::new(AtomicUsize::new(0));
    let mut service = TrackLayer(live).layer(Slow(Arc::clone(&polls)));
    service.ready().await.unwrap();
    assert_eq!(polls.load(Ordering::SeqCst), 2, "asked until it said yes");
}
