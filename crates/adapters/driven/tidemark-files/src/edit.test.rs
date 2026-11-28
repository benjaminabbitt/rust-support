use super::{apply, apply_one, diff, fit, Edit};
use crate::{DocPath, FilesError, Value};

fn tree(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn p(text: &str) -> DocPath {
    DocPath::parse(text).unwrap()
}

fn set(path: &str, value: &str) -> Edit {
    Edit::Set {
        path: p(path),
        value: tree(value),
    }
}

fn insert(path: &str, value: &str) -> Edit {
    Edit::Insert {
        path: p(path),
        value: tree(value),
    }
}

fn remove(path: &str) -> Edit {
    Edit::Remove { path: p(path) }
}

#[test]
fn a_diff_names_only_what_changed_deep_down() {
    let old = tree(r#"{"a": 1, "b": {"c": 2, "d": [1, 2, 3]}, "gone": true, "same": "x"}"#);
    let new = tree(r#"{"a": 1, "b": {"c": 3, "d": [1, 9]}, "same": "x", "new": [1]}"#);
    assert_eq!(
        diff(&old, &new),
        [
            remove("gone"),
            set("b.c", "3"),
            set("b.d[1]", "9"),
            remove("b.d[2]"),
            insert("new", "[1]"),
        ]
    );
    assert_eq!(diff(&old, &old), []);
    assert_eq!(
        diff(&tree("[1]"), &tree("[1, 2, 3]")),
        [insert("[1]", "2"), insert("[2]", "3")]
    );
    assert_eq!(
        diff(&tree("[1, 2, 3]"), &tree("[1]")),
        [remove("[2]"), remove("[1]")]
    );
    assert_eq!(diff(&tree("1"), &tree("{}")), [set("", "{}")]);
    assert_eq!(diff(&tree("1"), &tree("1.0")), []);
}

#[test]
fn applying_a_diff_makes_the_new_tree() {
    let old = tree(r#"{"a": [1, 2, {"x": 1}], "b": {"c": null}}"#);
    let new = tree(r#"{"a": [1, {"x": 2}], "b": {"c": [], "d": 1}, "e": "f"}"#);
    let mut made = old.clone();
    apply(&mut made, &diff(&old, &new)).unwrap();
    assert!(made.same(&new));
}

#[test]
fn a_rename_keeps_the_place_and_a_move_puts_it_at_the_end() {
    let mut t = tree(r#"{"a": 1, "b": 2, "c": {"d": 3}}"#);
    apply_one(
        &mut t,
        &Edit::Rename {
            from: p("a"),
            to: "z".into(),
        },
    )
    .unwrap();
    assert_eq!(t, tree(r#"{"z": 1, "b": 2, "c": {"d": 3}}"#));
    apply_one(
        &mut t,
        &Edit::Move {
            from: p("z"),
            to: p("c.z"),
        },
    )
    .unwrap();
    assert_eq!(t, tree(r#"{"b": 2, "c": {"d": 3, "z": 1}}"#));
    apply_one(
        &mut t,
        &Edit::Move {
            from: p("b"),
            to: p("c.l"),
        },
    )
    .unwrap();
    let mut list = tree(r#"{"l": [1, 2]}"#);
    apply_one(
        &mut list,
        &Edit::Move {
            from: p("l[1]"),
            to: p("l[0]"),
        },
    )
    .unwrap();
    assert_eq!(list, tree(r#"{"l": [2, 1]}"#));
    apply_one(&mut list, &insert("l[2]", "3")).unwrap();
    assert_eq!(list, tree(r#"{"l": [2, 1, 3]}"#));
}

#[test]
fn an_edit_of_what_is_not_there_says_so() {
    let no_such = |edit: &str, path: &str| FilesError::NoSuchPath {
        edit: edit.into(),
        path: path.into(),
    };
    let taken = |edit: &str, path: &str| FilesError::PathTaken {
        edit: edit.into(),
        path: path.into(),
    };
    let t = tree(r#"{"a": 1, "b": 2, "l": [1]}"#);
    let fails = |edit: Edit| apply_one(&mut t.clone(), &edit).unwrap_err();
    assert_eq!(fails(set("z", "1")), no_such("set", "z"));
    assert_eq!(fails(remove("z")), no_such("remove", "z"));
    assert_eq!(fails(remove("")), no_such("remove", ""));
    assert_eq!(fails(remove("l[1]")), no_such("remove", "l[1]"));
    assert_eq!(fails(remove("a.b")), no_such("remove", "a.b"));
    assert_eq!(fails(insert("a", "1")), taken("insert", "a"));
    assert_eq!(fails(insert("l[2]", "1")), no_such("insert", "l[2]"));
    assert_eq!(fails(insert("z.y", "1")), no_such("insert", "z.y"));
    assert_eq!(fails(insert("l.k", "1")), no_such("insert", "l.k"));
    assert_eq!(
        fails(Edit::Rename {
            from: p("a"),
            to: "b".into()
        }),
        taken("rename", "b")
    );
    assert_eq!(
        fails(Edit::Rename {
            from: p("z"),
            to: "y".into()
        }),
        no_such("rename", "z")
    );
    assert_eq!(
        fails(Edit::Rename {
            from: p("l[0]"),
            to: "y".into()
        }),
        no_such("rename", "l[0]")
    );
    assert_eq!(
        fails(Edit::Move {
            from: p("a"),
            to: p("b")
        }),
        taken("move", "b")
    );
    assert_eq!(
        Edit::Move {
            from: p("a"),
            to: p("b")
        }
        .path(),
        &p("a")
    );
    assert_eq!(
        [set("a", "1"), insert("a", "1"), remove("a")].map(|e| e.word()),
        ["set", "insert", "remove"]
    );
    assert_eq!(
        Edit::Rename {
            from: p("a"),
            to: "b".into()
        }
        .word(),
        "rename"
    );
    assert_eq!(
        Edit::Move {
            from: p("a"),
            to: p("b")
        }
        .word(),
        "move"
    );
    let mut nested = tree(r#"{"x": {"a": 1, "b": 2}}"#);
    assert_eq!(
        apply_one(
            &mut nested,
            &Edit::Rename {
                from: p("x.a"),
                to: "b".into()
            }
        ),
        Err(taken("rename", "x.b"))
    );
}

#[test]
fn edits_are_fitted_to_the_document_with_its_unmodelled_keys() {
    let document = tree(r#"{"a": 1, "keep": {"deep": true}, "known": 2, "sub": {}}"#);
    let new = tree(r#"{"a": 2, "known": 5, "fresh": {"x": {"y": 1}}}"#);
    let (edits, after) = fit(
        &document,
        &new,
        vec![
            set("a", "1"),
            set("a", "2"),
            insert("known", "5"),
            insert("known", "5"),
            remove("absent"),
            Edit::Rename {
                from: p("absent"),
                to: "b".into(),
            },
            Edit::Move {
                from: p("absent"),
                to: p("b"),
            },
            set("sub.k", "7"),
            set("fresh.x.y", "1"),
            insert("stamp.at.place", "3"),
        ],
    )
    .unwrap();
    assert_eq!(
        edits,
        [
            set("a", "2"),
            set("known", "5"),
            insert("sub.k", "7"),
            insert("fresh", r#"{"x": {"y": 1}}"#),
            insert("stamp", r#"{"at": {"place": 3}}"#),
        ]
    );
    assert_eq!(
        after,
        tree(
            r#"{"a": 2, "keep": {"deep": true}, "known": 5, "sub": {"k": 7},
                "fresh": {"x": {"y": 1}}, "stamp": {"at": {"place": 3}}}"#
        )
    );
    // Under a sequence the document lacks, nothing is made up.
    let (edits, _) = fit(&document, &new, vec![set("list[0].k", "1")]).unwrap();
    assert_eq!(edits, []);
    // An index past the end still fails.
    assert!(fit(&tree(r#"{"l": []}"#), &new, vec![insert("l[3]", "1")]).is_err());
}
