//! The `path!` macro of `config-layers`: a path into a layered
//! configuration, checked while compiling.
//!
//! ```ignore
//! use config_layers::path;
//!
//! let name = "batch";
//! path!("agents.{name}.#env")        // {name}: one whole key, the variable in scope
//! path!("agents.{}.#env", name)      // the positional form, as format! has it
//! path!("agents.*")                  // the one-segment wildcard a placement takes
//! path!("auth.#used.env")            // #used: the built-in overlay
//! ```
//!
//! - The literal is parsed WHILE COMPILING by doc-path's parser (one
//!   grammar), so a malformed path is a compile error carrying doc-path's
//!   coded error.
//! - `{name}` captures the variable `name` in the caller's scope as ONE
//!   whole key, never re-parsed: a name holding a `.` cannot split the path.
//!   It must be a whole segment (`agents.{name}`, never `agents.x{name}`).
//!   `{}` takes the next expression after the literal. `{{` and `}}` are a
//!   literal brace.
//! - `#env` is a reference to the const `ENV` in scope (the name upper-cased),
//!   so a misspelled overlay is rustc's "cannot find value" error. `#used`
//!   is `config_layers::USED`.
//!
//! The macro is `config_layers::path`; this crate is its implementation and
//! is not used on its own.

mod expand;

use proc_macro::TokenStream;

/// A [`config_layers::Path`](https://docs.rs) built from a literal; see the
/// crate's documentation.
#[proc_macro]
pub fn path(input: TokenStream) -> TokenStream {
    expand::path(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[cfg(test)]
#[path = "compile.test.rs"]
mod compile;
