use std::path::{Path, PathBuf};

use super::normalize_lexically;
use ::os::{host, Flavor};

fn on_windows() -> bool {
    host().flavor() == Flavor::Windows
}

fn norm(path: &str) -> PathBuf {
    normalize_lexically(Path::new(path))
}

/// A path as the host spells an absolute one: `/a` on unix, `C:\a` on Windows.
fn abs(rest: &str) -> String {
    if on_windows() {
        format!(r"C:\{rest}")
    } else {
        format!("/{rest}")
    }
}

#[test]
fn test_a_clean_path_is_unchanged() {
    assert_eq!(norm("a/b/c"), Path::new("a/b/c"));
    assert_eq!(norm(&abs("a/b")), Path::new(&abs("a/b")));
}

#[test]
fn test_a_current_dir_component_is_dropped() {
    assert_eq!(norm("./a/./b/."), Path::new("a/b"));
}

#[test]
fn test_a_parent_dir_removes_the_component_before_it() {
    assert_eq!(norm("a/b/../c"), Path::new("a/c"));
    assert_eq!(norm("a/b/../../c"), Path::new("c"));
}

#[test]
fn test_a_relative_path_keeps_a_leading_parent_dir_it_cannot_pop() {
    assert_eq!(norm("../x"), Path::new("../x"));
    assert_eq!(norm("../../x"), Path::new("../../x"));
    assert_eq!(norm("a/../../x"), Path::new("../x"));
}

#[test]
fn test_a_parent_dir_never_pops_an_earlier_parent_dir() {
    assert_eq!(norm("../a/.."), Path::new(".."));
    assert_eq!(norm("../.."), Path::new("../.."));
}

#[test]
fn test_an_absolute_path_stays_at_its_top_on_a_parent_dir() {
    assert_eq!(norm(&abs("..")), Path::new(&abs("")));
    assert_eq!(norm(&abs("../x")), Path::new(&abs("x")));
    assert_eq!(norm(&abs("a/../../b")), Path::new(&abs("b")));
}

#[test]
fn test_repeated_and_trailing_separators_collapse() {
    assert_eq!(norm("a//b///c/"), Path::new("a/b/c"));
    assert_eq!(norm(&abs("a//b/")), Path::new(&abs("a/b")));
}

#[test]
fn test_a_path_that_cancels_to_nothing_is_empty() {
    assert_eq!(norm(""), Path::new(""));
    assert_eq!(norm("."), Path::new(""));
    assert_eq!(norm("a/.."), Path::new(""));
}

#[test]
fn test_the_top_alone_is_unchanged() {
    assert_eq!(norm(&abs("")), Path::new(&abs("")));
    assert_eq!(norm(&abs(".")), Path::new(&abs("")));
}

#[test]
fn test_it_is_idempotent() {
    for p in ["../a/./b/..", "a/../..", "x//y/", ".", ""] {
        let once = norm(p);
        assert_eq!(normalize_lexically(&once), once, "{p}");
    }
}

#[test]
fn test_a_windows_prefix_is_kept_and_a_drive_relative_path_keeps_its_parent_dir() {
    if !on_windows() {
        return;
    }
    assert_eq!(norm(r"C:\a\..\..\b"), Path::new(r"C:\b"));
    assert_eq!(norm(r"C:..\x"), Path::new(r"C:..\x"));
    assert_eq!(
        norm(r"\\server\share\a\..\.."),
        Path::new(r"\\server\share\")
    );
}
