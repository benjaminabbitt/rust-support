//! YAML as a lossless form of `tidemark-files`: read by `serde-saphyr`,
//! edited in place on `yaml-edit`'s lossless syntax tree.
//!
//! - **Read** as a tree and as a type by `serde-saphyr`, YAML 1.2's
//!   booleans only (`true`, `false`), so `no`, `on` and `yes` are strings,
//!   and `1.10` and `0755` are kept as their text where a string is read; a
//!   key twice is refused; a key the type does not model is ignored.
//!   [`Yaml::no_schema`] refuses, as well, a plain scalar a type would read
//!   as text that another reader would read as a number or a bool. An empty
//!   or comment-only file is an empty mapping.
//! - **Checked before it is edited:** `yaml-edit` reads malformed text
//!   without a word, so every text is read by `serde-saphyr` first, and the
//!   edited text again after (`tidemark-files` checks it reads as the edits
//!   leave the tree), or nothing is written.
//! - **Written back** by editing the syntax tree: a value replaced in its
//!   place, its comment kept, a replaced string's quotes carried over (a
//!   single-quoted string stays single-quoted; a plain one stays plain where
//!   that still reads as the same string, and is quoted where it would not);
//!   a new key appended to its mapping, an item inserted at its index, a key
//!   renamed in place. A move is a removal and an insert.
//! - **Anchors:** an edit of a node an anchor names, inside one, or of the
//!   anchor itself, where an alias repeats that anchor, is refused
//!   ([`FilesError::AliasedAnchor`]): it would change every alias too,
//!   silently. A value merged in by `<<` is not the mapping's own: an edit
//!   of it names a path the text does not hold.
//! - **A stream** of documents (`---`, a Kubernetes manifest) is read, when
//!   [`Yaml::stream`] says, as a list of its documents: `[1].spec.replicas`.
//!   A type is read from the stream's tree ([`tidemark_files::from_value`]):
//!   each scalar as YAML infers it, so a string field takes only a string.
//!   Otherwise a second document is refused.
//! - **Schema version stamps:** [`ComposeExtension`] and [`OpenApiExtension`]
//!   (`x-tidemark: 3`, the extension key each specification leaves free),
//!   [`K8sAnnotation`] (`metadata.annotations["tidemark.dev/schema"]`, a
//!   string, since Kubernetes refuses an unknown field), and [`YamlComment`]
//!   (`# tidemark: 3` at the top) for a file with no place of its own. Each
//!   holds the schema version only, never an application's version.

use std::any::Any;
use std::io::{Read, Write};
use std::ops::Range;
use std::str::FromStr;

use doc_path::{DocPath, Segment};
use rowan::ast::AstNode;
use rowan::TextRange;
use serde::de::DeserializeOwned;
use serde_saphyr::{DuplicateKeyPolicy, Options};
use yaml_edit::{
    Document, Mapping, ScalarStyle, ScalarValue, Sequence, SyntaxKind, YamlFile, YamlNode,
};

use tidemark_files::comment::{CommentSyntax, Marker};
use tidemark_files::mapping::{Path, Scheme};
use tidemark_files::{
    edit, from_value, read_text, write_text, Edit, FilesError, Loader, PreservesLayout, Source,
    Value, Writer, STAMP,
};

/// YAML: one document unless [`Yaml::stream`] says.
#[derive(Clone, Copy, Debug, Default)]
pub struct Yaml {
    stream: bool,
    no_schema: bool,
}

fn parse_error(e: impl std::fmt::Display) -> FilesError {
    FilesError::parse("yaml", e)
}

/// Whether the text holds no document: nothing but space and comments.
fn blank(text: &str) -> bool {
    text.lines().all(|line| {
        let line = line.trim_start_matches('\u{feff}').trim();
        line.is_empty() || line.starts_with('#')
    })
}

impl Yaml {
    /// A stream of documents, read as a list of them.
    #[must_use]
    pub fn stream(mut self) -> Yaml {
        self.stream = true;
        self
    }

    /// A plain scalar read as text that other readers would read as a
    /// number or a bool is refused: it must be quoted.
    #[must_use]
    pub fn no_schema(mut self) -> Yaml {
        self.no_schema = true;
        self
    }

