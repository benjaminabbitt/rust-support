//! What a detached spawn's child does before its exec, run here in the
//! test's own process: the descriptor limit read, and descriptors made
//! close-on-exec one by one (where `close_range` is not had).

use std::os::fd::AsRawFd;

use super::{cloexec_below, descriptor_limit, DESCRIPTOR_CAP};

fn soft_limit() -> libc::rlimit {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: a plain call filling `limit`.
    assert_eq!(
        unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
        0
    );
    limit
}

fn set_soft_limit(limit: &libc::rlimit) {
    // SAFETY: a plain call reading `limit`.
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, limit) }, 0);
}

/// The limit is the process's soft open-file limit when that is below the
/// cap. Each test runs in a process of its own (nextest), so the lowered
/// limit is this one's alone, and it is put back.
#[test]
fn test_the_descriptor_limit_is_the_soft_limit_below_the_cap() {
    assert_eq!(DESCRIPTOR_CAP, 65536);
    let was = soft_limit();
    let low = libc::rlimit {
        rlim_cur: 512.min(was.rlim_max),
        rlim_max: was.rlim_max,
    };
    set_soft_limit(&low);
    let read = descriptor_limit();
    set_soft_limit(&was);
    assert_eq!(i64::from(read), i64::try_from(low.rlim_cur).unwrap());
}

fn cloexec(fd: libc::c_int) -> bool {
    // SAFETY: a plain call on a descriptor number.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    assert!(flags >= 0, "descriptor {fd} is open");
    flags & libc::FD_CLOEXEC != 0
}

fn clear_cloexec(fd: libc::c_int) {
    // SAFETY: a plain call on a descriptor this test owns.
    assert_eq!(unsafe { libc::fcntl(fd, libc::F_SETFD, 0) }, 0);
}

/// Each descriptor below the limit is made close-on-exec, from 3 up; the
/// limit itself, and what is above it, are left as they are.
#[test]
fn test_descriptors_below_the_limit_are_made_close_on_exec_and_no_others() {
    let (reader, writer) = std::io::pipe().unwrap();
    let (low, high) = {
        let (a, b) = (reader.as_raw_fd(), writer.as_raw_fd());
        (a.min(b), a.max(b))
    };
    assert!(low >= 3);
    clear_cloexec(low);
    clear_cloexec(high);
    cloexec_below(high);
    assert!(cloexec(low), "below the limit");
    assert!(!cloexec(high), "the limit itself is left");
    cloexec_below(high + 1);
    assert!(cloexec(high), "below the raised limit");
}

// resolve_program: execvp's search, done in advance so std can posix_spawn.

