//! The identity of one occurrence and the trace it belongs to, pure: no
//! clock and no randomness are read here, a [`Mint`] the caller supplies
//! makes the ids (the system's is `occurrence-mint`).
//!
//! - **An occurrence** (a program run, a request) is named by an
//!   [`OccurrenceId`], a UUID of version 7 as RFC 9562 section 5.7 lays it
//!   out: 48 bits of Unix time in milliseconds, the version nibble (7), 12
//!   random bits, the variant (binary 10), 62 random bits. Written
//!   lowercase, 8-4-4-4-12; ids made in order sort in order.
//! - **A trace** is W3C Trace Context's: a [`TraceId`] (16 bytes), a
//!   [`SpanId`] (8 bytes) and [`TraceFlags`], read from and written to a
//!   `traceparent` header by [`TraceParent`]. Level 1 sets the version
//!   `00` format and the sampled flag; Level 2 adds the random-trace-id
//!   flag (`0x02`), which a trace this crate starts carries, because its
//!   trace id is random.
//! - **A process's trace** is a [`Trace`]: [`Trace::root`] starts one,
//!   [`Trace::inherit`] continues the one a parent process passed in its
//!   environment (an invalid header restarts the trace and says why), and
//!   [`Trace::child_env`] is what a child process is started with:
//!   `TRACEPARENT` naming this span as the child's parent, and `TRACESTATE`
//!   as received. The names are the upper-case form of the keys the W3C
//!   propagator uses (`traceparent`, `tracestate`) under OpenTelemetry's
//!   environment-variable carrier rules, which choose no key of their own.
//!
//! Standards:
//! - RFC 9562, UUIDs: <https://www.rfc-editor.org/rfc/rfc9562>
//! - W3C Trace Context, Level 1: <https://www.w3.org/TR/trace-context/>
//! - W3C Trace Context, Level 2 (the random flag):
//!   <https://www.w3.org/TR/trace-context-2/>
//! - OpenTelemetry, environment variables as context propagation carriers:
//!   <https://opentelemetry.io/docs/specs/otel/context/env-carriers/>
//!
//! No OpenTelemetry crate is used: these are the formats, not an SDK.

mod error;
mod hex;
mod id;
mod mint;
mod span;
mod trace;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{OccurrenceError, DOCS, EN_US, LOCALES};
pub use id::OccurrenceId;
#[cfg(any(test, feature = "test-support"))]
pub use mint::Counting;
pub use mint::Mint;
pub use span::{SpanId, TraceFlags, TraceId, TraceParent};
pub use trace::{Inherited, Trace};
