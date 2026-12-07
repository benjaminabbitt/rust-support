//! The record: what an instance advertises, and its codec.

use std::collections::BTreeMap;

use bearer_token::Token;

use crate::{Dial, PublicCert};

/// The record's own format: the `format` field of its JSON.
pub const FORMAT: u32 = 1;

/// The consumer's own fields of a record: names and values, both text. A
/// consumer encodes whatever it keeps (a version stamp, a home directory)
/// as text of its own.
pub type Fields = BTreeMap<String, String>;

/// A consumer's codec for the fields it keeps in a record beside the core
/// ones.
pub trait RecordExtra: Sized {
    /// The fields this consumer's part of the record is written as.
    fn to_fields(&self) -> Fields;

    /// The consumer's part of a record read from `fields`, or none when they
    /// are not one it accepts (a field missing, a value it cannot read): the
    /// whole record then reads as none.
    fn from_fields(fields: &Fields) -> Option<Self>;
}

/// No fields of the consumer's own: writes none, accepts any.
impl RecordExtra for () {
    // `Fields::new()` and `Default::default()` are the same empty map: the
    // mutant that returns the default is this function.
    #[cfg_attr(test, mutants::skip)]
    fn to_fields(&self) -> Fields {
        Fields::new()
    }

    fn from_fields(_fields: &Fields) -> Option<()> {
        Some(())
    }
}

/// What a serving instance advertises: how a client finds it, trusts it and
/// is admitted. Its `Debug` withholds the bearer.
#[derive(Clone, PartialEq, Eq)]
pub struct Record<X = ()> {
    /// The instance's process id.
    pub pid: u32,
    /// Where it serves.
    pub endpoint: Dial,
    /// The certificate it presents: a client's sole trust root.
    pub cert: PublicCert,
    /// The bearer a client presents.
    pub bearer: Token,
    /// The consumer's own fields.
    pub extra: X,
}

impl<X: RecordExtra> Record<X> {
    /// The record's bytes: one compact JSON object, its keys in a fixed
    /// order, `{"format":1,"pid":..,"endpoint":"https://..","cert":"<base64
    /// DER>","bearer":"<64 hex>","extra":{..}}`, the consumer's fields
    /// (sorted by name) under `extra`.
    pub fn encode(&self) -> Vec<u8> {
        #[derive(serde::Serialize)]
        struct Wire<'a> {
            format: u32,
            pid: u32,
            endpoint: String,
            cert: String,
            bearer: &'a str,
            extra: &'a Fields,
        }
        let extra = self.extra.to_fields();
        let bearer = self.bearer.to_text();
        serde_json::to_vec(&Wire {
            format: FORMAT,
            pid: self.pid,
            endpoint: self.endpoint.url(),
            cert: self.cert.to_base64(),
            bearer: &bearer,
            extra: &extra,
        })
        .unwrap()
    }

    /// The record `bytes` hold, or none when they hold none: not UTF-8, not
    /// the JSON object, another [`FORMAT`], a core field missing or not
    /// valid (an endpoint that is not one, an empty or garbled certificate,
    /// a bearer that is not 64 hex), a field of `extra` that is not text, or
    /// fields the consumer's codec refuses. Bytes cut off anywhere read as
    /// none.
    pub fn decode(bytes: &[u8]) -> Option<Record<X>> {
        #[derive(serde::Deserialize)]
        struct Wire {
            format: u32,
            pid: u32,
            endpoint: String,
            cert: String,
            bearer: String,
            #[serde(default)]
            extra: Fields,
        }
        let wire: Wire = serde_json::from_slice(bytes).ok()?;
        if wire.format != FORMAT {
            return None;
        }
        Some(Record {
            pid: wire.pid,
            endpoint: crate::parse_endpoint(&wire.endpoint).ok()?,
            cert: PublicCert::from_base64(&wire.cert).ok()?,
            bearer: Token::from_text(&wire.bearer).ok()?,
            extra: X::from_fields(&wire.extra)?,
        })
    }
}

impl<X: std::fmt::Debug> std::fmt::Debug for Record<X> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Record")
            .field("pid", &self.pid)
            .field("endpoint", &self.endpoint)
            .field("cert", &self.cert)
            .field("bearer", &"<redacted>")
            .field("extra", &self.extra)
            .finish()
    }
}

#[cfg(test)]
#[path = "record.test.rs"]
mod tests;
