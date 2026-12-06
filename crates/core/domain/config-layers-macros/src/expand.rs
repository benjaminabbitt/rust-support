//! The expansion of `path!`, on `proc_macro2` tokens so it can be tested
//! without the compiler's own token types.

use proc_macro2::TokenStream;

/// The tokens `path!(input)` expands to.
///
/// # Errors
/// A [`syn::Error`] the compiler reports at the macro's call.
pub fn path(input: TokenStream) -> syn::Result<TokenStream> {
    Err(syn::Error::new_spanned(input, NOT_YET))
}

/// What the skeleton says for every input.
pub const NOT_YET: &str = "config-layers-macros: path! is not expanded yet";

#[cfg(test)]
#[path = "expand.test.rs"]
mod tests;