    fn options(&self) -> Options {
        let mut options = Options::default();
        options.strict_booleans = true;
        options.no_schema = self.no_schema;
        options.duplicate_keys = DuplicateKeyPolicy::Error;
        options.leading_zero_numbers_as_strings = true;
        options
    }
}

impl Yaml {
    fn tree_of(&self, text: &str) -> Result<Value, FilesError> {
        if self.stream {
            return serde_saphyr::from_multiple_with_options::<Value>(text, self.options())
                .map(Value::Seq)
                .map_err(parse_error);
        }
        if blank(text) {
            return Ok(Value::Map(Vec::new()));
        }
        serde_saphyr::from_str_with_options(text, self.options()).map_err(parse_error)
    }
}

impl Loader for Yaml {
    fn name(&self) -> &'static str {
        "yaml"
    }

    fn read(&self, input: &mut dyn Read) -> Result<Source, FilesError> {
        let text = read_text(input)?;
        let tree = self.tree_of(&text)?;
        Ok(Source::new(text, tree))
    }

    fn typed<T: DeserializeOwned + Any>(&self, source: &Source) -> Result<T, FilesError> {
        if self.stream {
            return from_value("yaml", source.tree().clone());
        }
        let text = if blank(source.text()) {
            "{}"
        } else {
            source.text()
        };
        serde_saphyr::from_str_with_options(text, self.options()).map_err(parse_error)
    }
}

fn no_such(edit: &Edit) -> FilesError {
    FilesError::NoSuchPath {
        edit: edit.word().into(),
        path: edit.path().to_string(),
    }
}

fn unsupported(edit: &Edit) -> FilesError {
    FilesError::Unsupported {
        format: "yaml".into(),
        edit: edit.word().into(),
        path: edit.path().to_string(),
    }
}

/// A node of the syntax tree, with its range.
fn range(node: &YamlNode) -> TextRange {
    match node {
        YamlNode::Scalar(n) => n.syntax().text_range(),
        YamlNode::Mapping(n) => n.syntax().text_range(),
        YamlNode::Sequence(n) => n.syntax().text_range(),
        YamlNode::Alias(n) => n.syntax().text_range(),
        YamlNode::TaggedNode(n) => n.syntax().text_range(),
    }
}

/// A container of the syntax tree.
enum Holder {
    Map(Mapping),
    Seq(Sequence),
}

impl Holder {
    fn of(node: YamlNode) -> Option<Holder> {
        match node {
            YamlNode::Mapping(m) => Some(Holder::Map(m)),
            YamlNode::Sequence(s) => Some(Holder::Seq(s)),
            _ => None,
        }
    }

    fn node(&self) -> YamlNode {
        match self {
            Holder::Map(m) => YamlNode::Mapping(m.clone()),
            Holder::Seq(s) => YamlNode::Sequence(s.clone()),
        }
    }

    fn get(&self, segment: &Segment) -> Option<YamlNode> {
        match (self, segment) {
            (Holder::Map(m), Segment::Key(key)) => m.get(key.as_str()),
            (Holder::Seq(s), Segment::Index(i)) => s.get(*i),
            _ => None,
        }
    }
}

/// The document's root node, as a container: the one document, or the
/// stream's `[n]`th; and the path below it.
fn root<'a>(file: &YamlFile, stream: bool, path: &'a DocPath) -> Option<(Document, &'a [Segment])> {
    if !stream {
        return Some((file.document()?, path.segments()));
    }
    let (first, rest) = path.segments().split_first()?;
    let Segment::Index(n) = first else {
        return None;
    };
    Some((file.documents().nth(*n)?, rest))
}

fn document_node(doc: &Document) -> Option<YamlNode> {
    doc.as_mapping()
        .map(YamlNode::Mapping)
        .or_else(|| doc.as_sequence().map(YamlNode::Sequence))
}

/// The node at `segments` below `doc`'s root.
fn node_at(doc: &Document, segments: &[Segment]) -> Option<YamlNode> {
    segments
        .iter()
        .try_fold(document_node(doc)?, |node, segment| {
            Holder::of(node)?.get(segment)
        })
}

/// The container above the last of `segments`, and that segment.
fn parent_of(doc: &Document, segments: &[Segment]) -> Option<(Holder, Segment)> {
    let (last, above) = segments.split_last()?;
    Some((Holder::of(node_at(doc, above)?)?, last.clone()))
}

