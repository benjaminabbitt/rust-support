//! A diagnostic's args as JSON, a nested cause as its code, args and message,
//! a list as an array of such causes, in order.

use coded_diagnostic::{Arg, Diagnostic};
use serde::ser::{SerializeMap, Serializer};
use serde::Serialize;

use crate::Catalog;

/// A nested cause as JSON, its fields in this order:
///
/// ```json
/// {"code": "demo-application-gave-up",
///  "args": {"attempts": 10, "error": {"code": "...", "args": {}, "message": "..."}},
///  "message": "gave up after 10 attempts: ..."}
/// ```
///
/// `args` keeps the diagnostic's own order and is `{}` when it has none; a
/// nested cause is a `Cause` in its turn, and a list an array of them in
/// its order.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct Cause {
    code: String,
    args: Args,
    message: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Args(Vec<(String, Value)>);

#[derive(Serialize, Clone, Debug)]
#[serde(untagged)]
enum Value {
    Int(i64),
    Uint(u64),
    Str(String),
    Nested(Box<Cause>),
    List(Vec<Cause>),
}

impl Cause {
    pub(crate) fn of(catalog: &Catalog, d: &dyn Diagnostic) -> Cause {
        Cause {
            code: d.code().to_string(),
            args: args_of(catalog, d),
            message: catalog.message(d),
        }
    }
}

/// `d`'s args in its own order, a nested cause a [`Cause`], a list of
/// errors an array of them.
pub(crate) fn args_of(catalog: &Catalog, d: &dyn Diagnostic) -> Args {
    let args = d
        .args()
        .into_iter()
        .map(|(name, arg)| {
            let value = match arg {
                Arg::Int(n) => Value::Int(n),
                Arg::Uint(n) => Value::Uint(n),
                Arg::Str(s) => Value::Str(s),
                Arg::Nested(cause) => Value::Nested(Box::new(Cause::of(catalog, &*cause))),
                Arg::List(errors) => Value::List(
                    errors
                        .iter()
                        .map(|error| Cause::of(catalog, &**error))
                        .collect(),
                ),
            };
            (name.to_string(), value)
        })
        .collect();
    Args(args)
}

impl Serialize for Args {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in &self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

#[cfg(test)]
#[path = "args.test.rs"]
mod tests;
