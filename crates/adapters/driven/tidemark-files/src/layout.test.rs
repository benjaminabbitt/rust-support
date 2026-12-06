use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};
use tidemark::{Registry, UNSTAMPED};

use super::{Changed, Layout};
use crate::form_check::{layout, registry, ConfigV1, ConfigV3, Package, Server, TextLoader};
use crate::json_form::{marker, Json};
use crate::mapping::Sidecar;
use crate::{FilesError, Value};

const OLD: &str = "{\n  \"tidemark\": 1,\n  \"a\": 5,\n  \"server\": {\"port\": 80, \"host\": \"h\"},\n  \"extra\": true\n}\n";
/// Current, in a layout the form would not itself write (compact, odd
/// spacing): an unedited write must give these bytes back.
const CURRENT: &str =
    "{ \"tidemark\":3,\"c\": 5 ,\"server\":{\"port\":80},\"tags\":[\"x\"],\"extra\":1 }";

fn tree(text: &[u8]) -> Value {
    Json.tree_of_text(std::str::from_utf8(text).unwrap())
        .unwrap()
}

fn expect(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// A stream that gives its bytes once and fails on any read after its end:
/// a form that reads it twice, or rewinds it, is caught.
struct OneShot {
    bytes: Vec<u8>,
    at: usize,
    ended: bool,
}

impl OneShot {
    fn new(text: &str) -> OneShot {
        OneShot {
            bytes: text.as_bytes().to_vec(),
            at: 0,
            ended: false,
        }
    }
}

impl Read for OneShot {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.ended {
            return Err(io::Error::other("the stream was read again"));
        }
        let n = buf.len().min(self.bytes.len() - self.at);
        buf[..n].copy_from_slice(&self.bytes[self.at..self.at + n]);
        self.at += n;
        self.ended = n == 0;
        Ok(n)
    }
}

/// A stream that cannot be written.
struct Full;

impl Write for Full {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("disk full"))
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_stamped_stream_is_read_at_its_version_and_migrated() {
    let opened = layout(Json).read(&mut OLD.as_bytes(), &registry()).unwrap();
    assert_eq!(opened.from(), 1);
    assert_eq!(opened.to(), 3);
    assert_eq!(opened.applied(), [1, 2]);
    assert!(opened.migrated());
    assert_eq!(opened.path(), None);
    assert_eq!(opened.original(), OLD);
    assert_eq!(
        opened.object,
        ConfigV3 {
            tidemark: 3,
            c: 5,
            server: Server { port: 80 },
            tags: vec!["migrated".into()]
        }
    );
}

#[test]
fn a_stream_read_is_read_once() {
    let mut stream = OneShot::new(OLD);
    let opened = layout(Json).read(&mut stream, &registry()).unwrap();
    assert_eq!(opened.from(), 1);
    let mut stream = OneShot::new(OLD);
    assert_eq!(layout(Json).detect(&mut stream), Ok(1));
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Legacy {
    a: i64,
}

impl From<Legacy> for ConfigV1 {
    fn from(old: Legacy) -> ConfigV1 {
        ConfigV1 {
            tidemark: 1,
            a: old.a,
            server: Server { port: 1 },
        }
    }
}

#[test]
fn an_unstamped_stream_is_version_0() {
    let registry = Registry::<ConfigV3>::builder(UNSTAMPED, 3)
        .forward::<Legacy, ConfigV1>(0)
        .forward::<ConfigV1, crate::form_check::ConfigV2>(1)
        .forward::<crate::form_check::ConfigV2, ConfigV3>(2)
        .build()
        .unwrap();
    let layout = layout(Json).at::<Legacy>(0);
    let opened = layout
        .read(&mut "{\"a\": 4}".as_bytes(), &registry)
        .unwrap();
    assert_eq!(opened.from(), UNSTAMPED);
    assert_eq!(opened.object.c, 4);
}

#[test]
fn a_comment_stamp_is_read_from_the_text_of_the_stream() {
    #[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
    struct Plain {
        a: i64,
    }
    let registry = Registry::<Plain>::builder(7, 7).build().unwrap();
    let layout = Layout::new(Json).version_at(marker()).at::<Plain>(7);
    let opened = layout
        .read(&mut "# tidemark: 7\n{\"a\": 2}\n".as_bytes(), &registry)
        .unwrap();
    assert_eq!(opened.from(), 7);
    assert_eq!(opened.object, Plain { a: 2 });
    let mut out = Vec::new();
    assert_eq!(layout.write(&opened, &mut out, &registry), Ok(Changed::No));
    assert_eq!(out, b"# tidemark: 7\n{\"a\": 2}\n");
}

#[test]
fn a_stream_that_is_not_utf8_is_a_typed_error() {
    let e = layout(Json)
        .read(&mut [0xff_u8, 0xfe].as_slice(), &registry())
        .unwrap_err();
    assert!(matches!(e, FilesError::NotUtf8 { .. }), "{e:?}");
}

#[test]
fn a_stream_that_fails_is_a_typed_error() {
    struct Cut;
    impl Read for Cut {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("cut"))
        }
    }
    let e = layout(Json).read(&mut Cut, &registry()).unwrap_err();
    assert_eq!(
        e,
        FilesError::Input {
            ext_err_txt: "cut".into()
        }
    );
}