/// How a new collection is written: a list's items indented under its key.
fn written() -> serde_saphyr::SerializerOptions {
    let mut options = serde_saphyr::SerializerOptions::default();
    options.compact_list_indent = false;
    options
}

/// A tree's value as a node to put in the syntax tree: its YAML written by
/// `serde-saphyr` and read back by `yaml-edit`.
fn rendered(value: &Value) -> Option<YamlNode> {
    let holder = Value::Map(vec![("v".into(), value.clone())]);
    let text = serde_saphyr::to_string_with_options(&holder, written()).ok()?;
    Document::from_str(&text).ok()?.as_mapping()?.get("v")
}

/// `text` written as `like` (the scalar it replaces) is, where it still
/// reads as the same string: quotes carried over, a block scalar kept for
/// text of several lines; and quoted as needed otherwise.
fn styled(text: &str, like: Option<&YamlNode>) -> ScalarValue {
    let style = match like {
        Some(YamlNode::Scalar(s)) => ScalarValue::from_scalar(s).style(),
        _ => ScalarStyle::Plain,
    };
    let lines = text.contains('\n');
    match style {
        ScalarStyle::SingleQuoted if !lines => ScalarValue::with_style(text, style),
        ScalarStyle::DoubleQuoted => ScalarValue::with_style(text, style),
        ScalarStyle::Literal | ScalarStyle::Folded if lines => ScalarValue::with_style(text, style),
        _ => ScalarValue::string(text),
    }
}

/// What a value becomes in the syntax tree, written in place of `like`.
enum Put {
    Scalar(ScalarValue),
    Node(YamlNode),
}

fn put_of(value: &Value, like: Option<&YamlNode>, edit: &Edit) -> Result<Put, FilesError> {
    match value {
        Value::Str(text) => Ok(Put::Scalar(styled(text, like))),
        other => rendered(other)
            .map(Put::Node)
            .ok_or_else(|| unsupported(edit)),
    }
}

/// The ranges an alias repeats: each anchor's node, by its name, where an
/// alias names it.
fn aliased(file: &YamlFile) -> Vec<(String, TextRange, TextRange)> {
    let mut aliases = Vec::new();
    let mut anchors = Vec::new();
    for element in file.syntax().descendants_with_tokens() {
        match element {
            rowan::NodeOrToken::Node(node) if node.kind() == SyntaxKind::ALIAS => {
                aliases.push(node.text().to_string().trim_start_matches('*').to_string());
            }
            rowan::NodeOrToken::Token(token) if token.kind() == SyntaxKind::ANCHOR => {
                let name = token.text().trim_start_matches('&').to_string();
                let region = token
                    .parent()
                    .map_or(token.text_range(), |p| p.text_range());
                anchors.push((name, region, token.text_range()));
            }
            _ => {}
        }
    }
    anchors.retain(|(name, _, _)| aliases.contains(name));
    anchors
}

impl Yaml {
    /// Refuse an edit whose node is in, or holds, an anchor an alias
    /// repeats. `within` is a node the edit changes inside; `whole`, one it
    /// replaces or removes as a whole (the anchor with it, if it holds one).
    fn guard(
        &self,
        file: &YamlFile,
        edit: &Edit,
        within: Option<TextRange>,
        whole: Option<TextRange>,
    ) -> Result<(), FilesError> {
        for (anchor, region, token) in aliased(file) {
            let inside = within
                .into_iter()
                .chain(whole)
                .any(|r| region.contains_range(r));
            let holds = whole.is_some_and(|r| r.contains_range(token));
            if inside || holds {
                return Err(FilesError::AliasedAnchor {
                    format: "yaml".into(),
                    path: edit.path().to_string(),
                    anchor,
                });
            }
        }
        Ok(())
    }

