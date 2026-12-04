//! A path's `.` and `..` resolved by their words alone, with no filesystem
//! consulted: std's `Path::normalize_lexically` is still unstable.

use std::path::{Component, Path, PathBuf};

/// `path` with its `.` components dropped, repeated and trailing separators
/// collapsed, and each `..` taken against the component before it. No
/// filesystem is read, so a link is never followed: a `..` after a symlinked
/// directory still removes that directory's name.
///
/// A `..` that has no component to remove:
///
/// - on a RELATIVE path is kept, in front: `../x` stays `../x` and
///   `a/../../x` is `../x`, since dropping it would change which directory
///   the path names. A `..` never removes an earlier `..`.
/// - on an ABSOLUTE path stays at the top, as POSIX resolves it: `/../x` is
///   `/x`.
///
/// A Windows prefix (`C:`, `\\server\share`) is kept as written. A path with
/// a prefix but no root (`C:x`) is relative to that drive's directory, so it
/// is relative here too.
///
/// A path that cancels to nothing (`""`, `.`, `a/..`) is the empty path.
/// The result is idempotent: normalising it again changes nothing.
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    let mut rooted = false;
    // Normal components held in `out` after its top and any leading `..`s: a
    // `..` may remove only these.
    let mut removable = 0usize;
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Prefix(_) => out.push(component),
            Component::RootDir => {
                rooted = true;
                out.push(component);
            }
            Component::ParentDir if removable > 0 => {
                out.pop();
                removable -= 1;
            }
            Component::ParentDir if rooted => {}
            Component::ParentDir => out.push(component),
            Component::Normal(_) => {
                out.push(component);
                removable += 1;
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "lexical.test.rs"]
mod tests;
