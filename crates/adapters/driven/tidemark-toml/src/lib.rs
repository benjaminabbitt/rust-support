//! TOML as a lossless form of `tidemark-files`, over `toml_edit`.
//!
//! - **Read** as a tree and as a type through `toml_edit`'s serde reader;
//!   a key the type does not model is ignored. The root is a table.
//! - **Written back** in place, two ways. When every edit sets a value the
//!   file already holds to a scalar, the value's own bytes are replaced and
//!   nothing else is touched (its quotes kept: a literal string stays
//!   literal where it can). Any other edit is made on `toml_edit`'s
//!   format-preserving document: a value's decor (the space around it and
//!   the comment after it) kept, a key renamed in its place, a new key
//!   appended to its table. A new table is a section of its own, except: a
//!   small table of values (at most three, its line within 80 characters)
//!   added under a section is a line in it (`dep = { pinned = true }`), and
//!   a new table holding only tables has no header of its own when it is at
//!   the top level or none of them is so written (the tables right under a
//!   new headerless table are sections). Either way the
//!   line ends the file has (`\r\n` or `\n`) and whether it ends in one are
//!   restored, and the text must read back as the edits leave the tree
//!   (`tidemark-files` checks), or nothing is written. TOML has no null,
//!   nor an integer above `i64::MAX`: an edit to one is refused.
//! - **Schema version stamps** in the places the ecosystems sanction:
//!   [`Pyproject`] (`[tool.tidemark] schema = 3`), [`CargoPackage`]
//!   (`[package.metadata.tidemark]`), [`CargoWorkspace`]
//!   (`[workspace.metadata.tidemark]`, a virtual workspace's), and
//!   [`TomlComment`] (`# tidemark: 3` at the top) for a file with no place
//!   of its own. Each holds the schema version only, never a package's own
//!   `version`.

use std::any::Any;
use std::io::{Read, Write};
use std::ops::Range;

use doc_path::{DocPath, Segment};
use serde::de::DeserializeOwned;
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Key, Table, TableLike};

use tidemark_files::comment::{CommentSyntax, Marker};
use tidemark_files::mapping::{stamp_table, Path};
use tidemark_files::{
    edit, read_text, write_text, Edit, FilesError, Loader, PreservesLayout, Source, Value, Writer,
};

/// The key serde gives a TOML datetime under, as a one-key table.
const DATETIME: &str = "$__toml_private_datetime";

/// TOML; the root is a table.
#[derive(Clone, Copy, Debug, Default)]
pub struct Toml;

fn parse_error(e: impl std::fmt::Display) -> FilesError {
    FilesError::parse("toml", e)
}

impl Loader for Toml {
    fn name(&self) -> &'static str {
        "toml"
    }

    fn read(&self, input: &mut dyn Read) -> Result<Source, FilesError> {
        let text = read_text(input)?;
        let tree = toml_edit::de::from_str(&text).map_err(parse_error)?;
        Ok(Source::new(text, tree))
    }

    fn typed<T: DeserializeOwned + Any>(&self, source: &Source) -> Result<T, FilesError> {
        toml_edit::de::from_str(source.text()).map_err(parse_error)
    }
}

fn unsupported(edit: &Edit) -> FilesError {
    FilesError::Unsupported {
        format: "toml".into(),
        edit: edit.word().into(),
        path: edit.path().to_string(),
    }
}

fn no_such(edit: &Edit) -> FilesError {
    FilesError::NoSuchPath {
        edit: edit.word().into(),
        path: edit.path().to_string(),
    }
}

/// A tree's value as a TOML value (inline: an array, an inline table);
/// `None` for what TOML cannot hold.
fn value_of(value: &Value) -> Option<toml_edit::Value> {
    Some(match value {
        Value::Null | Value::UInt(_) => return None,
        Value::Bool(b) => (*b).into(),
        Value::Int(i) => (*i).into(),
        Value::Float(f) => (*f).into(),
        Value::Str(s) => s.as_str().into(),
        Value::Seq(items) => {
            let mut array = Array::new();
            for item in items {
                array.push(value_of(item)?);
            }
            array.into()
        }
        Value::Map(entries) => match entries.as_slice() {
            [(key, Value::Str(text))] if key == DATETIME => {
                toml_edit::Value::from(text.parse::<toml_edit::Datetime>().ok()?)
            }
            _ => {
                let mut table = InlineTable::new();
                for (k, v) in entries {
                    table.insert(k, value_of(v)?);
                }
                table.into()
            }
        },
    })
}

