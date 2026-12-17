//! A stable id for "the same problem" across runs.

use std::fmt;

use coded_diagnostic::{Arg, Diagnostic};
use serde::{Serialize, Serializer};

/// The fingerprint of a diagnostic: `v1:` and 32 lowercase hexadecimal
/// digits, FNV-1a-128 over its code and the args its
/// [`identity`](Diagnostic::identity) names. The hashed bytes are the code,
/// then for each identity name, in the order the diagnostic declares them:
/// a NUL, the name, a NUL, one byte for the arg's kind (`i` an integer, `u`
/// an unsigned one, `s` text, `n` a nested cause, `l` a list of errors, `-`
/// an arg the diagnostic lacks) and its value (an integer in decimal, text
/// as it is, a nested cause as its code, a list its errors' codes in order,
/// each followed by a NUL, nothing for a missing arg). A diagnostic that names no
/// identity has no fingerprint.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Fingerprint(u128);

impl Fingerprint {
    /// The fingerprint of `d`, if it declares an identity.
    pub fn of(d: &dyn Diagnostic) -> Option<Fingerprint> {
        let identity = d.identity()?;
        let args = d.args();
        let mut bytes = d.code().as_bytes().to_vec();
        for name in identity {
            bytes.push(0);
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
            let (kind, value) = args
                .iter()
                .find(|(arg, _)| *arg == name)
                .map_or((b'-', String::new()), |(_, arg)| kind_and_value(arg));
            bytes.push(kind);
            bytes.extend_from_slice(value.as_bytes());
        }
        Some(Fingerprint(fnv_hash::fnv1a_128(&bytes)))
    }
}

/// The kind byte and the text of an arg, as the fingerprint hashes them.
fn kind_and_value(arg: &Arg) -> (u8, String) {
    match arg {
        Arg::Int(n) => (b'i', n.to_string()),
        Arg::Uint(n) => (b'u', n.to_string()),
        Arg::Str(text) => (b's', text.clone()),
        Arg::Nested(cause) => (b'n', cause.code().to_string()),
        Arg::List(errors) => (
            b'l',
            errors.iter().map(|e| format!("{}\0", e.code())).collect(),
        ),
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v1:{:032x}", self.0)
    }
}

impl Serialize for Fingerprint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(test)]
#[path = "fingerprint.test.rs"]
mod tests;
