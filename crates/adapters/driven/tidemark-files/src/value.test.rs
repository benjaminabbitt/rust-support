use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{to_value, Value};
use crate::{DocPath, FilesError};

fn s(text: &str) -> Value {
    Value::Str(text.into())
}

#[derive(Serialize)]
enum Shape {
    Dot,
    Circle(u8),
    Pair(u8, u8),
    Rect { w: u8 },
}

#[derive(Serialize)]
struct Unit;

#[derive(Serialize)]
struct Wrapper(u8);

#[derive(Serialize)]
struct Tuple(u8, bool);

#[derive(Serialize)]
struct Doc {
    on: bool,
    small: i8,
    count: u32,
    big: u64,
    huge: u128,
    neg: i128,
    ratio: f32,
    exact: f64,
    letter: char,
    name: String,
    none: Option<u8>,
    some: Option<u8>,
    unit: (),
    unit_struct: Unit,
    wrapped: Wrapper,
    tuple: Tuple,
    pair: (i16, u16),
    shapes: Vec<Shape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skipped: Option<u8>,
    #[serde(with = "bytes")]
    raw: Vec<u8>,
}

mod bytes {
    pub fn serialize<S: serde::Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(v)
    }
}

#[test]
fn every_scalar_keeps_its_kind_and_every_mapping_its_order() {
    let doc = Doc {
        on: true,
        small: -3,
        count: 7,
        big: u64::MAX,
        huge: 5,
        neg: -5,
        ratio: 0.1,
        exact: 0.5,
        letter: 'x',
        name: "no".into(),
        none: None,
        some: Some(2),
        unit: (),
        unit_struct: Unit,
        wrapped: Wrapper(4),
        tuple: Tuple(1, false),
        pair: (-1, 1),
        shapes: vec![
            Shape::Dot,
            Shape::Circle(2),
            Shape::Pair(1, 2),
            Shape::Rect { w: 3 },
        ],
        skipped: None,
        raw: vec![1, 2],
    };
    let map = |entries: Vec<(&str, Value)>| {
        Value::Map(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    };
    assert_eq!(
        to_value(&doc).unwrap(),
        map(vec![
            ("on", Value::Bool(true)),
            ("small", Value::Int(-3)),
            ("count", Value::Int(7)),
            ("big", Value::UInt(u64::MAX)),
            ("huge", Value::Int(5)),
            ("neg", Value::Int(-5)),
            ("ratio", Value::Float(0.1)),
            ("exact", Value::Float(0.5)),
            ("letter", s("x")),
            ("name", s("no")),
            ("none", Value::Null),
            ("some", Value::Int(2)),
            ("unit", Value::Null),
            ("unit_struct", Value::Null),
            ("wrapped", Value::Int(4)),
            ("tuple", Value::Seq(vec![Value::Int(1), Value::Bool(false)])),
            ("pair", Value::Seq(vec![Value::Int(-1), Value::Int(1)])),
            (
                "shapes",
                Value::Seq(vec![
                    s("Dot"),
                    map(vec![("Circle", Value::Int(2))]),
                    map(vec![(
                        "Pair",
                        Value::Seq(vec![Value::Int(1), Value::Int(2)])
                    )]),
                    map(vec![("Rect", map(vec![("w", Value::Int(3))]))]),
                ])
            ),
            ("raw", Value::Seq(vec![Value::Int(1), Value::Int(2)])),
        ])
    );
}

#[test]
fn an_integer_beyond_64_bits_is_refused() {
    assert!(matches!(
        to_value(&u128::MAX),
        Err(FilesError::Encode { .. })
    ));
    assert!(matches!(
        to_value(&i128::MIN),
        Err(FilesError::Encode { .. })
    ));
    assert_eq!(to_value(&(u128::from(u64::MAX))), Ok(Value::UInt(u64::MAX)));
}

#[test]
fn a_mapping_key_is_text_and_only_once() {
    let mut numbered = BTreeMap::new();
    numbered.insert(1, "a");
    numbered.insert(2, "b");
    assert_eq!(
        to_value(&numbered).unwrap(),
        Value::Map(vec![("1".into(), s("a")), ("2".into(), s("b"))])
    );
    let mut flags = BTreeMap::new();
    flags.insert(true, 1);
    assert_eq!(
        to_value(&flags).unwrap(),
        Value::Map(vec![("true".into(), Value::Int(1))])
    );
    let mut listed = BTreeMap::new();
    listed.insert(vec![1], 1);
    assert_eq!(
        to_value(&listed),
        Err(FilesError::KeyNotScalar { found: "list" })
    );
    let mut nulled = BTreeMap::new();
    nulled.insert(None::<u8>, 1);
    assert_eq!(
        to_value(&nulled),
        Err(FilesError::KeyNotScalar { found: "null" })
    );

    struct Twice;
    impl Serialize for Twice {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            use serde::ser::SerializeMap;
            let mut map = s.serialize_map(None)?;
            map.serialize_entry("k", &1)?;
            map.serialize_entry("k", &2)?;
            map.end()
        }
    }
    assert_eq!(
        to_value(&Twice),
        Err(FilesError::DuplicateKey { key: "k".into() })
    );
}

