//! The reader of the diagnostic line, pure: text or a JSON value in, what it
//! says out.
//!
//! Every rust-support tool says its diagnostics on the error stream as one
//! structured line (presentation's `Line`, stamped `tidemark`). A program
//! that reads them uses one [`Reader`], which:
//!
//! - reads the **current** line ([`Read::Current`]);
//! - reads the **unstamped shapes** the tools wrote before the line (a
//!   failure, a notice, an envelope: [`v0`]) through a tidemark migration
//!   step, so a consumer that reads them today can move one at a time;
//! - **degrades a newer line** ([`Read::Degraded`]) to a rustc-like
//!   [`View`] instead of failing, so a reader built before a breaking
//!   change still shows its message and level;
//! - keeps an application's extension (`ext.<app>`, tidemarked on its own)
//!   raw when it is newer than the application's registry, and reads it
//!   through that registry when it is not ([`Diag::extension`]).
//!
//! What is not a diagnostic at all is [`Read::Text`]: a reader of a stream
//! meets the program's other words.

mod degraded;
mod diag;
mod document;
mod extension;
mod reader;
#[cfg(test)]
mod testing;
pub mod v0;
mod versions;

pub use degraded::{Degraded, View};
pub use diag::{Diag, DiagChild, DiagExt};
pub use document::Document;
pub use extension::ExtRead;
pub use reader::{Read, Reader, Stream};
pub use versions::Versions;
