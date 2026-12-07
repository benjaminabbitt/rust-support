use bearer_token::Token;
use serde_json::{json, Value};

use super::{Fields, Record, RecordExtra, FORMAT};
use crate::{Dial, PublicCert};

/// A consumer's own fields: what a daemon would keep beside the core ones.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Demo {
    stamp: String,
    home: String,
}

impl RecordExtra for Demo {
    fn to_fields(&self) -> Fields {
        Fields::from([
            ("stamp".to_string(), self.stamp.clone()),
            ("home".to_string(), self.home.clone()),
        ])
    }

    fn from_fields(fields: &Fields) -> Option<Demo> {
        let stamp = fields.get("stamp").filter(|s| !s.is_empty())?.clone();
        let home = fields.get("home").filter(|s| !s.is_empty())?.clone();
        Some(Demo { stamp, home })
    }
}

/// A consumer whose fields are named like the core ones.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Shadowing(Fields);

impl RecordExtra for Shadowing {
    fn to_fields(&self) -> Fields {
        self.0.clone()
    }

    fn from_fields(fields: &Fields) -> Option<Shadowing> {
        Some(Shadowing(fields.clone()))
    }
}

fn sample() -> Record<Demo> {
    Record {
        pid: 7,
        endpoint: Dial {
            host: "127.0.0.1".to_string(),
            port: 4242,
        },
        cert: PublicCert::from_der(vec![0x30, 0x00]).unwrap(),
        bearer: Token::from_bytes([7; 32]),
        extra: Demo {
            stamp: "v0.1.0-abc1234".to_string(),
            home: "/home/u".to_string(),
        },
    }
}

/// What `sample()` encodes to: the format a client in any language reads.
fn golden() -> String {
    format!(
        concat!(
            r#"{{"format":1,"pid":7,"endpoint":"https://127.0.0.1:4242","cert":"MAA=","#,
            r#""bearer":"{}","extra":{{"home":"/home/u","stamp":"v0.1.0-abc1234"}}}}"#
        ),
        "07".repeat(32)
    )
}

fn as_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("the record is JSON")
}

/// The golden record with `key` of the top level set to `value`.
fn with(key: &str, value: Value) -> Vec<u8> {
    let mut record = as_json(golden().as_bytes());
    record[key] = value;
    serde_json::to_vec(&record).unwrap()
}

/// The golden record without `key`.
fn without(key: &str) -> Vec<u8> {
    let mut record = as_json(golden().as_bytes());
    record.as_object_mut().unwrap().remove(key);
    serde_json::to_vec(&record).unwrap()
}

#[test]
fn test_the_format_is_one() {
    assert_eq!(FORMAT, 1);
}

#[test]
fn test_a_record_round_trips_with_its_extra() {
    let record = sample();
    assert_eq!(Record::<Demo>::decode(&record.encode()), Some(record));
}

#[test]
fn test_a_record_round_trips_with_no_extra() {
    let record = Record {
        pid: u32::MAX,
        endpoint: Dial {
            host: "::1".to_string(),
            port: 65535,
        },
        cert: PublicCert::from_der(vec![0x30, 0x03, 1, 2, 3]).unwrap(),
        bearer: Token::from_bytes([0xab; 32]),
        extra: (),
    };
    assert_eq!(Record::<()>::decode(&record.encode()), Some(record));
}

#[test]
fn test_a_record_reads_through_a_consumer_that_keeps_no_extra() {
    let read = Record::<()>::decode(golden().as_bytes()).expect("the core fields are enough");
    assert_eq!(read.pid, 7);
    assert_eq!(read.bearer, Token::from_bytes([7; 32]));
}

#[test]
fn test_the_wire_is_one_compact_json_object_in_a_fixed_order() {
    assert_eq!(String::from_utf8(sample().encode()).unwrap(), golden());
}

#[test]
fn test_the_golden_wire_is_read_with_or_without_whitespace() {
    assert_eq!(Record::<Demo>::decode(golden().as_bytes()), Some(sample()));
    let pretty = serde_json::to_vec_pretty(&as_json(golden().as_bytes())).unwrap();
    assert_eq!(Record::<Demo>::decode(&pretty), Some(sample()));
}

#[test]
fn test_the_consumers_fields_ride_under_extra_and_shadow_no_core_field() {
    let hostile = Fields::from(
        ["format", "pid", "endpoint", "cert", "bearer", "extra"]
            .map(|k| (k.to_string(), "x".to_string())),
    );
    let record = Record {
        extra: Shadowing(hostile),
        pid: sample().pid,
        endpoint: sample().endpoint,
        cert: sample().cert,
        bearer: sample().bearer,
    };
    let wire = as_json(&record.encode());
    assert_eq!(wire["format"], json!(1));
    assert_eq!(wire["pid"], json!(7));
    assert_eq!(wire["endpoint"], json!("https://127.0.0.1:4242"));
    assert_eq!(wire["cert"], json!("MAA="));
    assert_eq!(wire["bearer"], json!("07".repeat(32)));
    assert_eq!(wire["extra"]["bearer"], json!("x"));
    assert_eq!(Record::<Shadowing>::decode(&record.encode()), Some(record));
}