/// Whether a tree's value is a table that is no datetime.
fn is_table(value: &Value) -> bool {
    matches!(value, Value::Map(entries) if !matches!(entries.as_slice(), [(k, _)] if k == DATETIME))
}

/// A tree's value as an item under a table section: a table its own
/// section, a non-empty list of tables an array of tables, anything else
/// a value.
fn item_of(value: &Value) -> Option<Item> {
    match value {
        Value::Map(entries) if is_table(value) => {
            let mut table = Table::new();
            for (k, v) in entries {
                table.insert(k, item_of(v)?);
            }
            Some(Item::Table(table))
        }
        Value::Seq(items) if !items.is_empty() && items.iter().all(is_table) => {
            let mut tables = ArrayOfTables::new();
            for item in items {
                let Some(Item::Table(table)) = item_of(item) else {
                    return None;
                };
                tables.push(table);
            }
            Some(Item::ArrayOfTables(tables))
        }
        _ => value_of(value).map(Item::Value),
    }
}

/// Most values a new table may hold and still be written inline.
const INLINE_MAX_KEYS: usize = 3;
/// The widest line (`key = { ... }`) a new inline table may make.
const INLINE_MAX_WIDTH: usize = 80;

/// Where a new table is put.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// At the top level.
    Top,
    /// In a section: a table with a header.
    Section,
    /// In a table with no header.
    Headerless,
}

/// A new table's form, at `key`, put at `place`: inline when it is a small
/// table of values in a section. Else a section, its own tables shaped the
/// same way; one holding only tables has no header when it is at the top
/// level or none of them is inline.
fn shaped(key: &str, item: Item, place: Place) -> Item {
    let Item::Table(mut table) = item else {
        return item;
    };
    if place == Place::Section {
        if let Some(inline) = small_inline(key, &table) {
            return Item::Value(inline.into());
        }
    }
    let only_tables = !table.is_empty() && table.iter().all(|(_, item)| item.is_table());
    let headerless = only_tables
        && (place == Place::Top
            || !table.iter().any(|(k, item)| {
                item.as_table()
                    .is_some_and(|t| small_inline(k, t).is_some())
            }));
    let inner = if headerless {
        Place::Headerless
    } else {
        Place::Section
    };
    // Each entry taken out and put back in turn: the order is kept.
    let keys: Vec<String> = table.iter().map(|(k, _)| k.to_string()).collect();
    for k in keys {
        if let Some(child) = table.remove(&k) {
            table.insert(&k, shaped(&k, child, inner));
        }
    }
    table.set_implicit(headerless);
    Item::Table(table)
}

/// `table` inline, when it holds only values, few enough, and its line is
/// narrow enough.
fn small_inline(key: &str, table: &Table) -> Option<InlineTable> {
    if table.len() > INLINE_MAX_KEYS || !table.iter().all(|(_, item)| item.is_value()) {
        return None;
    }
    let mut inline = table.clone().into_inline_table();
    inline.fmt();
    let line = format!("{} = {inline}", Key::new(key).display_repr());
    (line.chars().count() <= INLINE_MAX_WIDTH).then_some(inline)
}

/// One step into an item.
fn step_mut<'a>(item: &'a mut Item, segment: &Segment) -> Option<&'a mut Item> {
    match segment {
        // Not `Item::get_mut`, which inserts what it does not find.
        Segment::Key(key) => item.as_table_like_mut()?.get_mut(key),
        Segment::Index(i) => item.get_mut(*i),
    }
}

fn item_at<'a>(doc: &'a mut DocumentMut, path: &DocPath) -> Option<&'a mut Item> {
    path.segments()
        .iter()
        .try_fold(doc.as_item_mut(), |item, segment| step_mut(item, segment))
}