    fn apply_one(&self, file: &YamlFile, tree: &Value, edit: &Edit) -> Result<(), FilesError> {
        let path = edit.path();
        let (doc, segments) = root(file, self.stream, path).ok_or_else(|| no_such(edit))?;
        if segments.is_empty() {
            return Err(unsupported(edit));
        }
        let (parent, last) = parent_of(&doc, segments).ok_or_else(|| no_such(edit))?;
        let target = parent.get(&last);
        match edit {
            Edit::Set { value, .. } => {
                let old = target.ok_or_else(|| no_such(edit))?;
                self.guard(file, edit, None, Some(range(&old)))?;
                set(&parent, &last, put_of(value, Some(&old), edit)?, edit)
            }
            Edit::Insert { value, .. } => {
                self.guard(file, edit, Some(range(&parent.node())), None)?;
                insert(&parent, &last, put_of(value, None, edit)?, edit)
            }
            Edit::Remove { .. } => {
                let old = target.ok_or_else(|| no_such(edit))?;
                self.guard(file, edit, None, Some(range(&old)))?;
                remove(&parent, &last, edit).map(drop)
            }
            Edit::Rename { to, .. } => {
                let (Holder::Map(map), Segment::Key(key)) = (&parent, &last) else {
                    return Err(no_such(edit));
                };
                let entry = map
                    .find_entry_by_key(key.as_str())
                    .ok_or_else(|| no_such(edit))?;
                let key_range = entry.key_node().as_ref().map(range);
                self.guard(file, edit, key_range, None)?;
                if map.rename_key(key.as_str(), to.as_str()) {
                    Ok(())
                } else {
                    Err(no_such(edit))
                }
            }
            Edit::Move { to, .. } => {
                let old = target.ok_or_else(|| no_such(edit))?;
                self.guard(file, edit, None, Some(range(&old)))?;
                let moved = tree.get(path).ok_or_else(|| no_such(edit))?;
                let moved = put_of(moved, Some(&old), edit)?;
                remove(&parent, &last, edit)?;
                let (doc, segments) = root(file, self.stream, to).ok_or_else(|| no_such(edit))?;
                let (parent, last) = parent_of(&doc, segments).ok_or_else(|| no_such(edit))?;
                self.guard(file, edit, Some(range(&parent.node())), None)?;
                insert(&parent, &last, moved, edit)
            }
        }
    }
}

fn set(parent: &Holder, last: &Segment, put: Put, edit: &Edit) -> Result<(), FilesError> {
    match (parent, last, put) {
        (Holder::Map(m), Segment::Key(k), Put::Scalar(v)) => m.set(k.as_str(), v),
        (Holder::Map(m), Segment::Key(k), Put::Node(v)) => m.set(k.as_str(), v),
        (Holder::Seq(s), Segment::Index(i), Put::Scalar(v)) => {
            s.set(*i, v);
        }
        (Holder::Seq(s), Segment::Index(i), Put::Node(v)) => {
            s.set(*i, v);
        }
        _ => return Err(no_such(edit)),
    }
    Ok(())
}

fn insert(parent: &Holder, last: &Segment, put: Put, edit: &Edit) -> Result<(), FilesError> {
    match (parent, last) {
        (Holder::Map(m), Segment::Key(k)) => {
            if m.contains_key(k.as_str()) {
                return Err(FilesError::PathTaken {
                    edit: edit.word().into(),
                    path: edit.path().to_string(),
                });
            }
            set(parent, last, put, edit)
        }
        // An index past the end is refused by the tree's own edit after.
        (Holder::Seq(s), Segment::Index(i)) => {
            match put {
                Put::Scalar(v) => s.insert(*i, v),
                Put::Node(v) => s.insert(*i, v),
            }
            Ok(())
        }
        _ => Err(no_such(edit)),
    }
}

fn remove(parent: &Holder, last: &Segment, edit: &Edit) -> Result<(), FilesError> {
    let removed = match (parent, last) {
        (Holder::Map(m), Segment::Key(k)) => m.remove(k.as_str()).is_some(),
        (Holder::Seq(s), Segment::Index(i)) => s.remove(*i).is_some(),
        _ => false,
    };
    if removed {
        Ok(())
    } else {
        Err(no_such(edit))
    }
}

impl Writer for Yaml {
    fn blank(&self) -> &'static str {
        ""
    }

    fn apply(
        &self,
        source: &Source,
        edits: &[Edit],
        output: &mut dyn Write,
    ) -> Result<(), FilesError> {
        write_text(output, &self.edited(source, edits)?)
    }
}

