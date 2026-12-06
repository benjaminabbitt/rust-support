//! The edits that turn a document into another, knowing no format: what a
//! lossless form applies to its own syntax tree, so every byte the edits do
//! not name stays as it was.
//!
//! - [`diff`] finds the edits between two trees: [`Edit::Set`] where a value
//!   changed, [`Edit::Insert`] for a key or an item that is new,
//!   [`Edit::Remove`] for one that is gone. Mappings are matched by key and
//!   recursed into, sequences item by item, so a change deep down is one
//!   `Set` deep down, and its neighbours are not named.
//! - [`Edit::Rename`] and [`Edit::Move`] are never found by a diff (it sees a
//!   key removed and another inserted at the end, and would lose the key's
//!   place and its comments): a migration step says them
//!   ([`Layout::step_edits`](crate::Layout::step_edits)), and they are made
//!   before the diff is taken.
//! - [`apply`] makes the edits on a tree: the reference every form's edit of
//!   its own text is checked against.
//!
//! **Only what the type models is diffed.** A write-back diffs the old
//! object (the text read as its version's type, then serialized) against the
//! new one, never the text's whole tree against the object: a key the types
//! do not model is in neither, so no edit names it, at any depth. The edits
//! are then fitted to the document as it is ([`fit`]): an insert of a key the
//! document already has (the old type did not model it, the new one does) is
//! a set; a removal of what the document does not hold is nothing.

use doc_path::{DocPath, Segment};

use crate::{FilesError, Value};

/// One change to a document.
#[derive(Clone, PartialEq, Debug)]
pub enum Edit {
    /// The value at `path`, which is there, is now `value`.
    Set { path: DocPath, value: Value },
    /// `value` is new at `path`: a key the mapping above does not have,
    /// added after its last entry, or an item put at that index of the
    /// sequence above, the ones from it on moving down one.
    Insert { path: DocPath, value: Value },
    /// The entry or item at `path` is gone.
    Remove { path: DocPath },
    /// The key at `from` is now `to`, in its place, its value and comments
    /// kept.
    Rename { from: DocPath, to: String },
    /// The entry or item at `from` is now at `to` (a key of another
    /// mapping, or an index of a sequence), its value kept, and its comments
    /// where the form can carry them.
    Move { from: DocPath, to: DocPath },
}

impl Edit {
    /// The edit's word, as errors say it (`set`, `insert`, `remove`,
    /// `rename`, `move`).
    pub fn word(&self) -> &'static str {
        match self {
            Edit::Set { .. } => "set",
            Edit::Insert { .. } => "insert",
            Edit::Remove { .. } => "remove",
            Edit::Rename { .. } => "rename",
            Edit::Move { .. } => "move",
        }
    }

    /// The path the edit acts on (the source of a rename or a move).
    pub fn path(&self) -> &DocPath {
        match self {
            Edit::Set { path, .. } | Edit::Insert { path, .. } | Edit::Remove { path } => path,
            Edit::Rename { from, .. } | Edit::Move { from, .. } => from,
        }
    }
}

/// The edits that make `old` into `new`, in an order [`apply`] takes:
/// removals from a sequence from its end, so the indexes before stay true.
pub fn diff(old: &Value, new: &Value) -> Vec<Edit> {
    let mut edits = Vec::new();
    diff_at(&DocPath::root(), old, new, &mut edits);
    edits
}

fn diff_at(path: &DocPath, old: &Value, new: &Value, edits: &mut Vec<Edit>) {
    if old.same(new) {
        return;
    }
    match (old, new) {
        (Value::Map(was), Value::Map(now)) => {
            for (key, _) in was.iter().filter(|(k, _)| new.entry(k).is_none()) {
                edits.push(Edit::Remove {
                    path: path.child_key(key),
                });
            }
            for (key, value) in now {
                match old.entry(key) {
                    Some(before) => diff_at(&path.child_key(key), before, value, edits),
                    None => edits.push(Edit::Insert {
                        path: path.child_key(key),
                        value: value.clone(),
                    }),
                }
            }
        }
        (Value::Seq(was), Value::Seq(now)) => {
            for (i, (before, after)) in was.iter().zip(now).enumerate() {
                diff_at(&path.child_index(i), before, after, edits);
            }
            for i in (now.len()..was.len()).rev() {
                edits.push(Edit::Remove {
                    path: path.child_index(i),
                });
            }
            for (i, value) in now.iter().enumerate().skip(was.len()) {
                edits.push(Edit::Insert {
                    path: path.child_index(i),
                    value: value.clone(),
                });
            }
        }
        _ => edits.push(Edit::Set {
            path: path.clone(),
            value: new.clone(),
        }),
    }
}

