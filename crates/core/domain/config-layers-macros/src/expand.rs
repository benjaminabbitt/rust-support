//! The expansion of `path!`, on `proc_macro2` tokens so it can be tested
//! without the compiler's own token types.
//!
//! The literal is read by doc-path's lexer, as written, holes and all: a
//! `{}` or `{name}` has none of the characters that end a bare key, so it
//! is one bare key, and every byte a refusal names is a byte of the
//! literal's text. Only a whole bare key can be a hole.

use doc_path::{Lexeme, Token};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Expr, Ident, LitStr, Token as Tok};

/// A `{` with no `}` after it, or a `}` alone (`{{` and `}}` are braces).
pub const UNMATCHED_BRACE: &str =
    "config-layers-macros-unmatched-brace: a brace is written {{ or }} unless it opens or closes a hole";
/// A hole that is neither `{}` nor `{identifier}`.
pub const BAD_HOLE: &str =
    "config-layers-macros-bad-hole: a hole is {} or {name}, a variable in scope, with no format spec";
/// A hole inside a quoted key, a larger bare key, or a virtual name.
pub const HOLE_NOT_WHOLE_SEGMENT: &str =
    "config-layers-macros-hole-not-whole-segment: a hole is a whole bare key (agents.{name}), never a piece of one";
/// `{}` with no expression left to take.
pub const TOO_FEW_ARGUMENTS: &str =
    "config-layers-macros-too-few-arguments: the path has more {} holes than expressions after it";
/// An expression after the literal that no `{}` takes.
pub const UNUSED_ARGUMENT: &str =
    "config-layers-macros-unused-argument: an expression after the literal that no {} takes";
/// A `#name` whose upper-cased name is no identifier to find a const by.
pub const BAD_OVERLAY_NAME: &str =
    "config-layers-macros-bad-overlay-name: #name is the const NAME in scope, so the name must be an identifier";
/// A `#` with no name.
pub const EMPTY_VIRTUAL: &str =
    "config-layers-macros-empty-virtual: a virtual segment is #name; a key that starts with # is written quoted";

/// `message`, and the byte of the literal's text it is at.
pub fn located(message: &str, at: usize) -> String {
    format!("{message} at={at}")
}

/// What `path!` is given: the literal, then the expressions `{}` take.
struct Input {
    lit: LitStr,
    positional: Vec<Expr>,
}

impl Parse for Input {
    fn parse(input: ParseStream<'_>) -> syn::Result<Input> {
        let lit = input.parse()?;
        let mut positional = Vec::new();
        if input.parse::<Option<Tok![,]>>()?.is_some() {
            positional = Punctuated::<Expr, Tok![,]>::parse_terminated(input)?
                .into_iter()
                .collect();
        }
        Ok(Input { lit, positional })
    }
}

/// A key's text: a hole, or the key.
enum Class {
    /// `{}`: the next expression.
    Next,
    /// `{name}`: the variable `name`.
    Named(String),
    Text(String),
}

/// What the key `text`, written at byte `at`, is: braces are holes only in a
/// whole bare key, and `{{` and `}}` are braces anywhere.
fn classify(text: &str, quoted: bool, at: usize, span: Span) -> syn::Result<Class> {
    let err = |message: &str| syn::Error::new(span, located(message, at));
    if !quoted && text.len() >= 2 && text.starts_with('{') && text.ends_with('}') {
        let inner = &text[1..text.len() - 1];
        if !inner.contains(['{', '}']) {
            return match inner {
                "" => Ok(Class::Next),
                name if syn::parse_str::<Ident>(name).is_ok() => Ok(Class::Named(name.into())),
                _ => Err(err(BAD_HOLE)),
            };
        }
    }
    let mut out = String::new();
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match (c, chars.peek().map(|&(_, n)| n)) {
            ('{', Some('{')) | ('}', Some('}')) => {
                chars.next();
                out.push(c);
            }
            ('{' | '}', _) => {
                let closes = c == '{' && text[i..].contains('}');
                return Err(err(if closes {
                    HOLE_NOT_WHOLE_SEGMENT
                } else {
                    UNMATCHED_BRACE
                }));
            }
            _ => out.push(c),
        }
    }
    Ok(Class::Text(out))
}

/// The tokens `path!(input)` expands to.
///
/// # Errors
/// A [`syn::Error`] the compiler reports at the macro's call.
pub fn path(input: TokenStream) -> syn::Result<TokenStream> {
    let Input { lit, positional } = syn::parse2(input)?;
    let span = lit.span();
    let tokens = doc_path::lex(&lit.value()).map_err(|e| syn::Error::new(span, e))?;
    let mut positional = positional.into_iter();
    let mut calls = Vec::new();
    for token in &tokens {
        calls.push(call(token, &mut positional, span)?);
    }
    if positional.next().is_some() {
        return Err(syn::Error::new(span, located(UNUSED_ARGUMENT, 0)));
    }
    Ok(quote!(::config_layers::Path::root() #(#calls)*))
}

/// The builder call for one segment.
fn call(
    token: &Token,
    positional: &mut impl Iterator<Item = Expr>,
    span: Span,
) -> syn::Result<TokenStream> {
    let at = token.at;
    let err = |message: &str| syn::Error::new(span, located(message, at));
    let (text, quoted) = match &token.lexeme {
        Lexeme::Index(n) => return Ok(quote!(.index(#n))),
        Lexeme::Quoted(text) => (text, true),
        Lexeme::Bare(text) => (text, false),
    };
    if !quoted && text == "*" {
        return Ok(quote!(.wildcard()));
    }
    if let (false, Some(name)) = (quoted, text.strip_prefix('#')) {
        return overlay(name, span, at);
    }
    match classify(text, quoted, at, span)? {
        Class::Text(key) => Ok(quote!(.key(#key))),
        Class::Named(name) => {
            let ident = Ident::new(&name, span);
            Ok(quote!(.key(&#ident)))
        }
        Class::Next => {
            let expr = positional.next().ok_or_else(|| err(TOO_FEW_ARGUMENTS))?;
            Ok(quote!(.key(&(#expr))))
        }
    }
}

/// The call for the virtual segment `#name`: the const `NAME` in scope.
fn overlay(name: &str, span: Span, at: usize) -> syn::Result<TokenStream> {
    let err = |message: &str| syn::Error::new(span, located(message, at));
    if name.is_empty() {
        return Err(err(EMPTY_VIRTUAL));
    }
    if name.contains(['{', '}']) {
        return Err(err(HOLE_NOT_WHOLE_SEGMENT));
    }
    if name == "used" {
        return Ok(quote!(.overlay(::config_layers::USED)));
    }
    let upper = syn::parse_str::<Ident>(&name.to_uppercase()).map_err(|_| err(BAD_OVERLAY_NAME))?;
    let ident = Ident::new(&upper.to_string(), span);
    Ok(quote!(.overlay(#ident)))
}

#[cfg(test)]
#[path = "expand.test.rs"]
mod tests;
