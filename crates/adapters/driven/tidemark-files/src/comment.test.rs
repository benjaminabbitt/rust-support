use std::collections::BTreeMap;
use std::path::Path;

use tidemark::Version;

use super::Marker;
use crate::json_form::{marker, Json};
use crate::mapping::{SchemaVersion, Scheme, Source};
use crate::{DocPath, FilesError, Found, Value};

fn identify(m: &Marker<Json>, text: &str) -> Result<Option<Version>, FilesError> {
    let files = BTreeMap::new();
    m.locate_schema_version(&Source {
        path: Path::new("/doc"),
        text,
        tree: &Value::Null,
        files: &files,
    })
}

#[test]
fn a_top_comment_carries_the_version_after_the_marker() {
    assert_eq!(identify(&marker(), "# tidemark: 3\n{}\n"), Ok(Some(3)));
    assert_eq!(
        identify(&marker(), "# other\n#   tidemark:   4 (kept by hand)\n{}\n"),
        Ok(Some(4))
    );
    assert_eq!(
        identify(&marker(), "\u{feff}# tidemark: 5\n{}"),
        Ok(Some(5))
    );
    assert_eq!(identify(&marker(), "{}\n# tidemark: 3\n"), Ok(None));
    assert_eq!(identify(&marker(), "# tidemarks: 3\n{}"), Ok(None));
    assert_eq!(identify(&marker(), "# no stamp\n{}"), Ok(None));
    assert!(identify(&marker(), "# tidemark: x\n{}").is_err());
    assert!(identify(&marker(), "# tidemark:\n{}").is_err());
    assert_eq!(identify(&marker().marker("v="), "# v= 2\n{}"), Ok(Some(2)));
    assert_eq!(marker().key(), "tidemark:");
}

#[test]
fn a_top_stamp_is_restamped_in_place_or_put_first() {
    let stamp = |text: &str, v| marker().restamp_text(text, v).unwrap();
    assert_eq!(
        stamp("# tidemark: 3 (by hand)\n{}\n", 4),
        "# tidemark: 4 (by hand)\n{}\n"
    );
    assert_eq!(stamp("# tidemark:\n{}\n", 4), "# tidemark: 4\n{}\n");
    assert_eq!(stamp("# a note\n{}\n", 4), "# tidemark: 4\n# a note\n{}\n");
    assert_eq!(stamp("{}\r\n", 4), "# tidemark: 4\r\n{}\r\n");
    assert_eq!(stamp("{}", 4), "# tidemark: 4\n{}");
    assert_eq!(stamp("\u{feff}{}\n", 4), "\u{feff}# tidemark: 4\n{}\n");
    let v = marker().scheme(Scheme::new(
        |f| match f {
            Found::Text(s) => s.strip_prefix('v')?.parse().ok(),
            _ => None,
        },
        |n| Value::Str(format!("v{n}")),
    ));
    assert_eq!(v.restamp_text("{}\n", 2).unwrap(), "# tidemark: v2\n{}\n");
    assert_eq!(identify(&v, "# tidemark: v2\n{}\n"), Ok(Some(2)));
}

#[test]
fn a_stamp_next_to_a_key_is_on_its_line() {
    let next = || marker().next_to(DocPath::key("version"));
    let text = "{\n\"version\": \"1\",\n# tidemark: 2\n\"x\": 1\n}\n";
    assert_eq!(identify(&next(), text), Ok(None));
    assert_eq!(identify(&next(), "{\"x\": 1}"), Ok(None));
    assert_eq!(next().key(), "version tidemark:");
    let stamped = next()
        .restamp_text("{\n\"version\": \"1\",\r\n\"x\": 1\n}\n", 3)
        .unwrap();
    assert_eq!(
        stamped,
        "{\n\"version\": \"1\", # tidemark: 3\r\n\"x\": 1\n}\n"
    );
    assert_eq!(identify(&next(), &stamped), Ok(Some(3)));
    assert_eq!(
        next().restamp_text(&stamped, 4).unwrap(),
        stamped.replace('3', "4")
    );
    assert_eq!(
        next().restamp_text("\"version\": 1", 3).unwrap(),
        "\"version\": 1 # tidemark: 3"
    );
    assert_eq!(
        next().restamp_text("{\"x\": 1}", 3),
        Err(FilesError::NoSuchPath {
            edit: "stamp".into(),
            path: "version".into()
        })
    );
}
