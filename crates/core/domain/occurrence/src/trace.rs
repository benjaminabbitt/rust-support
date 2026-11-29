//! [`Trace`]: this process's place in a trace, started or inherited from
//! the `TRACEPARENT` and `TRACESTATE` its parent process passed.

use crate::{Mint, OccurrenceError, SpanId, TraceFlags, TraceId, TraceParent};

/// The environment variable that carries the traceparent.
const TRACEPARENT: &str = "TRACEPARENT";
/// The environment variable that carries the tracestate.
const TRACESTATE: &str = "TRACESTATE";

/// A process's span: its trace, its own id, the span that started it (if
/// any), the flags, and the tracestate as received.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Trace {
    trace_id: TraceId,
    span_id: SpanId,
    parent_id: Option<SpanId>,
    flags: TraceFlags,
    tracestate: Option<String>,
}

/// What [`Trace::inherit`] made, and what it set aside.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Inherited {
    /// The trace to run under.
    pub trace: Trace,
    /// Why the header offered was not used: `Some` when the trace restarted
    /// for an invalid traceparent, `None` when it continued or none was
    /// offered.
    pub ignored: Option<OccurrenceError>,
}

impl Trace {
    /// A new trace: its ids from `mint`, no parent, flagged random (the
    /// trace id is).
    pub fn root(mint: &dyn Mint) -> Self {
        Self {
            trace_id: mint.trace_id(),
            span_id: mint.span_id(),
            parent_id: None,
            flags: TraceFlags::RANDOM,
            tracestate: None,
        }
    }

    /// Continues the trace of `traceparent` (the environment's
    /// `TRACEPARENT`) with a span of its own from `mint`, keeping the trace
    /// id, the flags and, unchanged, the `tracestate`. No header starts a
    /// root trace; an invalid one does too, naming the reason in
    /// `ignored`, and the tracestate that came with it is dropped.
    pub fn inherit(
        traceparent: Option<&str>,
        tracestate: Option<&str>,
        mint: &dyn Mint,
    ) -> Inherited {
        let Some(header) = traceparent else {
            return Inherited {
                trace: Self::root(mint),
                ignored: None,
            };
        };
        match TraceParent::parse(header) {
            Ok(parent) => Inherited {
                trace: Self {
                    trace_id: parent.trace_id,
                    span_id: mint.span_id(),
                    parent_id: Some(parent.parent_id),
                    flags: parent.flags,
                    tracestate: tracestate.filter(|s| !s.is_empty()).map(String::from),
                },
                ignored: None,
            },
            Err(why) => Inherited {
                trace: Self::root(mint),
                ignored: Some(why),
            },
        }
    }

    /// The trace's id.
    pub fn trace_id(&self) -> TraceId {
        self.trace_id
    }

    /// This process's own span.
    pub fn span_id(&self) -> SpanId {
        self.span_id
    }

    /// The span that started this one, when it was inherited.
    pub fn parent_id(&self) -> Option<SpanId> {
        self.parent_id
    }

    /// The trace's flags.
    pub fn flags(&self) -> TraceFlags {
        self.flags
    }

    /// The tracestate as received.
    pub fn tracestate(&self) -> Option<&str> {
        self.tracestate.as_deref()
    }

    /// The environment a child process is started with: `TRACEPARENT` with
    /// this span as the child's parent, and `TRACESTATE` when there is one.
    pub fn child_env(&self) -> Vec<(&'static str, String)> {
        let parent = TraceParent {
            trace_id: self.trace_id,
            parent_id: self.span_id,
            flags: self.flags,
        };
        let mut env = vec![(TRACEPARENT, parent.to_string())];
        env.extend(self.tracestate.iter().map(|s| (TRACESTATE, s.clone())));
        env
    }
}

#[cfg(test)]
#[path = "trace.test.rs"]
mod tests;