#[test]
fn a_types_own_refusal_keeps_its_words() {
    struct Refuses;
    impl Serialize for Refuses {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("not today"))
        }
    }
    assert_eq!(
        to_value(&Refuses),
        Err(FilesError::Encode {
            ext_err_txt: "not today".into()
        })
    );
}

#[test]
fn a_tree_reads_from_any_deserializer_and_writes_back_as_itself() {
    let text =
        r#"{"a": [1, -2, 1.5, "x", true, null], "big": 18446744073709551615, "b": {"c": {}}}"#;
    let tree: Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        tree,
        Value::Map(vec![
            (
                "a".into(),
                Value::Seq(vec![
                    Value::Int(1),
                    Value::Int(-2),
                    Value::Float(1.5),
                    s("x"),
                    Value::Bool(true),
                    Value::Null
                ])
            ),
            ("big".into(), Value::UInt(u64::MAX)),
            (
                "b".into(),
                Value::Map(vec![("c".into(), Value::Map(Vec::new()))])
            ),
        ])
    );
    let again: Value = serde_json::from_str(&serde_json::to_string(&tree).unwrap()).unwrap();
    assert_eq!(again, tree);
    assert!(serde_json::from_str::<Value>(r#"{"a": 1, "a": 2}"#).is_err());
    #[derive(Deserialize, PartialEq, Debug)]
    struct Holds(Value);
    assert_eq!(
        serde_json::from_str::<Holds>("3").unwrap(),
        Holds(Value::Int(3))
    );
    let some: Option<Value> = serde_json::from_str("4").unwrap();
    assert_eq!(some, Some(Value::Int(4)));
}

#[test]
fn a_value_is_found_by_its_path() {
    let tree: Value = serde_json::from_str(r#"{"a": {"b": [10, {"c": "x"}]}}"#).unwrap();
    let at = |p: &str| tree.get(&DocPath::parse(p).unwrap());
    assert_eq!(at("a.b[0]"), Some(&Value::Int(10)));
    assert_eq!(at("a.b[1].c"), Some(&s("x")));
    assert_eq!(at(""), Some(&tree));
    assert_eq!(at("a.b[2]"), None);
    assert_eq!(at("a.z"), None);
    assert_eq!(at("a[0]"), None);
    assert_eq!(at("a.b.c"), None);
    let mut tree = tree.clone();
    *tree.get_mut(&DocPath::parse("a.b[0]").unwrap()).unwrap() = Value::Null;
    assert_eq!(
        tree.get(&DocPath::parse("a.b[0]").unwrap()),
        Some(&Value::Null)
    );
    assert_eq!(s("x").entry("a"), None);
}

#[test]
fn the_same_document_is_numbers_by_value_and_mappings_in_any_order() {
    let tree = |t: &str| serde_json::from_str::<Value>(t).unwrap();
    assert!(tree(r#"{"a": 1, "b": [1.0]}"#).same(&tree(r#"{"b": [1], "a": 1e0}"#)));
    assert!(!tree(r#"{"a": 1}"#).same(&tree(r#"{"a": 2}"#)));
    assert!(!tree(r#"{"a": 1}"#).same(&tree(r#"{"a": 1, "b": 2}"#)));
    assert!(!tree(r#"{"a": 1, "c": 2}"#).same(&tree(r#"{"a": 1, "b": 2}"#)));
    assert!(!tree("[1, 2]").same(&tree("[1]")));
    assert!(!tree("[1, 2]").same(&tree("[1, 3]")));
    assert!(!tree("1.5").same(&tree("1")));
    assert!(!tree("1").same(&tree("\"1\"")));
    assert!(Value::UInt(u64::MAX).same(&Value::UInt(u64::MAX)));
    assert!(!Value::UInt(u64::MAX).same(&Value::Int(-1)));
    assert!(Value::Float(f64::NAN).same(&Value::Float(f64::NAN)));
    assert!(!Value::Float(f64::INFINITY).same(&Value::Int(i64::MAX)));
    assert!(!Value::Float(f64::NAN).same(&Value::Float(1.0)));
    assert!(Value::Float(-0.0).same(&Value::Int(0)));
    assert!(Value::Int(3).same(&Value::Float(3.0)));
    assert!(!Value::Int(3).same(&Value::Float(3.5)));
}

#[test]
fn a_scalar_has_text_and_a_kind() {
    assert_eq!(Value::Bool(false).text().as_deref(), Some("false"));
    assert_eq!(Value::Int(-1).text().as_deref(), Some("-1"));
    assert_eq!(
        Value::UInt(u64::MAX).text().as_deref(),
        Some("18446744073709551615")
    );
    assert_eq!(Value::Float(1.5).text().as_deref(), Some("1.5"));
    assert_eq!(s("v3").text().as_deref(), Some("v3"));
    assert_eq!(Value::Null.text(), None);
    assert_eq!(Value::Seq(Vec::new()).text(), None);
    assert_eq!(Value::Map(Vec::new()).text(), None);
    let kinds: Vec<&str> = [
        Value::Null,
        Value::Bool(true),
        Value::Int(1),
        Value::UInt(u64::MAX),
        Value::Float(1.0),
        s(""),
        Value::Seq(Vec::new()),
        Value::Map(Vec::new()),
    ]
    .iter()
    .map(Value::kind)
    .collect();
    assert_eq!(
        kinds,
        ["null", "bool", "int", "int", "float", "string", "list", "mapping"]
    );
}

#[test]
fn a_type_is_read_from_a_tree_each_scalar_as_its_kind() {
    use super::from_value;
    #[derive(Deserialize, PartialEq, Debug)]
    enum Kind {
        Plain,
        Wrapped(u8),
    }
    #[derive(Deserialize, PartialEq, Debug)]
    struct Newtype(String);
    #[derive(Deserialize, PartialEq, Debug)]
    struct Read {
        on: bool,
        n: i32,
        big: u64,
        ratio: f64,
        name: Newtype,
        none: Option<u8>,
        some: Option<u8>,
        kinds: Vec<Kind>,
    }
    let tree: Value = serde_json::from_str(
        r#"{"on": true, "n": -1, "big": 18446744073709551615, "ratio": 0.5, "name": "x",
            "none": null, "some": 3, "kinds": ["Plain", {"Wrapped": 2}]}"#,
    )
    .unwrap();
    assert_eq!(
        from_value::<Read>("demo", tree),
        Ok(Read {
            on: true,
            n: -1,
            big: u64::MAX,
            ratio: 0.5,
            name: Newtype("x".into()),
            none: None,
            some: Some(3),
            kinds: vec![Kind::Plain, Kind::Wrapped(2)],
        })
    );
    assert!(matches!(
        from_value::<String>("demo", Value::Float(1.1)),
        Err(FilesError::Parse { format, .. }) if format == "demo"
    ));
    assert!(from_value::<Kind>("demo", Value::Int(1)).is_err());
    assert!(from_value::<Kind>("demo", Value::Map(Vec::new())).is_err());
    assert_eq!(from_value::<()>("demo", Value::Null), Ok(()));
}

#[test]
fn a_two_entry_mapping_is_no_enum_and_errors_keep_their_words() {
    use super::{from_value, Fail};
    #[derive(Deserialize, PartialEq, Debug)]
    enum Kind {
        Plain,
        Wrapped(u8),
    }
    let two = Value::Map(vec![
        ("Wrapped".into(), Value::Int(2)),
        ("Plain".into(), Value::Null),
    ]);
    assert!(from_value::<Kind>("demo", two).is_err());
    assert_eq!(
        from_value::<Kind>("demo", Value::Map(vec![("Wrapped".into(), Value::Int(2))])),
        Ok(Kind::Wrapped(2))
    );
    assert_eq!(
        Fail(FilesError::DuplicateKey { key: "k".into() }).to_string(),
        "tidemark-files-duplicate-key key=k"
    );
    let bytes = serde::de::value::BytesDeserializer::<serde::de::value::Error>::new(b"x");
    let e = Value::deserialize(bytes).unwrap_err().to_string();
    assert!(e.contains("a document's value"), "{e}");
    assert!(Value::UInt(1 << 63).same(&Value::Float(9_223_372_036_854_775_808.0)));
}