/// What holds an entry: a table, or an array of values or of tables.
enum Holder<'a> {
    Table(&'a mut dyn TableLike),
    Array(&'a mut Array),
    Tables(&'a mut ArrayOfTables),
}

fn holder(item: &mut Item) -> Option<Holder<'_>> {
    match item {
        Item::ArrayOfTables(tables) => Some(Holder::Tables(tables)),
        Item::Value(toml_edit::Value::Array(array)) => Some(Holder::Array(array)),
        other => other.as_table_like_mut().map(Holder::Table),
    }
}

/// Take the entry at `path` out, with its key (for a table's entry).
fn take(
    doc: &mut DocumentMut,
    path: &DocPath,
    edit: &Edit,
) -> Result<(Option<Key>, Item), FilesError> {
    let (above, last) = path.split_last().ok_or_else(|| no_such(edit))?;
    let parent = item_at(doc, &above).ok_or_else(|| no_such(edit))?;
    match (holder(parent).ok_or_else(|| no_such(edit))?, last) {
        (Holder::Table(table), Segment::Key(key)) => {
            let found = table.key(key).cloned();
            let item = table.remove(key).ok_or_else(|| no_such(edit))?;
            Ok((found, item))
        }
        (Holder::Array(array), Segment::Index(i)) if *i < array.len() => {
            let removed = array.remove(*i);
            // The first item's space before it is the array's, not the
            // item's: the next item takes it, so `[1, 2]` is `[2]`, not `[ 2]`.
            if *i == 0 {
                if let (Some(next), Some(prefix)) = (array.get_mut(0), removed.decor().prefix()) {
                    next.decor_mut().set_prefix(prefix.clone());
                }
            }
            Ok((None, Item::Value(removed)))
        }
        (Holder::Tables(tables), Segment::Index(i)) if *i < tables.len() => {
            Ok((None, Item::Table(tables.remove(*i))))
        }
        _ => Err(no_such(edit)),
    }
}

/// An item as a value an inline place holds: a table inline, an array of
/// tables an array of inline tables.
fn inline_item(item: Item) -> Option<Item> {
    match item {
        Item::Table(table) => Some(Item::Value(table.into_inline_table().into())),
        Item::ArrayOfTables(tables) => Some(Item::Value(tables.into_array().into())),
        Item::None => None,
        value @ Item::Value(_) => Some(value),
    }
}

/// Put `item` at `path`, new there; `key` its formatted key, for a table's
/// entry that keeps one.
fn put(
    doc: &mut DocumentMut,
    path: &DocPath,
    key: Option<Key>,
    item: Item,
    edit: &Edit,
) -> Result<(), FilesError> {
    let (above, last) = path.split_last().ok_or_else(|| no_such(edit))?;
    let parent = item_at(doc, &above).ok_or_else(|| no_such(edit))?;
    let inline = !matches!(parent, Item::Table(_));
    match (holder(parent).ok_or_else(|| no_such(edit))?, last) {
        (Holder::Table(table), Segment::Key(name)) => {
            let item = if inline {
                inline_item(item).ok_or_else(|| unsupported(edit))?
            } else {
                item
            };
            let key = match key {
                Some(old) => Key::new(name.as_str()).with_leaf_decor(old.leaf_decor().clone()),
                None => Key::new(name.as_str()),
            };
            table.entry_format(&key).or_insert(item);
            Ok(())
        }
        (Holder::Array(array), Segment::Index(i)) if *i <= array.len() => {
            let Some(Item::Value(value)) = inline_item(item) else {
                return Err(unsupported(edit));
            };
            array.insert(*i, value);
            Ok(())
        }
        (Holder::Tables(tables), Segment::Index(i)) if *i <= tables.len() => {
            let Item::Table(table) = item else {
                return Err(unsupported(edit));
            };
            tables.insert(*i, table);
            Ok(())
        }
        _ => Err(no_such(edit)),
    }
}

/// Rename the key at `from` to `to` in its table, in its place: the table's
/// entries taken out and put back in order, the one key renamed, every
/// key's and value's formatting kept.
fn rename(doc: &mut DocumentMut, from: &DocPath, to: &str, edit: &Edit) -> Result<(), FilesError> {
    let (above, last) = from.split_last().ok_or_else(|| no_such(edit))?;
    let Segment::Key(old) = last else {
        return Err(no_such(edit));
    };
    let parent = item_at(doc, &above).ok_or_else(|| no_such(edit))?;
    let table = parent.as_table_like_mut().ok_or_else(|| no_such(edit))?;
    if !table.contains_key(old) {
        return Err(no_such(edit));
    }
    let keys: Vec<String> = table.iter().map(|(k, _)| k.to_string()).collect();
    let mut entries = Vec::new();
    for k in &keys {
        let key = table
            .key(k)
            .cloned()
            .unwrap_or_else(|| Key::new(k.as_str()));
        if let Some(item) = table.remove(k) {
            entries.push((key, item));
        }
    }
    for (key, item) in entries {
        let key = if key.get() == old {
            Key::new(to)
                .with_leaf_decor(key.leaf_decor().clone())
                .with_dotted_decor(key.dotted_decor().clone())
        } else {
            key
        };
        table.entry_format(&key).or_insert(item);
    }
    Ok(())
}

fn set(
    doc: &mut DocumentMut,
    path: &DocPath,
    value: &Value,
    edit: &Edit,
) -> Result<(), FilesError> {
    let item = item_at(doc, path).ok_or_else(|| no_such(edit))?;
    match item {
        Item::Value(old) => {
            let mut new = value_of(value).ok_or_else(|| unsupported(edit))?;
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
        other => *other = item_of(value).ok_or_else(|| unsupported(edit))?,
    }
    Ok(())
}

fn apply_one(doc: &mut DocumentMut, tree: &Value, edit: &Edit) -> Result<(), FilesError> {
    if edit.path().is_root() {
        return Err(unsupported(edit));
    }
    match edit {
        Edit::Set { path, value } => set(doc, path, value, edit),
        Edit::Insert { path, value } => {
            let item = item_of(value).ok_or_else(|| unsupported(edit))?;
            let item = match path.split_last() {
                Some((above, Segment::Key(key))) => {
                    let place = if above.is_root() {
                        Place::Top
                    } else if item_at(doc, &above)
                        .and_then(|i| i.as_table())
                        .is_some_and(|t| !t.is_implicit())
                    {
                        Place::Section
                    } else {
                        Place::Headerless
                    };
                    shaped(key, item, place)
                }
                _ => item,
            };
            put(doc, path, None, item, edit)
        }
        Edit::Remove { path } => take(doc, path, edit).map(drop),
        Edit::Rename { from, to } => rename(doc, from, to, edit),
        Edit::Move { from, to } => {
            tree.get(from).ok_or_else(|| no_such(edit))?;
            let (key, item) = take(doc, from, edit)?;
            put(doc, to, key, item, edit)
        }
    }
}

/// `text` with its line ends and its final newline made as `original`'s.
fn line_ends_as(original: &str, text: &str) -> String {
    let crlf = original.contains("\r\n");
    let newline = if crlf { "\r\n" } else { "\n" };
    let mut text = if crlf {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text.to_string()
    };
    if !original.ends_with('\n') {
        while let Some(cut) = text.strip_suffix(newline) {
            text.truncate(cut.len());
        }
    } else if !text.ends_with('\n') {
        text.push_str(newline);
    }
    text
}

/// The span of the value at `path` in the parsed `doc`.
fn value_span(doc: &toml_edit::Document<&str>, path: &DocPath) -> Option<Range<usize>> {
    let mut item = doc.as_item();
    for segment in path.segments() {
        item = match segment {
            Segment::Key(key) => item.as_table_like()?.get(key)?,
            Segment::Index(i) => item.get(*i)?,
        };
    }
    item.as_value()?.span()
}

/// A scalar as TOML text, quoted as `like` (the bytes it replaces) is
/// where it can be: a literal string stays literal.
fn scalar_text(value: &Value, like: &str) -> Option<String> {
    let mut rendered = value_of(value)?;
    if matches!(
        rendered,
        toml_edit::Value::Array(_) | toml_edit::Value::InlineTable(_)
    ) {
        return None;
    }
    if let Value::Str(s) = value {
        let literal = like.starts_with('\'') && !like.starts_with("'''");
        if literal && !s.contains('\'') && !s.chars().any(char::is_control) {
            return Some(format!("'{s}'"));
        }
    }
    rendered.decor_mut().clear();
    Some(rendered.to_string())
}

/// Every edit a set of an existing value to a scalar: each value's own bytes
/// replaced in `original`; `None` when any is not.
fn splice(original: &str, edits: &[Edit]) -> Option<String> {
    let doc = toml_edit::Document::parse(original).ok()?;
    let mut spans = Vec::new();
    for one in edits {
        let Edit::Set { path, value } = one else {
            return None;
        };
        let span = value_span(&doc, path)?;
        let text = scalar_text(value, &original[span.clone()])?;
        spans.push((span, text));
    }
    spans.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    // Two sets of one value: made on the document instead, the last one
    // winning.
    if spans.windows(2).any(|w| w[0].0 == w[1].0) {
        return None;
    }
    let mut out = original.to_string();
    for (span, text) in spans {
        out.replace_range(span, &text);
    }
    Some(out)
}

impl Writer for Toml {
    fn blank(&self) -> &'static str {
        ""
    }

    fn apply(
        &self,
        source: &Source,
        edits: &[Edit],
        output: &mut dyn Write,
    ) -> Result<(), FilesError> {
        write_text(output, &edited(source, edits)?)
    }
}

/// `source`'s text with `edits` made.
fn edited(source: &Source, edits: &[Edit]) -> Result<String, FilesError> {
    let original = source.text();
    if let Some(spliced) = splice(original, edits) {
        return Ok(spliced);
    }
    let mut doc: DocumentMut = original.parse().map_err(parse_error)?;
    let mut tree = source.tree().clone();
    for one in edits {
        apply_one(&mut doc, &tree, one)?;
        edit::apply_one(&mut tree, one)?;
    }
    Ok(line_ends_as(original, &doc.to_string()))
}

impl PreservesLayout for Toml {}

/// TOML's comments, for a [`Marker`]: a `#` outside a key and a string,
/// to the line's end.
#[derive(Clone, Copy, Debug, Default)]
pub struct TomlSyntax;

/// The spans of every key and string, where a `#` is text.
fn quoted_spans(item: &Item, spans: &mut Vec<Range<usize>>) {
    match item {
        Item::Value(value) => value_spans(value, spans),
        Item::Table(table) => table_spans(table, spans),
        Item::ArrayOfTables(tables) => tables.iter().for_each(|t| table_spans(t, spans)),
        Item::None => {}
    }
}

fn table_spans(table: &dyn TableLike, spans: &mut Vec<Range<usize>>) {
    for (key, item) in table.iter() {
        spans.extend(table.key(key).and_then(Key::span));
        quoted_spans(item, spans);
    }
}

fn value_spans(value: &toml_edit::Value, spans: &mut Vec<Range<usize>>) {
    match value {
        toml_edit::Value::String(s) => spans.extend(s.span()),
        toml_edit::Value::Array(array) => array.iter().for_each(|v| value_spans(v, spans)),
        toml_edit::Value::InlineTable(table) => table_spans(table, spans),
        _ => {}
    }
}

impl CommentSyntax for TomlSyntax {
    fn opener(&self) -> &'static str {
        "#"
    }

    fn comments(&self, text: &str) -> Result<Vec<Range<usize>>, FilesError> {
        let doc = toml_edit::Document::parse(text).map_err(parse_error)?;
        let mut quoted = Vec::new();
        quoted_spans(doc.as_item(), &mut quoted);
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(n) = text[at..].find('#') {
            let start = at + n;
            if quoted.iter().any(|q| q.contains(&start)) {
                at = start + 1;
                continue;
            }
            let end = text[start..]
                .find(['\r', '\n'])
                .map_or(text.len(), |e| start + e);
            found.push(start..end);
            at = end;
        }
        Ok(found)
    }

    fn key_offset(&self, text: &str, path: &DocPath) -> Result<Option<usize>, FilesError> {
        let doc = toml_edit::Document::parse(text).map_err(parse_error)?;
        let Some((above, Segment::Key(key))) = path.split_last() else {
            return Ok(None);
        };
        let mut item = doc.as_item();
        for segment in above.segments() {
            let next = match segment {
                Segment::Key(k) => item.as_table_like().and_then(|t| t.get(k)),
                Segment::Index(i) => item.get(*i),
            };
            let Some(next) = next else {
                return Ok(None);
            };
            item = next;
        }
        Ok(item
            .as_table_like()
            .and_then(|t| t.key(key))
            .and_then(Key::span)
            .map(|span| span.start))
    }
}

/// A schema version in a TOML comment: `# tidemark: 3` at the top of the
/// file ([`Marker::top`]), or on a key's line ([`Marker::next_to`]).
pub type CommentMarker = Marker<TomlSyntax>;

tidemark_files::preset! {
    /// The TOML comment stamp: `# tidemark: 3`, the schema version, at the
    /// top of a file with no place of its own for it.
    TomlComment => Marker::top(TomlSyntax)
}

tidemark_files::preset! {
    /// `pyproject.toml`'s place for a tool (PEP 518): the schema version as
    /// `[tool.tidemark] schema = 3`. Never the project's own `version`.
    Pyproject => Path::new(stamp_table(&["tool"]))
}

tidemark_files::preset! {
    /// A package's `Cargo.toml`, in the table cargo leaves to tools: the
    /// schema version as `[package.metadata.tidemark] schema = 3`. Never the
    /// package's own `version`.
    CargoPackage => Path::new(stamp_table(&["package", "metadata"]))
}

tidemark_files::preset! {
    /// A virtual workspace's `Cargo.toml`, which has no `[package]`: the
    /// schema version as `[workspace.metadata.tidemark] schema = 3`.
    CargoWorkspace => Path::new(stamp_table(&["workspace", "metadata"]))
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
