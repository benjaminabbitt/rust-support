//! Counting the copies of the services alive.
//!
//! "Stopped" has to mean no copy of a service is left in the tower stack: a
//! program that closes its store when a stop returns must find no request
//! path still using it. State a handler hands to a future it spawns is outside
//! this count. When the server's own future has finished, hyper's per-request workers may still hold
//! a copy of a service (they end a moment after their connection), so the
//! server counts its copies itself: each clone of the tracked service, and each
//! call in flight, holds a [`Guard`], and a stop waits for the last one.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use tokio::sync::Notify;
use tonic::body::Body;
use tonic::codegen::http::{Request, Response};
use tonic::codegen::{Context, Poll, Service};

/// How many guards are alive, and the wait for none.
#[derive(Default)]
pub(crate) struct Live {
    count: AtomicUsize,
    none: Notify,
}

impl Live {
    /// Returns once no guard is alive.
    pub(crate) async fn until_none(&self) {
        loop {
            let notified = self.none.notified();
            tokio::pin!(notified);
            // Registered before the count is read, so a guard dropped between
            // the read and the wait still wakes this.
            notified.as_mut().enable();
            if self.count.load(Ordering::SeqCst) == 0 {
                return;
            }
            notified.await;
        }
    }
}

/// One copy alive.
pub(crate) struct Guard(Arc<Live>);

impl Guard {
    pub(crate) fn new(live: &Arc<Live>) -> Guard {
        live.count.fetch_add(1, Ordering::SeqCst);
        Guard(Arc::clone(live))
    }
}

impl Clone for Guard {
    fn clone(&self) -> Guard {
        Guard::new(&self.0)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.0.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.none.notify_waiters();
        }
    }
}

/// The layer that tracks the service it wraps.
#[derive(Clone)]
pub(crate) struct TrackLayer(pub(crate) Arc<Live>);

impl<S> tower::Layer<S> for TrackLayer {
    type Service = Tracked<S>;

    fn layer(&self, inner: S) -> Tracked<S> {
        Tracked {
            inner,
            _guard: Guard::new(&self.0),
        }
    }
}

/// A service whose every clone, and every call in flight, is counted. The
/// guard is the last field: a copy of the service is released before it is
/// no longer counted.
#[derive(Clone)]
pub(crate) struct Tracked<S> {
    inner: S,
    _guard: Guard,
}

/// A call in flight, counted until it is dropped (its future first).
pub(crate) struct Guarded<F> {
    future: Pin<Box<F>>,
    _guard: Guard,
}

impl<F: Future> Future for Guarded<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        self.future.as_mut().poll(cx)
    }
}

impl<S> Service<Request<Body>> for Tracked<S>
where
    S: Service<Request<Body>, Response = Response<Body>> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Send + 'static,
{
    type Response = Response<Body>;
    type Error = S::Error;
    type Future = Guarded<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Guarded<S::Future> {
        Guarded {
            future: Box::pin(self.inner.call(request)),
            _guard: self._guard.clone(),
        }
    }
}

#[cfg(test)]
#[path = "track.test.rs"]
mod tests;
