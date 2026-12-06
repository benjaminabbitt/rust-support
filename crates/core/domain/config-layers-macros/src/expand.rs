//! The expansion of `path!`, on `proc_macro2` tokens so it can be tested
//! without the compiler's own token types.

use doc_path::DocPath;
use proc_macro2::TokenStream;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, LitStr, Token};

/// What `path!` is given: the literal, then the expressions `{}` take.
struct Input {
    lit: LitStr,
    positional: Vec<Expr>,
}

impl Parse for Input {
    fn parse(input: ParseStream<'_>) -> syn::Result<Input> {
        let lit = input.parse()?;
        let mut positional = Vec::new();
        if input.parse::<Option<Token![,]>>()?.is_some() {
            positional = Punctuated::<Expr, Token![,]>::parse_terminated(input)?
                .into_iter()
                .collect();
        }
        Ok(Input { lit, positional })
    }
}

/// The tokens `path!(input)` expands to.
///
/// # Errors
/// A [`syn::Error`] the compiler reports at the macro's call.
pub fn path(input: TokenStream) -> syn::Result<TokenStream> {
    let Input { lit, positional } = syn::parse2(input)?;
    DocPath::parse(&lit.value()).map_err(|e| syn::Error::new(lit.span(), e))?;
    let _ = positional;
    Err(syn::Error::new(lit.span(), NOT_YET))
}

/// What the skeleton says for a path that parses.
pub const NOT_YET: &str = "config-layers-macros: path! is not expanded yet";

#[cfg(test)]
#[path = "expand.test.rs"]
mod tests;
