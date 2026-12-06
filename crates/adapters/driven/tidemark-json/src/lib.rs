//! JSON and JSONC as a lossless form of `tidemark-files`, over
//! `jsonc-parser`'s syntax tree.
//!
//! - **Two dialects**, one form ([`Dialect`]): strict JSON (RFC 8259: no
//!   comment, no trailing comma, every other extension refused) and JSONC
//!   (comments, trailing commas: `tsconfig.json`, editors' settings).
//! - **Read** as a tree and as a type through `jsonc-parser`'s serde
//!   reader; a key the type does not model is ignored.
//! - **Written back** by editing the syntax tree the text was read into:
//!   a value is replaced in place, a new key appended to its object, an item
//!   inserted at its index, a key renamed in place; every comment, blank
//!   line and space no edit names stays, and the line ends the file has.
//!   A move is a removal and an insert: the moved entry's comments are not
//!   carried. A float JSON cannot hold (`NaN`, infinity) is refused.
//! - **Stamps**: strict JSON has no comments and, for a file a tool
//!   validates, often no room for a key of ours: [`PackageJson`] is the
//!   `package.json` preset (`"tidemark": {"schema": 3}`, a top-level key npm
//!   ignores), [`JsoncComment`] the JSONC comment (`// tidemark: 3`), and a
//!   strict file with neither keeps its version in a
//!   [`Sidecar`](tidemark_files::mapping::Sidecar).

use std::any::Any;
use std::io::{Read, Write};
use std::ops::Range;

use doc_path::{DocPath, Segment};
use jsonc_parser::ast;
use jsonc_parser::cst::{CstInputValue, CstNode, CstRootNode};
use jsonc_parser::{CollectOptions, CommentCollectionStrategy, ParseOptions};
use serde::de::DeserializeOwned;

use tidemark_files::comment::{CommentSyntax, Marker};
use tidemark_files::mapping::{stamp_table, Path};
use tidemark_files::{
    edit, read_text, write_text, Edit, FilesError, Loader, PreservesLayout, Source, Value, Writer,
};

/// Which JSON is read.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Dialect {
    /// RFC 8259: no comment, no trailing comma, nothing else.
    #[default]
    Json,
    /// Comments (`//`, `/* */`) and trailing commas too.
    Jsonc,
}

/// JSON, strict unless said.
#[derive(Clone, Copy, Debug)]
pub struct Json {
    dialect: Dialect,
}

impl Default for Json {
    fn default() -> Json {
        Json::strict()
    }
}

impl Json {
    /// Strict JSON.
    pub fn strict() -> Json {
        Json {
            dialect: Dialect::Json,
        }
    }

    /// JSONC.
    pub fn jsonc() -> Json {
        Json {
            dialect: Dialect::Jsonc,
        }
    }

    /// The dialect read.
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    fn options(&self) -> ParseOptions {
        let loose = self.dialect == Dialect::Jsonc;
        ParseOptions {
            allow_comments: loose,
            allow_trailing_commas: loose,
            allow_loose_object_property_names: false,
            allow_missing_commas: false,
            allow_single_quoted_strings: false,
            allow_hexadecimal_numbers: false,
            allow_unary_plus_numbers: false,
            allow_bare_decimal_point_numbers: false,
            allow_non_finite_numbers: false,
            allow_extended_string_escapes: false,
        }
    }

    fn name(&self) -> &'static str {
        match self.dialect {
            Dialect::Json => "json",
            Dialect::Jsonc => "jsonc",
        }
    }

    fn parse_error(&self, e: impl std::fmt::Display) -> FilesError {
        FilesError::parse(self.name(), e)
    }

    fn unsupported(&self, edit: &Edit) -> FilesError {
        FilesError::Unsupported {
            format: self.name().into(),
            edit: edit.word().into(),
            path: edit.path().to_string(),
        }
    }
}

impl Loader for Json {
    fn name(&self) -> &'static str {
        Json::name(self)
    }

    fn read(&self, input: &mut dyn Read) -> Result<Source, FilesError> {
        let text = read_text(input)?;
        let tree = jsonc_parser::parse_to_serde_value(&text, &self.options())
            .map_err(|e| self.parse_error(e))?;
        Ok(Source::new(text, tree))
    }

    fn typed<T: DeserializeOwned + Any>(&self, source: &Source) -> Result<T, FilesError> {
        jsonc_parser::parse_to_serde_value(source.text(), &self.options())
            .map_err(|e| self.parse_error(e))
    }
}