#[test]
fn a_version_kept_in_another_file_needs_the_file_a_stream_has_not() {
    let layout = Layout::new(Json)
        .version_at(Sidecar::new("v"))
        .at::<ConfigV3>(3);
    assert!(matches!(
        layout.read(&mut CURRENT.as_bytes(), &registry()),
        Err(FilesError::NeedsFile { .. })
    ));
}

/// The case `write_back` used to skip: a document already at the current
/// version, edited, is written.
#[test]
fn an_edit_at_the_current_version_is_written() {
    let layout = layout(Json);
    let mut opened = layout.read(&mut CURRENT.as_bytes(), &registry()).unwrap();
    assert!(!opened.migrated());
    opened.object.c = 9;
    let mut out = Vec::new();
    assert_eq!(
        layout.write(&opened, &mut out, &registry()),
        Ok(Changed::Yes)
    );
    assert!(
        tree(&out).same(&expect(
            r#"{"tidemark":3,"c":9,"server":{"port":80},"tags":["x"],"extra":1}"#
        )),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

#[test]
fn an_unchanged_object_writes_the_bytes_it_was_read_from() {
    let layout = layout(Json);
    let opened = layout.read(&mut CURRENT.as_bytes(), &registry()).unwrap();
    let mut out = Vec::new();
    assert_eq!(
        layout.write(&opened, &mut out, &registry()),
        Ok(Changed::No)
    );
    assert_eq!(out, CURRENT.as_bytes());
}

#[test]
fn an_older_document_with_an_edit_is_migrated_edited_and_restamped() {
    let layout = layout(Json);
    let mut opened = layout.read(&mut OLD.as_bytes(), &registry()).unwrap();
    opened.object.server.port = 8080;
    let mut out = Vec::new();
    assert_eq!(
        layout.write(&opened, &mut out, &registry()),
        Ok(Changed::Yes)
    );
    assert!(
        tree(&out).same(&expect(
            r#"{"tidemark":3,"c":5,"server":{"port":8080,"host":"h"},"extra":true,"tags":["migrated"]}"#
        )),
        "{}",
        String::from_utf8_lossy(&out)
    );
    // And it reads back at the current version, through no step.
    let again = layout.read(&mut out.as_slice(), &registry()).unwrap();
    assert!(!again.migrated());
    assert_eq!(again.object, opened.object);
}

#[test]
fn a_write_to_a_stream_that_fails_is_a_typed_error() {
    let layout = layout(Json);
    let mut opened = layout.read(&mut CURRENT.as_bytes(), &registry()).unwrap();
    opened.object.c = 2;
    assert_eq!(
        layout.write(&opened, &mut Full, &registry()),
        Err(FilesError::Output {
            ext_err_txt: "disk full".into()
        })
    );
}

#[test]
fn nothing_is_written_to_a_stream_for_a_document_that_does_not_write() {
    // The object says version 1 under a stamp of 2: not written, not partly.
    #[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
    struct Stale {
        tidemark: u32,
    }
    impl From<ConfigV1> for Stale {
        fn from(old: ConfigV1) -> Stale {
            Stale {
                tidemark: old.tidemark,
            }
        }
    }
    let registry = Registry::<Stale>::builder(1, 2)
        .forward::<ConfigV1, Stale>(1)
        .build()
        .unwrap();
    let layout = Layout::new(Json).at::<ConfigV1>(1).at::<Stale>(2);
    let opened = layout.read(&mut OLD.as_bytes(), &registry).unwrap();
    let mut out = Vec::new();
    assert_eq!(
        layout.write(&opened, &mut out, &registry),
        Err(FilesError::NotRoundTrip {
            format: "json".into()
        })
    );
    assert!(out.is_empty());
}

#[test]
fn a_file_edited_as_it_is_reads_and_writes_without_a_stamp() {
    let text =
        "{\n  \"version\": \"1.0.0\",\n  \"settings\": {\"port\": 80},\n  \"other\": [1, 2]\n}\n";
    let (layout, registry) = Layout::unversioned::<Package>(Json);
    let mut opened = layout.read(&mut text.as_bytes(), &registry).unwrap();
    assert_eq!(opened.from(), UNSTAMPED);
    assert!(!opened.migrated());
    opened.object.version = "1.0.1".into();
    let mut out = Vec::new();
    assert_eq!(layout.write(&opened, &mut out, &registry), Ok(Changed::Yes));
    assert!(tree(&out).same(&expect(
        r#"{"version":"1.0.1","settings":{"port":80},"other":[1,2]}"#
    )));
}

fn created(layout: &Layout<Json>, registry: &Registry<ConfigV3>, object: &ConfigV3) -> String {
    let mut out = Vec::new();
    layout.create(object, &mut out, registry).unwrap();
    String::from_utf8(out).unwrap()
}

fn current_config() -> ConfigV3 {
    ConfigV3 {
        tidemark: 3,
        c: 5,
        server: Server { port: 80 },
        tags: vec!["x".into()],
    }
}

const CREATED: &str = "{\n  \"tidemark\": 3,\n  \"c\": 5,\n  \"server\": {\n    \"port\": 80\n  },\n  \"tags\": [\n    \"x\"\n  ]\n}\n";

#[test]
fn a_created_document_is_the_object_stamped_and_reads_back_current() {
    let (layout, registry) = (layout(Json), registry());
    let text = created(&layout, &registry, &current_config());
    assert_eq!(text, CREATED);
    let opened = layout.read(&mut text.as_bytes(), &registry).unwrap();
    assert_eq!(opened.from(), 3);
    assert!(!opened.migrated());
    assert_eq!(opened.object, current_config());
}

#[test]
fn an_object_that_carries_another_version_than_the_current_is_refused_unwritten() {
    let mut object = current_config();
    object.tidemark = 1;
    let mut out = Vec::new();
    assert_eq!(
        layout(Json).create(&object, &mut out, &registry()),
        Err(FilesError::NotRoundTrip {
            format: "json".into()
        })
    );
    assert!(out.is_empty());
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Doc {
    a: i64,
}

fn doc_registry(version: u32) -> Registry<Doc> {
    Registry::<Doc>::builder(version, version).build().unwrap()
}

#[test]
fn a_comment_stamp_is_put_where_the_mapping_keeps_it() {
    let layout = Layout::new(Json).version_at(marker()).at::<Doc>(7);
    let mut out = Vec::new();
    layout
        .create(&Doc { a: 2 }, &mut out, &doc_registry(7))
        .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text, "# tidemark: 7\n{\n  \"a\": 2\n}\n");
    let opened = layout.read(&mut text.as_bytes(), &doc_registry(7)).unwrap();
    assert_eq!(opened.from(), 7);
    assert_eq!(opened.object, Doc { a: 2 });
}

#[test]
fn a_stamp_under_a_table_the_object_lacks_is_made_with_it() {
    let at = crate::mapping::Path::new(crate::DocPath::parse("meta.schema").unwrap());
    let layout = Layout::new(Json).version_at(at).at::<Doc>(4);
    let mut out = Vec::new();
    layout
        .create(&Doc { a: 2 }, &mut out, &doc_registry(4))
        .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(
        text,
        "{\n  \"a\": 2,\n  \"meta\": {\n    \"schema\": 4\n  }\n}\n"
    );
    assert_eq!(layout.detect(&mut text.as_bytes()), Ok(4));
}

#[test]
fn a_file_with_no_version_is_created_as_it_is() {
    let (layout, registry) = Layout::unversioned::<Package>(Json);
    let object = Package {
        version: "1.0.0".into(),
        settings: crate::form_check::Settings { port: 80 },
        notes: None,
    };
    let mut out = Vec::new();
    layout.create(&object, &mut out, &registry).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(
        text,
        "{\n  \"version\": \"1.0.0\",\n  \"settings\": {\n    \"port\": 80\n  }\n}\n"
    );
    assert_eq!(
        layout.read(&mut text.as_bytes(), &registry).unwrap().object,
        object
    );
}

#[test]
fn a_version_kept_in_another_file_needs_a_file_to_create() {
    let layout = Layout::new(Json)
        .version_at(Sidecar::new("p.version"))
        .at::<Doc>(2);
    let mut out = Vec::new();
    assert_eq!(
        layout.create(&Doc { a: 1 }, &mut out, &doc_registry(2)),
        Err(FilesError::NeedsFile {
            key: "p.version".into()
        })
    );
    assert!(out.is_empty());
}

#[test]
fn a_stream_that_fails_is_an_output_error() {
    assert_eq!(
        layout(Json).create(&current_config(), &mut Full, &registry()),
        Err(FilesError::Output {
            ext_err_txt: "disk full".into()
        })
    );
}
