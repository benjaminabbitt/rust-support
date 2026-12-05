//! Rendering a view, and the crate's independence from any domain.

use std::io::{self, Write};

use serde::Serialize;

use super::{render, write_json, write_json_line, Format, Render};

/// A toy view: its JSON a list, its text a sentence.
struct Count(Vec<u8>);

impl Render for Count {
    fn json(&self) -> impl Serialize + '_ {
        &self.0
    }

    fn text(&self, out: &mut dyn Write) -> io::Result<()> {
        writeln!(out, "{} items", self.0.len())
    }
}

fn rendered(format: Format, view: &impl Render) -> String {
    let mut out = Vec::new();
    render(&mut out, format, view).unwrap();
    String::from_utf8(out).unwrap()
}

#[test]
fn test_a_view_renders_as_its_text_or_its_json() {
    let view = Count(vec![1, 2]);
    assert_eq!(rendered(Format::Text, &view), "2 items\n");
    assert_eq!(rendered(Format::Json, &view), "[\n  1,\n  2\n]\n");
}

#[cfg(feature = "yaml")]
#[test]
fn test_a_view_renders_as_one_yaml_document_under_yaml() {
    assert_eq!(rendered(Format::Yaml, &Count(vec![1, 2])), "- 1\n- 2\n");
}

#[test]
fn test_json_is_one_indented_document_and_a_newline() {
    let mut out = Vec::new();
    write_json(&mut out, &serde_json::json!({"a": []})).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "{\n  \"a\": []\n}\n");
}

/// A writer that records what reached it by a flush.
#[derive(Default)]
struct Flushed {
    pending: Vec<u8>,
    flushed: Vec<u8>,
}

impl std::io::Write for Flushed {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.pending.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.flushed.append(&mut self.pending);
        Ok(())
    }
}

#[test]
fn test_a_json_line_is_one_compact_document_a_newline_and_flushed() {
    let mut out = Flushed::default();
    write_json_line(&mut out, &serde_json::json!({"a": [1, 2], "b": "c"})).unwrap();
    write_json_line(&mut out, &serde_json::json!({"a": []})).unwrap();
    assert_eq!(
        String::from_utf8(out.flushed).unwrap(),
        "{\"a\":[1,2],\"b\":\"c\"}\n{\"a\":[]}\n"
    );
    assert!(out.pending.is_empty(), "each line is flushed");
}

/// The names of the dependencies a manifest declares, in every section.
fn dependencies(manifest: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut in_dependencies = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_dependencies = line.ends_with("dependencies]");
        } else if in_dependencies && !line.is_empty() && !line.starts_with('#') {
            names.extend(line.split(['=', '.', ' ']).next());
        }
    }
    names
}

// The diagnostics are coded-diagnostic's, whose `Display` is a key and
// its args, never English. Presentation renders that trait, and depends on no
// other crate of this workspace but the two pure helpers a line is made of
// (the hash of its fingerprint, its ids and trace context). Its tests read
// the lines it writes back with `diagnostic-read`, a dev-dependency that no
// build of the crate links. `tidemark` is a dependency: it is the family's
// versioning registry (owner: every version and migration goes through
// tidemark), and the version a line and an envelope carry is its `Version`.
#[test]
fn test_it_depends_on_no_crate_of_this_workspace_but_the_line_s_pure_helpers() {
    let workspace = include_str!("../../../../../Cargo.toml");
    let members: Vec<&str> = workspace
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("{ path = \"crates/"))
        .filter_map(|line| line.split([' ', '=']).next())
        .filter(|name| {
            ![
                "coded-diagnostic",
                "fnv-hash",
                "occurrence",
                "diagnostic-read",
                "tidemark",
            ]
            .contains(name)
        })
        .collect();
    assert!(
        members.contains(&"file-system"),
        "the workspace's crates: {members:?}"
    );
    assert!(members.contains(&"cli-support"), "{members:?}");
    let mine = dependencies(include_str!("../Cargo.toml"));
    assert!(mine.contains(&"coded-diagnostic"), "{mine:?}");
    assert!(mine.contains(&"fnv-hash"), "{mine:?}");
    assert!(mine.contains(&"occurrence"), "{mine:?}");
    assert!(mine.contains(&"tidemark"), "{mine:?}");
    let domain: Vec<&&str> = mine.iter().filter(|name| members.contains(name)).collect();
    assert!(
        domain.is_empty(),
        "presentation is reused by every binary, so it is domain-free, and renders \
         coded-diagnostic's diagnostics (and the pure helpers a line is made of): {domain:?}"
    );
}