/// `text` as a JSON string, quoted and escaped.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A tree's value as the syntax tree's input; `None` for a float JSON
/// cannot hold.
fn input(value: &Value) -> Option<CstInputValue> {
    Some(match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Int(i) => CstInputValue::Number(i.to_string()),
        Value::UInt(u) => CstInputValue::Number(u.to_string()),
        Value::Float(f) if f.is_finite() => CstInputValue::Number(format!("{f:?}")),
        Value::Float(_) => return None,
        Value::Str(s) => CstInputValue::String(s.clone()),
        Value::Seq(items) => CstInputValue::Array(items.iter().map(input).collect::<Option<_>>()?),
        Value::Map(entries) => CstInputValue::Object(
            entries
                .iter()
                .map(|(k, v)| Some((k.clone(), input(v)?)))
                .collect::<Option<_>>()?,
        ),
    })
}

/// The node at `path`, from the root's value.
fn node_at(root: &CstRootNode, path: &DocPath) -> Option<CstNode> {
    path.segments()
        .iter()
        .try_fold(root.value()?, |node, segment| match segment {
            Segment::Key(key) => node.as_object()?.get(key)?.value(),
            Segment::Index(i) => node.as_array()?.elements().get(*i).cloned(),
            Segment::Virtual(_) => None,
        })
}

/// The node above `path`, and its last segment.
fn parent_of(root: &CstRootNode, path: &DocPath) -> Option<(CstNode, Segment)> {
    let (above, last) = path.split_last()?;
    Some((node_at(root, &above)?, last.clone()))
}

impl Json {
    fn apply_one(&self, root: &CstRootNode, tree: &Value, edit: &Edit) -> Result<(), FilesError> {
        let no_such = || FilesError::NoSuchPath {
            edit: edit.word().into(),
            path: edit.path().to_string(),
        };
        let value_of = |value: &Value| input(value).ok_or_else(|| self.unsupported(edit));
        match edit {
            Edit::Set { path, value } if path.is_root() => root.set_value(value_of(value)?),
            Edit::Set { path, value } => {
                let (parent, last) = parent_of(root, path).ok_or_else(no_such)?;
                match last {
                    Segment::Key(key) => parent
                        .as_object()
                        .and_then(|o| o.get(&key))
                        .ok_or_else(no_such)?
                        .set_value(value_of(value)?),
                    Segment::Virtual(_) => return Err(no_such()),
                    Segment::Index(_) => {
                        node_at(root, path)
                            .and_then(|n| replace(n, value_of(value).ok()?))
                            .ok_or_else(no_such)?;
                    }
                }
            }
            Edit::Insert { path, value } => self.insert(root, path, value_of(value)?, edit)?,
            Edit::Remove { path } => remove(root, path).ok_or_else(no_such)?,
            Edit::Rename { from, to } => {
                let (parent, last) = parent_of(root, from).ok_or_else(no_such)?;
                let Segment::Key(key) = last else {
                    return Err(no_such());
                };
                let name = parent
                    .as_object()
                    .and_then(|o| o.get(&key))
                    .and_then(|p| p.name())
                    .ok_or_else(no_such)?;
                match name {
                    jsonc_parser::cst::ObjectPropName::String(s) => s.set_raw_value(quoted(to)),
                    jsonc_parser::cst::ObjectPropName::Word(w) => w.set_raw_value(quoted(to)),
                }
            }
            Edit::Move { from, to } => {
                let moved = tree.get(from).ok_or_else(no_such)?;
                let moved = value_of(moved)?;
                remove(root, from).ok_or_else(no_such)?;
                self.insert(root, to, moved, edit)?;
            }
        }
        Ok(())
    }

    fn insert(
        &self,
        root: &CstRootNode,
        path: &DocPath,
        value: CstInputValue,
        edit: &Edit,
    ) -> Result<(), FilesError> {
        let no_such = || FilesError::NoSuchPath {
            edit: edit.word().into(),
            path: path.to_string(),
        };
        let (parent, last) = parent_of(root, path).ok_or_else(no_such)?;
        match last {
            Segment::Key(key) => {
                parent.as_object().ok_or_else(no_such)?.append(&key, value);
            }
            Segment::Index(i) => {
                parent.as_array().ok_or_else(no_such)?.insert(i, value);
            }
            Segment::Virtual(_) => return Err(no_such()),
        }
        Ok(())
    }
}

/// Replace the element `node` with `value`.
fn replace(node: CstNode, value: CstInputValue) -> Option<()> {
    use jsonc_parser::cst::{CstContainerNode, CstLeafNode};
    match node {
        CstNode::Container(CstContainerNode::Object(o)) => o.replace_with(value),
        CstNode::Container(CstContainerNode::Array(a)) => a.replace_with(value),
        CstNode::Leaf(CstLeafNode::StringLit(s)) => s.replace_with(value),
        CstNode::Leaf(CstLeafNode::NumberLit(n)) => n.replace_with(value),
        CstNode::Leaf(CstLeafNode::BooleanLit(b)) => b.replace_with(value),
        CstNode::Leaf(CstLeafNode::NullKeyword(n)) => n.replace_with(value),
        _ => None,
    }
    .map(drop)
}