mod resolve {
    use std::ffi::{OsStr, OsString};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};

    use super::super::resolve_program;

    /// A directory with `name` in it as something `access(X_OK)` accepts: a
    /// link to a program the system has, never a file this test wrote
    /// executable.
    fn runnable(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        symlink("/bin/sh", &path).unwrap();
        path
    }

    fn plain(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, b"data").unwrap();
        path
    }

    fn join(dirs: &[&Path]) -> OsString {
        std::env::join_paths(dirs).unwrap()
    }

    #[test]
    fn test_a_name_with_a_slash_is_used_as_given() {
        let out = resolve_program(OsStr::new("sub/prog"), Some(OsStr::new("/bin")), None);
        assert_eq!(out, OsString::from("sub/prog"));
        let out = resolve_program(OsStr::new("/nowhere/prog"), None, None);
        assert_eq!(out, OsString::from("/nowhere/prog"));
    }

    #[test]
    fn test_an_empty_name_is_left_as_it_is_never_searched_for() {
        let a = tempfile::tempdir().unwrap();
        let _ = runnable(a.path(), "prog");
        let out = resolve_program(OsStr::new(""), Some(a.path().as_os_str()), None);
        assert_eq!(out, OsString::new());
    }

    #[test]
    fn test_the_first_path_entry_holding_a_runnable_file_wins() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let _ = runnable(a.path(), "prog");
        let _ = runnable(b.path(), "prog");
        let out = resolve_program(OsStr::new("prog"), Some(&join(&[b.path(), a.path()])), None);
        assert_eq!(PathBuf::from(out), b.path().join("prog"));
    }

    #[test]
    fn test_an_unrunnable_file_is_passed_over_for_a_later_runnable_one() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let _ = plain(a.path(), "prog");
        let _ = runnable(b.path(), "prog");
        let out = resolve_program(OsStr::new("prog"), Some(&join(&[a.path(), b.path()])), None);
        assert_eq!(PathBuf::from(out), b.path().join("prog"));
    }

    #[test]
    fn test_a_directory_of_that_name_is_passed_over() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::create_dir(a.path().join("prog")).unwrap();
        let _ = runnable(b.path(), "prog");
        let out = resolve_program(OsStr::new("prog"), Some(&join(&[a.path(), b.path()])), None);
        assert_eq!(PathBuf::from(out), b.path().join("prog"));
    }

    #[test]
    fn test_nothing_found_keeps_the_bare_name() {
        let a = tempfile::tempdir().unwrap();
        let _ = plain(a.path(), "prog");
        let out = resolve_program(OsStr::new("prog"), Some(a.path().as_os_str()), None);
        assert_eq!(out, OsString::from("prog"));
        let out = resolve_program(OsStr::new("prog"), Some(OsStr::new("")), Some(a.path()));
        assert_eq!(out, OsString::from("prog"));
    }

    #[test]
    fn test_an_empty_entry_means_the_childs_directory_and_names_it_with_a_slash() {
        let cwd = tempfile::tempdir().unwrap();
        let _ = runnable(cwd.path(), "prog");
        let out = resolve_program(OsStr::new("prog"), Some(OsStr::new("")), Some(cwd.path()));
        // Relative, so it resolves in the child's directory after its chdir;
        // with a slash, so std spawns it as a path.
        assert_eq!(out, OsString::from("./prog"));
        let out = resolve_program(
            OsStr::new("prog"),
            Some(OsStr::new("/nonexistent::/also-not")),
            Some(cwd.path()),
        );
        assert_eq!(out, OsString::from("./prog"));
    }

    #[test]
    fn test_a_relative_entry_is_looked_for_in_the_childs_directory() {
        let cwd = tempfile::tempdir().unwrap();
        std::fs::create_dir(cwd.path().join("bin")).unwrap();
        let _ = runnable(&cwd.path().join("bin"), "prog");
        let out = resolve_program(
            OsStr::new("prog"),
            Some(OsStr::new("bin")),
            Some(cwd.path()),
        );
        assert_eq!(out, OsString::from("bin/prog"));
    }

    #[test]
    fn test_an_empty_entry_without_a_directory_is_the_process_directory() {
        // The process directory holds Cargo.toml's crate; link into a
        // scratch name there would write outside the test's own directory,
        // so look for a name that is not there.
        let out = resolve_program(
            OsStr::new("no-such-program-here"),
            Some(OsStr::new("")),
            None,
        );
        assert_eq!(out, OsString::from("no-such-program-here"));
    }

    #[test]
    fn test_a_name_with_a_slash_is_never_searched_for_even_where_a_path_entry_has_it() {
        let a = tempfile::tempdir().unwrap();
        std::fs::create_dir(a.path().join("sub")).unwrap();
        let _ = runnable(&a.path().join("sub"), "prog");
        let out = resolve_program(OsStr::new("sub/prog"), Some(a.path().as_os_str()), None);
        assert_eq!(out, OsString::from("sub/prog"));
    }

    #[test]
    fn test_the_systems_default_path_has_no_nul() {
        let path = super::super::default_search_path();
        assert!(!path.as_bytes().is_empty());
        assert!(!path.as_bytes().contains(&0));
    }

    #[test]
    fn test_a_missing_path_searches_the_systems_default() {
        let out = resolve_program(OsStr::new("sh"), None, None);
        let path = PathBuf::from(out);
        assert!(
            path == Path::new("/bin/sh") || path == Path::new("/usr/bin/sh"),
            "{path:?}"
        );
    }
}