#[test]
fn test_a_record_cut_short_at_any_length_reads_as_none() {
    let whole = sample().encode();
    for len in 0..whole.len() {
        assert_eq!(
            Record::<Demo>::decode(&whole[..len]),
            None,
            "cut at {len} of {}",
            whole.len()
        );
    }
    assert!(Record::<Demo>::decode(&whole).is_some());
}

#[test]
fn test_bytes_that_are_no_record_read_as_none() {
    let not_utf8 = [0xffu8, 0xfe, 0x00, 0x7b];
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("whitespace", b" \n".to_vec()),
        ("garbled", b"not a record".to_vec()),
        ("not UTF-8", not_utf8.to_vec()),
        ("null", b"null".to_vec()),
        ("an array", b"[]".to_vec()),
        ("an empty object", b"{}".to_vec()),
        ("a string", br#""{}""#.to_vec()),
        ("a record and more", [golden().as_bytes(), b"x"].concat()),
        (
            "two records",
            [golden().as_bytes(), golden().as_bytes()].concat(),
        ),
    ];
    for (what, bytes) in cases {
        assert_eq!(Record::<Demo>::decode(&bytes), None, "{what}");
    }
}

#[test]
fn test_a_record_of_another_format_reads_as_none() {
    for format in [
        json!(0),
        json!(2),
        json!(u32::MAX),
        json!("1"),
        json!(null),
        json!(1.5),
    ] {
        assert_eq!(
            Record::<Demo>::decode(&with("format", format.clone())),
            None,
            "{format}"
        );
    }
    assert_eq!(Record::<Demo>::decode(&without("format")), None);
}

#[test]
fn test_a_record_missing_a_core_field_reads_as_none() {
    for key in ["pid", "endpoint", "cert", "bearer"] {
        assert_eq!(Record::<Demo>::decode(&without(key)), None, "{key}");
    }
}

#[test]
fn test_a_core_field_that_is_not_valid_reads_as_none() {
    let bad = |key: &str, value: Value| {
        assert_eq!(
            Record::<Demo>::decode(&with(key, value.clone())),
            None,
            "{key} = {value}"
        );
    };
    for pid in [
        json!(-1),
        json!(4_294_967_296u64),
        json!("7"),
        json!(7.5),
        json!(null),
    ] {
        bad("pid", pid);
    }
    for endpoint in [
        json!("http://127.0.0.1:4242"),
        json!("https://127.0.0.1:0"),
        json!("https://127.0.0.1"),
        json!("https://127.0.0.1:4242/path"),
        json!("ftp://127.0.0.1:4242"),
        json!(""),
        json!(4242),
    ] {
        bad("endpoint", endpoint);
    }
    for cert in [
        json!(""),
        json!("not base64!"),
        // Base64 of [0x31, 0x00]: a SET, not a certificate.
        json!("MQA="),
        json!(5),
    ] {
        bad("cert", cert);
    }
    let hex = "07".repeat(32);
    for bearer in [
        json!(""),
        json!(&hex[..63]),
        json!(format!("{hex}0")),
        json!(hex.replace('0', "O")),
        json!("07".repeat(32).to_uppercase().replace('0', "A")),
        json!(7),
    ] {
        bad("bearer", bearer);
    }
}

#[test]
fn test_an_extra_that_is_not_an_object_of_text_reads_as_none() {
    for extra in [
        json!(null),
        json!([]),
        json!("home"),
        json!({"home": 7, "stamp": "v"}),
        json!({"home": ["/h"], "stamp": "v"}),
        json!({"home": null, "stamp": "v"}),
    ] {
        assert_eq!(
            Record::<Demo>::decode(&with("extra", extra.clone())),
            None,
            "{extra}"
        );
    }
}

#[test]
fn test_fields_the_consumers_codec_refuses_make_the_record_none() {
    let refused = [
        json!({}),
        json!({"stamp": "v"}),
        json!({"home": "/h"}),
        json!({"stamp": "", "home": "/h"}),
        json!({"stamp": "v", "home": ""}),
    ];
    for extra in refused {
        assert_eq!(
            Record::<Demo>::decode(&with("extra", extra.clone())),
            None,
            "{extra}"
        );
    }
    // The core fields alone are a record to a consumer that keeps none.
    assert!(Record::<()>::decode(&with("extra", json!({}))).is_some());
}

#[test]
fn test_a_record_with_no_extra_field_is_one_with_no_extra_fields() {
    assert!(Record::<()>::decode(&without("extra")).is_some());
    assert_eq!(Record::<Demo>::decode(&without("extra")), None);
}

#[test]
fn test_a_records_debug_withholds_the_bearer() {
    let shown = format!("{:?} {:#?}", sample(), sample());
    assert!(!shown.contains(&"07".repeat(32)), "{shown}");
    assert!(!shown.contains("0707"), "{shown}");
    assert!(shown.to_lowercase().contains("redacted"), "{shown}");
    // What a person debugging needs is there.
    assert!(
        shown.contains("4242") && shown.contains("127.0.0.1"),
        "{shown}"
    );
    assert!(shown.contains("v0.1.0-abc1234"), "{shown}");
}