fn no_such(edit: &Edit, path: &DocPath) -> FilesError {
    FilesError::NoSuchPath {
        edit: edit.word().into(),
        path: path.to_string(),
    }
}

/// The container above `path` and the last segment: what an insert, a
/// removal, a rename or a move acts on.
fn parent<'a>(
    tree: &'a mut Value,
    edit: &Edit,
    path: &DocPath,
) -> Result<(&'a mut Value, Segment), FilesError> {
    let (above, last) = path.split_last().ok_or_else(|| no_such(edit, path))?;
    let last = last.clone();
    let container = tree.get_mut(&above).ok_or_else(|| no_such(edit, path))?;
    Ok((container, last))
}

/// Take the entry or item at `path` out of `tree`.
fn take(tree: &mut Value, edit: &Edit, path: &DocPath) -> Result<Value, FilesError> {
    let (container, last) = parent(tree, edit, path)?;
    match (container, last) {
        (Value::Map(entries), Segment::Key(key)) => {
            let i = entries
                .iter()
                .position(|(k, _)| *k == key)
                .ok_or_else(|| no_such(edit, path))?;
            Ok(entries.remove(i).1)
        }
        (Value::Seq(items), Segment::Index(i)) if i < items.len() => Ok(items.remove(i)),
        _ => Err(no_such(edit, path)),
    }
}

/// Put `value` at `path`, which must be new there.
fn put(tree: &mut Value, edit: &Edit, path: &DocPath, value: Value) -> Result<(), FilesError> {
    let (container, last) = parent(tree, edit, path)?;
    match (container, last) {
        (Value::Map(entries), Segment::Key(key)) => {
            if entries.iter().any(|(k, _)| *k == key) {
                return Err(FilesError::PathTaken {
                    edit: edit.word().into(),
                    path: path.to_string(),
                });
            }
            entries.push((key, value));
            Ok(())
        }
        (Value::Seq(items), Segment::Index(i)) if i <= items.len() => {
            items.insert(i, value);
            Ok(())
        }
        _ => Err(no_such(edit, path)),
    }
}

/// Make one edit on `tree`.
///
/// # Errors
/// [`FilesError::NoSuchPath`] for an edit naming what the tree does not
/// hold (a set or a removal of nothing, an insert under nothing, an index
/// past the end), [`FilesError::PathTaken`] for an insert, a rename or a move
/// onto a key that is there.
pub fn apply_one(tree: &mut Value, edit: &Edit) -> Result<(), FilesError> {
    match edit {
        Edit::Set { path, value } => {
            *tree.get_mut(path).ok_or_else(|| no_such(edit, path))? = value.clone();
            Ok(())
        }
        Edit::Insert { path, value } => put(tree, edit, path, value.clone()),
        Edit::Remove { path } => take(tree, edit, path).map(drop),
        Edit::Rename { from, to } => {
            let (container, last) = parent(tree, edit, from)?;
            let (Value::Map(entries), Segment::Key(key)) = (container, last) else {
                return Err(no_such(edit, from));
            };
            if entries.iter().any(|(k, _)| k == to) {
                return Err(FilesError::PathTaken {
                    edit: edit.word().into(),
                    path: from
                        .split_last()
                        .map_or_else(DocPath::root, |p| p.0)
                        .child_key(to)
                        .to_string(),
                });
            }
            let entry = entries
                .iter_mut()
                .find(|(k, _)| *k == key)
                .ok_or_else(|| no_such(edit, from))?;
            entry.0.clone_from(to);
            Ok(())
        }
        Edit::Move { from, to } => {
            let value = take(tree, edit, from)?;
            put(tree, edit, to, value)
        }
    }
}

