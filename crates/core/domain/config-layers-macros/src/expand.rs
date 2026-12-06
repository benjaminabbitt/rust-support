//! The expansion of `path!`, on `proc_macro2` tokens so it can be tested
//! without the compiler's own token types.
//!
//! The literal's `{}` and `{name}` holes are each swapped for one private-use
//! character, so doc-path's own parser reads the rest of the path; a hole
//! must come out of that parse as a whole key, which is then the captured
//! value, never parsed.

use doc_path::{DocPath, Segment};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, LitStr, Token};

/// A `{` with no `}` after it, or a `}` alone (`{{` and `}}` are braces).
pub const UNMATCHED_BRACE: &str =
    "config-layers-macros-unmatched-brace: a brace is written {{ or }} unless it opens or closes a hole";
/// A hole that is neither `{}` nor `{identifier}`.
pub const BAD_HOLE: &str =
    "config-layers-macros-bad-hole: a hole is {} or {name}, a variable in scope, with no format spec";
/// A hole inside a bare or quoted key, or in a virtual name.
pub const HOLE_NOT_WHOLE_SEGMENT: &str =
    "config-layers-macros-hole-not-whole-segment: a hole is a whole key (agents.{name}), never a piece of one";
/// `{}` with no expression left to take.
pub const TOO_FEW_ARGUMENTS: &str =
    "config-layers-macros-too-few-arguments: the path has more {} holes than expressions after it";
/// An expression after the literal that no `{}` takes.
pub const UNUSED_ARGUMENT: &str =
    "config-layers-macros-unused-argument: an expression after the literal that no {} takes";
/// A `#name` whose upper-cased name is no identifier to find a const by.
pub const BAD_OVERLAY_NAME: &str =
    "config-layers-macros-bad-overlay-name: #name is the const NAME in scope, so the name must be an identifier";
/// A literal that already holds a character the holes are marked with.
pub const RESERVED_CHARACTER: &str =
    "config-layers-macros-reserved-character: the private-use characters U+E000 to U+F8FF are reserved";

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

/// A hole of the literal.
enum Hole {
    /// `{}`: the next expression.
    Next,
    /// `{name}`: the variable `name`.
    Named(String),
}

/// The marker standing for hole `n` while doc-path reads the path.
fn marker(n: usize) -> char {
    char::from_u32(0xE000 + u32::try_from(n).unwrap_or(0)).unwrap_or('\u{E000}')
}

fn is_marker(c: char) -> bool {
    ('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// The literal's text with each hole swapped for its marker, and the holes.
fn holes(text: &str, span: Span) -> syn::Result<(String, Vec<Hole>)> {
    let err = |message: &str| syn::Error::new(span, message);
    if text.chars().any(is_marker) {
        return Err(err(RESERVED_CHARACTER));
    }
    let mut out = String::new();
    let mut holes = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('{', Some('{')) | ('}', Some('}')) => {
                chars.next();
                out.push(c);
            }
            ('{', _) => {
                let mut inner = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(n) => inner.push(n),
                        None => return Err(err(UNMATCHED_BRACE)),
                    }
                }
                let hole = if inner.is_empty() {
                    Hole::Next
                } else if syn::parse_str::<Ident>(&inner).is_ok() {
                    Hole::Named(inner)
                } else {
                    return Err(err(BAD_HOLE));
                };
                out.push(marker(holes.len()));
                holes.push(hole);
            }
            ('}', _) => return Err(err(UNMATCHED_BRACE)),
            _ => out.push(c),
        }
    }
    Ok((out, holes))
}

/// The tokens `path!(input)` expands to.
///
/// # Errors
/// A [`syn::Error`] the compiler reports at the macro's call.
pub fn path(input: TokenStream) -> syn::Result<TokenStream> {
    let Input { lit, positional } = syn::parse2(input)?;
    let span = lit.span();
    let (text, holes) = holes(&lit.value(), span)?;
    let doc_path = DocPath::parse(&text).map_err(|e| syn::Error::new(span, e))?;
    let mut positional = positional.into_iter();
    let mut calls = Vec::new();
    for segment in doc_path.segments() {
        calls.push(call(segment, &holes, &mut positional, span)?);
    }
    if positional.next().is_some() {
        return Err(syn::Error::new(span, UNUSED_ARGUMENT));
    }
    Ok(quote!(::config_layers::Path::root() #(#calls)*))
}

/// The builder call for one segment.
fn call(
    segment: &Segment,
    holes: &[Hole],
    positional: &mut impl Iterator<Item = Expr>,
    span: Span,
) -> syn::Result<TokenStream> {
    let err = |message: &str| syn::Error::new(span, message);
    match segment {
        Segment::Index(n) => Ok(quote!(.index(#n))),
        Segment::Key(key) if key.chars().any(is_marker) => {
            let mut chars = key.chars();
            let (Some(only), None) = (chars.next(), chars.next()) else {
                return Err(err(HOLE_NOT_WHOLE_SEGMENT));
            };
            let n = u32::from(only) - 0xE000;
            match &holes[n as usize] {
                Hole::Named(name) => {
                    let ident = Ident::new(name, span);
                    Ok(quote!(.key(&#ident)))
                }
                Hole::Next => {
                    let expr = positional.next().ok_or_else(|| err(TOO_FEW_ARGUMENTS))?;
                    Ok(quote!(.key(&(#expr))))
                }
            }
        }
        Segment::Key(key) => Ok(quote!(.key(#key))),
        Segment::Virtual(name) if name.chars().any(is_marker) => Err(err(HOLE_NOT_WHOLE_SEGMENT)),
        Segment::Virtual(name) if name == "used" => Ok(quote!(.overlay(::config_layers::USED))),
        Segment::Virtual(name) => {
            let ident =
                syn::parse_str::<Ident>(&name.to_uppercase()).map_err(|_| err(BAD_OVERLAY_NAME))?;
            let ident = Ident::new(&ident.to_string(), span);
            Ok(quote!(.overlay(#ident)))
        }
    }
}

#[cfg(test)]
#[path = "expand.test.rs"]
mod tests;