/// Remove the entry or item at `path`.
fn remove(root: &CstRootNode, path: &DocPath) -> Option<()> {
    let (parent, last) = parent_of(root, path)?;
    match last {
        Segment::Key(key) => parent.as_object()?.get(&key)?.remove(),
        Segment::Index(_) => node_at(root, path)?.remove(),
        Segment::Virtual(_) => return None,
    }
    tidy_open(&parent);
    Some(())
}

/// The space the library leaves after the open bracket when the first item
/// of a one-line object or array is removed (`[1, 2]` to `[ 2]`), removed:
/// the bracket is again written against what follows it.
fn tidy_open(container: &CstNode) {
    let children = match container {
        CstNode::Container(c) => c.children(),
        CstNode::Leaf(_) => return,
    };
    let mut after_open = children.into_iter().skip(1);
    if let (Some(space), Some(next)) = (after_open.next(), after_open.next()) {
        if !next.is_trivia() || next.is_comment() {
            if let Some(space) = space.as_whitespace() {
                space.remove();
            }
        }
    }
}

impl Writer for Json {
    fn blank(&self) -> &'static str {
        "{}"
    }

    fn apply(
        &self,
        source: &Source,
        edits: &[Edit],
        output: &mut dyn Write,
    ) -> Result<(), FilesError> {
        let root =
            CstRootNode::parse(source.text(), &self.options()).map_err(|e| self.parse_error(e))?;
        let mut tree = source.tree().clone();
        for one in edits {
            self.apply_one(&root, &tree, one)?;
            edit::apply_one(&mut tree, one)?;
        }
        write_text(output, &root.to_string())
    }
}

impl PreservesLayout for Json {}

/// JSONC's comments, for a [`Marker`].
#[derive(Clone, Copy, Debug, Default)]
pub struct JsoncSyntax;

fn ast_at<'a>(value: &'a ast::Value<'a>, segment: &Segment) -> Option<(&'a ast::Value<'a>, usize)> {
    match (value, segment) {
        (ast::Value::Object(o), Segment::Key(key)) => {
            let prop = o.get(key)?;
            Some((&prop.value, prop.range.start))
        }
        (ast::Value::Array(a), Segment::Index(i)) => {
            let item = a.elements.get(*i)?;
            Some((item, jsonc_parser::common::Ranged::start(item)))
        }
        _ => None,
    }
}

impl CommentSyntax for JsoncSyntax {
    fn opener(&self) -> &'static str {
        "//"
    }

    fn comments(&self, text: &str) -> Result<Vec<Range<usize>>, FilesError> {
        let parsed = jsonc_parser::parse_to_ast(
            text,
            &CollectOptions {
                comments: CommentCollectionStrategy::AsTokens,
                tokens: true,
            },
            &Json::jsonc().options(),
        )
        .map_err(|e| Json::jsonc().parse_error(e))?;
        Ok(parsed
            .tokens
            .unwrap_or_default()
            .iter()
            .filter(|t| {
                matches!(
                    t.token,
                    jsonc_parser::tokens::Token::CommentLine(_)
                        | jsonc_parser::tokens::Token::CommentBlock(_)
                )
            })
            .map(|t| t.range.start..t.range.end)
            .collect())
    }

    fn key_offset(&self, text: &str, path: &DocPath) -> Result<Option<usize>, FilesError> {
        let parsed =
            jsonc_parser::parse_to_ast(text, &CollectOptions::default(), &Json::jsonc().options())
                .map_err(|e| Json::jsonc().parse_error(e))?;
        let Some(mut value) = parsed.value.as_ref() else {
            return Ok(None);
        };
        let mut at = None;
        for segment in path.segments() {
            let Some((next, start)) = ast_at(value, segment) else {
                return Ok(None);
            };
            value = next;
            at = Some(start);
        }
        Ok(at)
    }
}

/// A schema version in a JSONC comment: `// tidemark: 3` at the top of the
/// file ([`Marker::top`]), or on a key's line ([`Marker::next_to`]). For a JSONC file only: a
/// strict JSON form refuses the comment when the stamp is read back, and
/// nothing is written.
pub type CommentMarker = Marker<JsoncSyntax>;

tidemark_files::preset! {
    /// The JSONC comment stamp: `// tidemark: 3`, the schema version, at the
    /// top of the file (`tsconfig.json`, editors' settings).
    JsoncComment => Marker::top(JsoncSyntax)
}

tidemark_files::preset! {
    /// The `package.json` preset: the schema version as
    /// `"tidemark": {"schema": 3}` at the top level, a key npm leaves alone.
    /// Never the package's own `version`.
    PackageJson => Path::new(stamp_table(&[]))
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