/// Make the edits on `tree`, in order.
///
/// # Errors
/// [`apply_one`]'s, for the first edit that cannot be made.
pub fn apply(tree: &mut Value, edits: &[Edit]) -> Result<(), FilesError> {
    edits.iter().try_for_each(|edit| apply_one(tree, edit))
}

/// The edits fitted to `document`, the tree the text holds (every key, the
/// ones no type models too), and that tree as they leave it: what the form
/// is asked to make, and what its text must then read as.
///
/// - A set of a value the document already holds is dropped; one of a key
///   it lacks under a mapping it has is an insert.
/// - An insert of a key the document has is a set.
/// - A removal, a rename or a move of what the document does not hold is
///   dropped.
/// - An edit below a mapping the document lacks inserts, instead, the
///   lacking mapping's value from `new`, the whole new tree the edits were
///   taken towards (a type's default, written for the first time).
///
/// # Errors
/// [`apply_one`]'s, for an edit that still cannot be made.
pub fn fit(
    document: &Value,
    new: &Value,
    edits: Vec<Edit>,
) -> Result<(Vec<Edit>, Value), FilesError> {
    let mut tree = document.clone();
    let mut fitted = Vec::new();
    for edit in edits {
        let Some(edit) = fit_one(&tree, new, edit) else {
            continue;
        };
        apply_one(&mut tree, &edit)?;
        fitted.push(edit);
    }
    Ok((fitted, tree))
}

/// The shallowest path above (or at) `path` the tree lacks, if any.
fn first_missing(tree: &Value, path: &DocPath) -> Option<DocPath> {
    let mut at = DocPath::root();
    for segment in path.segments() {
        at = at.with(segment.clone());
        if tree.get(&at).is_none() {
            return Some(at);
        }
    }
    None
}

/// `value` under the keys of `rest`, outermost first; `None` when an index
/// is among them (a sequence is not made up) or a virtual segment (no
/// stored node is under it).
fn nest(rest: &[Segment], value: Value) -> Option<Value> {
    rest.iter()
        .rev()
        .try_fold(value, |inner, segment| match segment {
            Segment::Key(key) => Some(Value::Map(vec![(key.clone(), inner)])),
            Segment::Index(_) | Segment::Virtual(_) => None,
        })
}

fn fit_one(tree: &Value, new: &Value, edit: Edit) -> Option<Edit> {
    match edit {
        Edit::Set { path, value } => match tree.get(&path) {
            Some(held) if held.same(&value) => None,
            Some(_) => Some(Edit::Set { path, value }),
            None => missing(tree, new, path, value),
        },
        Edit::Insert { path, value } => match (tree.get(&path), path.segments().last()) {
            (Some(held), Some(Segment::Key(_))) if held.same(&value) => None,
            (Some(_), Some(Segment::Key(_))) => Some(Edit::Set { path, value }),
            _ => missing(tree, new, path, value),
        },
        Edit::Remove { ref path }
        | Edit::Rename { from: ref path, .. }
        | Edit::Move { from: ref path, .. } => tree.get(path).is_some().then_some(edit),
    }
}

/// An edit of `path`, which the tree lacks: an insert of it when the
/// container above is there, else an insert of the shallowest missing
/// mapping, its value from `new` or, where `new` lacks it too (a stamp, which
/// no object carries), the mappings down to `value`.
fn missing(tree: &Value, new: &Value, path: DocPath, value: Value) -> Option<Edit> {
    let above = path.split_last().map(|(p, _)| p)?;
    let Some(lacking) = first_missing(tree, &above) else {
        return Some(Edit::Insert { path, value });
    };
    let below = &path.segments()[lacking.segments().len()..];
    let value = match new.get(&lacking) {
        Some(made) => made.clone(),
        None => nest(below, value)?,
    };
    Some(Edit::Insert {
        path: lacking,
        value,
    })
}

#[cfg(test)]
#[path = "edit.test.rs"]
mod tests;