impl Yaml {
    /// `source`'s text with `edits` made.
    fn edited(&self, source: &Source, edits: &[Edit]) -> Result<String, FilesError> {
        let original = source.text();
        let mut tree = source.tree().clone();
        if edits.is_empty() {
            return Ok(original.to_string());
        }
        let file = YamlFile::from_str(original).map_err(parse_error)?;
        if file.documents().next().is_none() {
            // Nothing to edit in place: the file's comments, all it holds,
            // stay above the document the edits make.
            if let Some(root) = edits.iter().find(|e| e.path().is_root()) {
                return Err(unsupported(root));
            }
            edit::apply(&mut tree, edits)?;
            let written = match &tree {
                Value::Seq(docs) => serde_saphyr::to_string_multiple_with_options(docs, written())
                    .map_err(parse_error)?,
                tree => {
                    serde_saphyr::to_string_with_options(tree, written()).map_err(parse_error)?
                }
            };
            let mut text = original.to_string();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&written);
            return Ok(text);
        }
        for one in edits {
            self.apply_one(&file, &tree, one)?;
            edit::apply_one(&mut tree, one)?;
        }
        Ok(file.to_string())
    }
}

impl PreservesLayout for Yaml {}

/// YAML's comments, for a [`Marker`].
#[derive(Clone, Copy, Debug, Default)]
pub struct YamlSyntax {
    stream: bool,
}

impl YamlSyntax {
    /// For a stream of documents, its paths starting with the document's
    /// index.
    pub fn stream() -> YamlSyntax {
        YamlSyntax { stream: true }
    }
}

fn file_of(text: &str) -> Result<YamlFile, FilesError> {
    YamlFile::from_str(text).map_err(parse_error)
}

fn start(range: TextRange) -> usize {
    usize::from(range.start())
}

impl CommentSyntax for YamlSyntax {
    fn opener(&self) -> &'static str {
        "#"
    }

    fn comments(&self, text: &str) -> Result<Vec<Range<usize>>, FilesError> {
        Ok(file_of(text)?
            .syntax()
            .descendants_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .filter(|t| t.kind() == SyntaxKind::COMMENT)
            .map(|t| start(t.text_range())..usize::from(t.text_range().end()))
            .collect())
    }

    fn key_offset(&self, text: &str, path: &DocPath) -> Result<Option<usize>, FilesError> {
        let file = file_of(text)?;
        let Some((doc, segments)) = root(&file, self.stream, path) else {
            return Ok(None);
        };
        let Some((parent, last)) = parent_of(&doc, segments) else {
            return Ok(None);
        };
        Ok(match (&parent, &last) {
            (Holder::Map(m), Segment::Key(k)) => m
                .find_entry_by_key(k.as_str())
                .and_then(|e| e.key_node())
                .map(|key| start(range(&key))),
            _ => parent.get(&last).map(|node| start(range(&node))),
        })
    }
}

/// A schema version in a YAML comment: `# tidemark: 3` at the top of the
/// file ([`Marker::top`]), or on a key's line ([`Marker::next_to`]).
pub type CommentMarker = Marker<YamlSyntax>;

tidemark_files::preset! {
    /// The YAML comment stamp: `# tidemark: 3`, the schema version, at the
    /// top of a file with no place of its own for it.
    YamlComment => Marker::top(YamlSyntax::default())
}

/// `x-tidemark`: the extension key compose files and OpenAPI documents
/// leave free.
fn extension() -> DocPath {
    DocPath::key(&format!("x-{STAMP}"))
}

tidemark_files::preset! {
    /// A compose file's extension field: the schema version as
    /// `x-tidemark: 3` at the top level, which compose ignores.
    ComposeExtension => Path::new(extension())
}

tidemark_files::preset! {
    /// An OpenAPI document's specification extension: the schema version as
    /// `x-tidemark: 3` at the top level. Never the API's own `info.version`.
    OpenApiExtension => Path::new(extension())
}

tidemark_files::preset! {
    /// A Kubernetes object's annotation, the one place for a tool's own
    /// data (an unknown field is refused): the schema version as
    /// `metadata.annotations["tidemark.dev/schema"]`, a string, of a file
    /// of one object. In a stream ([`Yaml::stream`]) a document's is a
    /// [`Path`] of its own, from its index (`[1].metadata.annotations...`).
    K8sAnnotation => Path::new(
        DocPath::key("metadata")
            .child_key("annotations")
            .child_key(&format!("{STAMP}.dev/{}", tidemark_files::SCHEMA_KEY)),
    )
    .scheme(Scheme::DIGITS)
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
