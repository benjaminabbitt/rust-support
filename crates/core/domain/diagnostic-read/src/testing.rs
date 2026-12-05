//! What the tests share: lines as the writers write them, as literals.

use serde_json::Value;

/// A current line, as presentation's writer writes one (compact).
pub(crate) const CURRENT: &str = concat!(
    r#"{"tidemark":1,"source":"demo","message":"it broke at /db","code":"demo-broke","#,
    r#""severity_text":"ERROR","tags":[],"children":[{"message":"mend /db","code":null,"#,
    r#""severity_text":"INFO","children":[],"rendered":null}],"#,
    r#""rendered":"demo: error: it broke at /db\n  note: mend /db\n","#,
    r#""ext":{"tidemark":1,"args":{"path":"/db"}}}"#
);

/// A failure of the shape before the line, pretty-printed as it was written.
pub(crate) const FAILURE: &str = "{\n  \"code\": \"demo-broke\",\n  \"args\": {\n    \"path\": \"/db\"\n  },\n  \"message\": \"it broke at /db\",\n  \"fix\": \"mend /db\"\n}\n";

pub(crate) fn current_value() -> Value {
    serde_json::from_str(CURRENT).expect("one json line")
}
