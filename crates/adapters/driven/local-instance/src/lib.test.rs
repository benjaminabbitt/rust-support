//! The lock and the record on a filesystem of each test's own
//! (`Rooted::temp`): never the real one. Each contention is forced: the
//! holder is the test's own handle, the other holder another [`InstanceFiles`]
//! over the same files, and a holder that is gone is a dropped one.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bearer_token::Token;
use file_system::{Call, Fs, Open, Perms, Recording, Rooted};
use local_record::{Dial, Fields, PublicCert, Record, RecordExtra};
use os::{Flavor, Mode};

use super::{FileNames, InstanceError, InstanceFiles, Unheld};

/// The consumer's own fields of a record.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Demo {
    stamp: String,
}

impl RecordExtra for Demo {
    fn to_fields(&self) -> Fields {
        Fields::from([("stamp".to_string(), self.stamp.clone())])
    }

    fn from_fields(fields: &Fields) -> Option<Demo> {
        Some(Demo {
            stamp: fields.get("stamp").filter(|s| !s.is_empty())?.clone(),
        })
    }
}

fn sample() -> Record<Demo> {
    Record {
        pid: 7,
        endpoint: Dial {
            host: "127.0.0.1".to_string(),
            port: 4242,
        },
        cert: PublicCert::from_der(vec![0x30, 0x00]).unwrap(),
        bearer: Token::from_bytes([7; 32]),
        extra: Demo {
            stamp: "v0.1.0-abc1234".to_string(),
        },
    }
}

/// Another instance's record: another process, another bearer.
fn another() -> Record<Demo> {
    Record {
        pid: 8,
        bearer: Token::from_bytes([8; 32]),
        ..sample()
    }
}

fn names() -> FileNames {
    FileNames {
        lock: "instance.lock".to_string(),
        record: "instance.record".to_string(),
    }
}

/// A filesystem of the test's own, and the directory the instance's files go in.
fn rooted() -> (Arc<Rooted>, PathBuf) {
    (
        Arc::new(Rooted::temp().unwrap()),
        os::fixture("/home/u/.demo/run"),
    )
}

fn files_on(fs: Arc<dyn Fs>, dir: &Path) -> InstanceFiles {
    InstanceFiles::new(fs, dir, &names()).expect("plain names in an absolute directory")
}

fn files() -> (InstanceFiles, Arc<Rooted>) {
    let (fs, dir) = rooted();
    (files_on(fs.clone(), &dir), fs)
}

fn unix() -> bool {
    os::host().flavor() == Flavor::Unix
}

fn mode_of(fs: &dyn Fs, path: &Path) -> u32 {
    fs.metadata(path).unwrap().mode.expect("a unix mode").bits()
}

/// Put `bytes` at `path` with `mode`, as another tool or an older install
/// would have left them.
fn put(fs: &dyn Fs, path: &Path, bytes: &[u8], mode: u32) {
    fs.create_dir_all(path.parent().unwrap(), Mode::from_bits(0o700))
        .unwrap();
    fs.write_atomic(path, bytes, Perms::Exact(Mode::from_bits(mode)))
        .unwrap();
}

// --- naming the files ---

#[test]
fn test_the_files_are_where_the_consumer_says() {
    let (fs, dir) = rooted();
    let files = files_on(fs, &dir);
    assert_eq!(files.dir(), dir);
    assert_eq!(files.lock_path(), dir.join("instance.lock"));
    assert_eq!(files.record_path(), dir.join("instance.record"));
}

#[test]
fn test_a_name_that_is_not_a_plain_file_name_is_refused() {
    let (fs, dir) = rooted();
    for bad in ["", ".", "..", "a/b", "../x", "/abs", "a\\b", "x/", "a\0b"] {
        for (lock, record) in [(bad, "ok.record"), ("ok.lock", bad)] {
            let refused = InstanceFiles::new(
                fs.clone(),
                &dir,
                &FileNames {
                    lock: lock.to_string(),
                    record: record.to_string(),
                },
            )
            .err()
            .unwrap_or_else(|| panic!("{bad:?} was accepted as a name"));
            assert_eq!(
                refused,
                InstanceError::BadName {
                    name: bad.to_string()
                }
            );
        }
    }
}

#[test]
fn test_the_lock_and_the_record_cannot_be_one_file() {
    let (fs, dir) = rooted();
    let refused = InstanceFiles::new(
        fs,
        &dir,
        &FileNames {
            lock: "instance".to_string(),
            record: "instance".to_string(),
        },
    )
    .err()
    .expect("one name for two files");
    assert_eq!(
        refused,
        InstanceError::SameName {
            name: "instance".to_string()
        }
    );
}

#[test]
fn test_a_relative_directory_is_refused() {
    let (fs, _) = rooted();
    let refused = InstanceFiles::new(fs, Path::new("run/demo"), &names())
        .err()
        .expect("relative");
    assert_eq!(
        refused,
        InstanceError::RelativeDir {
            dir: "run/demo".to_string()
        }
    );
}

// --- the lock ---

#[test]
fn test_the_first_to_take_the_instance_holds_it_and_a_second_is_refused_while_it_is_held() {
    let (files, _fs) = files();
    let first = files
        .take_instance(Duration::ZERO)
        .expect("the first holds it");
    assert_eq!(
        files.take_instance(Duration::ZERO).err(),
        Some(Unheld::Held {
            lock: files.lock_path().display().to_string()
        }),
        "a second finds it held"
    );
    drop(first);
}

#[test]
fn test_the_lock_is_taken_over_once_its_holder_is_gone() {
    let (files, _fs) = files();
    let held = files.take_instance(Duration::ZERO).expect("held");
    assert!(files.take_instance(Duration::ZERO).is_err());
    drop(held);
    assert!(
        files.take_instance(Duration::ZERO).is_ok(),
        "the lock dies with its holder"
    );
}

#[test]
fn test_another_instance_over_the_same_files_is_the_same_lock() {
    let (fs, dir) = rooted();
    let one = files_on(fs.clone(), &dir);
    let two = files_on(fs, &dir);
    let _held = one.take_instance(Duration::ZERO).unwrap();
    assert!(matches!(
        two.take_instance(Duration::ZERO),
        Err(Unheld::Held { .. })
    ));
}

#[test]
fn test_the_wait_is_bounded_by_the_time_given() {
    let (files, _fs) = files();
    let _held = files.take_instance(Duration::ZERO).unwrap();
    let wait = Duration::from_millis(150);
    let started = Instant::now();
    let refused = files.take_instance(wait).err().expect("still held");
    assert!(matches!(refused, Unheld::Held { .. }), "{refused:?}");
    assert!(
        started.elapsed() >= wait,
        "gave up before the wait was over"
    );
}

#[test]
fn test_a_lock_that_cannot_be_taken_is_told_apart_from_one_another_holds() {
    let (fs, dir) = rooted();
    // The instance's directory is where a file is: it can never be made.
    put(&*fs, &dir, b"not a directory", 0o644);
    let blocked = files_on(fs, &dir);
    let refused = blocked
        .take_instance(Duration::ZERO)
        .err()
        .expect("blocked");
    assert!(matches!(refused, Unheld::Failed { .. }), "{refused:?}");
}

#[test]
fn test_the_instance_directory_is_made_private() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    let _held = files.take_instance(Duration::ZERO).unwrap();
    assert_eq!(mode_of(&*fs, files.dir()), 0o700);
}

/// The lock file is made once and never removed or replaced by the instance
/// files: not by taking the lock again, and not by withdrawing a record.
#[test]
fn test_the_lock_file_is_made_once_and_never_removed() {
    let (files, fs) = files();
    drop(files.take_instance(Duration::ZERO).unwrap());
    assert!(
        fs.exists(&files.lock_path()).unwrap(),
        "left after the holder is gone"
    );
    let held = files.take_instance(Duration::ZERO).unwrap();
    let before = fs.open(&files.lock_path(), Open::Read).unwrap();
    files.publish(&sample()).unwrap();
    files.withdraw_own(&sample());
    assert!(
        fs.same_file(&before, &files.lock_path()).unwrap(),
        "the same file"
    );
    assert!(files.still_holds(&held));
}

// The replaced-lock gap: a lock file removed, or replaced, under its holder
// excludes nobody, so the holder is told it no longer holds the lock.
#[test]
fn test_a_lock_file_replaced_or_removed_under_its_holder_is_no_longer_held() {
    let (files, fs) = files();
    let held = files.take_instance(Duration::ZERO).expect("held");
    assert!(files.still_holds(&held), "its own file is there");
    fs.remove_file(&files.lock_path()).unwrap();
    assert!(!files.still_holds(&held), "removed");
    let replaced = files
        .take_instance(Duration::ZERO)
        .expect("a new file, a new lock");
    assert!(!files.still_holds(&held), "replaced by another");
    assert!(files.still_holds(&replaced));
}

/// An instance under a supervisor attends the lock the supervisor holds, and
/// takes none of its own.
#[test]
fn test_an_instance_attends_the_lock_its_supervisor_holds_without_taking_it() {
    let (files, fs) = files();
    let attended = files.attend_instance().err();
    assert!(
        matches!(attended, Some(Unheld::Failed { .. })),
        "no lock file yet: the supervisor makes it: {attended:?}"
    );
    let supervisor = files
        .take_instance(Duration::ZERO)
        .expect("the supervisor holds it");
    let attender = files.attend_instance().expect("the file is there");
    assert!(files.still_holds(&attender));
    assert!(matches!(
        files.take_instance(Duration::ZERO),
        Err(Unheld::Held { .. })
    ));
    drop(attender);
    assert!(
        matches!(
            files.take_instance(Duration::ZERO),
            Err(Unheld::Held { .. })
        ),
        "the supervisor's lock outlives the attender"
    );
    fs.remove_file(&files.lock_path()).unwrap();
    drop(supervisor);
}

// --- the record ---

#[test]
fn test_a_published_record_is_read_back() {
    let (files, _fs) = files();
    assert_eq!(files.record::<Demo>().unwrap(), None);
    files.publish(&sample()).unwrap();
    assert_eq!(files.record::<Demo>().unwrap(), Some(sample()));
    files.publish(&another()).unwrap();
    assert_eq!(
        files.record::<Demo>().unwrap(),
        Some(another()),
        "a new record replaces the old"
    );
}

#[test]
fn test_the_record_is_0600_in_a_0700_directory() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    files.publish(&sample()).unwrap();
    assert_eq!(mode_of(&*fs, &files.record_path()), 0o600);
    assert_eq!(mode_of(&*fs, files.dir()), 0o700);
}

// The mode is the file's own after every publish, not only the first: a record
// left wide (an older install's, or another tool's) is narrowed to 0600 when
// it is replaced.
#[test]
fn test_publishing_narrows_a_wider_record_file_to_owner_only() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    put(&*fs, &files.record_path(), b"an older file", 0o644);
    assert_eq!(mode_of(&*fs, &files.record_path()), 0o644);
    files.publish(&sample()).unwrap();
    assert_eq!(mode_of(&*fs, &files.record_path()), 0o600);
    assert_eq!(files.record::<Demo>().unwrap(), Some(sample()));
}

/// The lock may have made the directory first, with a wider mode, or an older
/// install, or another tool: the publish holds it to 0700 all the same.
#[test]
fn test_publishing_narrows_a_wider_directory_to_owner_only_whoever_made_it() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    fs.create_dir_all(files.dir(), Mode::DIR).unwrap();
    fs.set_permissions(files.dir(), Mode::DIR).unwrap();
    assert_eq!(mode_of(&*fs, files.dir()), 0o755);
    files.publish(&sample()).unwrap();
    assert_eq!(mode_of(&*fs, files.dir()), 0o700);
}

#[test]
fn test_the_record_is_written_atomically_and_never_created_in_place() {
    let (fs, dir) = rooted();
    let recording = Arc::new(Recording::over(fs));
    let files = files_on(recording.clone(), &dir);
    files.publish(&sample()).unwrap();
    let calls = recording.calls();
    assert!(
        calls.contains(&Call::WriteAtomic(files.record_path())),
        "{calls:?}"
    );
    assert!(
        !calls.contains(&Call::Create(files.record_path())),
        "the record is never opened for writing in place: {calls:?}"
    );
}

#[test]
fn test_a_record_that_cannot_be_published_is_a_typed_error() {
    let (fs, dir) = rooted();
    put(&*fs, &dir, b"not a directory", 0o644);
    let blocked = files_on(fs, &dir);
    let refused = blocked
        .publish(&sample())
        .expect_err("no directory can be made");
    assert!(
        matches!(&refused, InstanceError::Publish { path, .. } if *path == blocked.record_path().display().to_string()),
        "{refused:?}"
    );
}

// What cannot be read is no record: bytes that are not one, and the first half
// of a real one (an instance cut off while writing), are the instance's
// absence, never an error and never a half-trusted record.
#[test]
fn test_a_record_file_that_is_garbled_or_cut_short_is_none() {
    let (files, fs) = files();
    put(&*fs, &files.record_path(), b"not a record", 0o600);
    assert_eq!(files.record::<Demo>().unwrap(), None, "garbled");
    let whole = sample().encode();
    put(&*fs, &files.record_path(), &whole[..whole.len() / 2], 0o600);
    assert_eq!(files.record::<Demo>().unwrap(), None, "cut short");
    put(&*fs, &files.record_path(), b"", 0o600);
    assert_eq!(files.record::<Demo>().unwrap(), None, "empty");
    files.publish(&sample()).unwrap();
    assert_eq!(
        files.record::<Demo>().unwrap(),
        Some(sample()),
        "a real one is read"
    );
}

#[test]
fn test_a_record_that_cannot_be_opened_is_none() {
    let (files, fs) = files();
    // A directory where the record file should be.
    fs.create_dir_all(&files.record_path(), Mode::from_bits(0o700))
        .unwrap();
    assert_eq!(files.record::<Demo>().unwrap(), None);
}

// An instance that exits takes its own advertisement down, and never one
// another instance published over it.
#[test]
fn test_withdrawing_your_own_record_leaves_another_holders_alone() {
    let (files, _fs) = files();
    files.publish(&sample()).unwrap();
    files.withdraw_own(&another());
    assert_eq!(
        files.record::<Demo>().unwrap(),
        Some(sample()),
        "another's is left"
    );
    files.withdraw_own(&sample());
    assert_eq!(
        files.record::<Demo>().unwrap(),
        None,
        "its own is withdrawn"
    );
    files.withdraw_own(&sample());
    assert_eq!(
        files.record::<Demo>().unwrap(),
        None,
        "nothing to withdraw is nothing done"
    );
}

#[test]
fn test_withdrawing_never_removes_a_record_that_is_not_one() {
    let (files, fs) = files();
    put(&*fs, &files.record_path(), b"someone else's file", 0o600);
    files.withdraw_own(&sample());
    assert!(fs.exists(&files.record_path()).unwrap());
}

// --- the record's mutations take turns ---

#[test]
fn test_the_lock_cannot_be_named_for_the_records_guard() {
    let named = FileNames {
        lock: "instance.record.guard".to_string(),
        record: "instance.record".to_string(),
    };
    let (fs, dir) = rooted();
    let err = InstanceFiles::new(fs, &dir, &named).err();
    assert_eq!(
        err,
        Some(InstanceError::SameName {
            name: "instance.record.guard".to_string()
        })
    );
}

/// The sidecar lock publishing and withdrawing hold while they change the
/// record, as a test that plays the other party takes it.
fn hold_guard(files: &InstanceFiles, fs: &dyn Fs) -> file_lock::Locked {
    let guard = PathBuf::from(format!("{}.guard", files.record_path().display()));
    file_lock::lock_within(fs, &guard, Duration::ZERO).expect("the guard was free")
}

/// The interleaving is forced, not waited for: the test IS the other party
/// in the middle of changing the record (it holds the guard), and the
/// withdrawal must neither compare nor remove while it does.
#[test]
fn test_a_withdrawal_leaves_the_record_while_another_changes_it() {
    let (files, fs) = files();
    let files = files.with_guard_wait(Duration::ZERO);
    files.publish(&sample()).unwrap();
    let other_party = hold_guard(&files, &*fs);
    files.withdraw_own(&sample());
    assert_eq!(files.record::<Demo>().unwrap(), Some(sample()));
    drop(other_party);
    files.withdraw_own(&sample());
    assert_eq!(
        files.record::<Demo>().unwrap(),
        None,
        "the guard was let go"
    );
}

/// The other half of the same exclusion: a publish does not land in the
/// middle of a withdrawal's compare and remove.
#[test]
fn test_a_publish_waits_for_a_change_in_progress_and_then_lands() {
    let (files, fs) = files();
    let files = files.with_guard_wait(Duration::ZERO);
    files.publish(&sample()).unwrap();
    let other_party = hold_guard(&files, &*fs);
    let err = files.publish(&another()).unwrap_err();
    assert!(matches!(err, InstanceError::Publish { .. }), "{err:?}");
    assert_eq!(files.record::<Demo>().unwrap(), Some(sample()));
    drop(other_party);
    files.publish(&another()).unwrap();
    assert_eq!(files.record::<Demo>().unwrap(), Some(another()));
}

// --- a record is trusted only as private as publish makes it ---

/// What the mode of a record file or its directory refused is, in the error.
fn refused_mode(err: InstanceError) -> (&'static str, String, String) {
    match err {
        InstanceError::RecordFileMode { path, mode } => ("file", path, mode),
        InstanceError::RecordDirMode { path, mode } => ("dir", path, mode),
        other => panic!("not a mode refusal: {other:?}"),
    }
}

#[test]
fn test_a_record_file_wider_than_0600_is_refused_not_read() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    for wide in [0o644, 0o640, 0o604, 0o660, 0o666, 0o700, 0o601] {
        put(&*fs, &files.record_path(), &sample().encode(), wide);
        let err = files.record::<Demo>().expect_err(&format!("{wide:o}"));
        assert_eq!(
            refused_mode(err),
            (
                "file",
                files.record_path().display().to_string(),
                format!("{wide:o}")
            )
        );
    }
}

#[test]
fn test_a_record_file_of_0600_or_narrower_is_read() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    for narrow in [0o600, 0o400] {
        put(&*fs, &files.record_path(), &sample().encode(), narrow);
        assert_eq!(
            files.record::<Demo>().unwrap(),
            Some(sample()),
            "{narrow:o}"
        );
    }
}

#[test]
fn test_a_directory_wider_than_0700_refuses_its_record() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    files.publish(&sample()).unwrap();
    for wide in [0o755, 0o750, 0o705, 0o770, 0o777] {
        fs.set_permissions(files.dir(), Mode::from_bits(wide))
            .unwrap();
        let err = files.record::<Demo>().expect_err(&format!("{wide:o}"));
        assert_eq!(
            refused_mode(err),
            (
                "dir",
                files.dir().display().to_string(),
                format!("{wide:o}")
            )
        );
    }
    fs.set_permissions(files.dir(), Mode::from_bits(0o700))
        .unwrap();
    assert_eq!(files.record::<Demo>().unwrap(), Some(sample()));
}

#[test]
fn test_no_record_file_is_none_whatever_its_directory() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    fs.create_dir_all(files.dir(), Mode::DIR).unwrap();
    fs.set_permissions(files.dir(), Mode::DIR).unwrap();
    assert_eq!(files.record::<Demo>().unwrap(), None);
}

/// A refused record is never withdrawn as "own", and never answers
/// `silent_holder`: it is not read.
#[test]
fn test_a_refused_record_is_neither_withdrawn_nor_a_silent_holder() {
    if !unix() {
        return;
    }
    let (files, fs) = files();
    put(&*fs, &files.record_path(), &sample().encode(), 0o644);
    files.withdraw_own(&sample());
    assert!(fs.exists(&files.record_path()).unwrap());
    assert_eq!(files.silent_holder::<Demo>(|_| false), None);
}

// --- stale records ---

/// An instance that was killed leaves its record and a free lock. The record
/// is still read; no silent holder is named for it; and the next instance to
/// take the lock replaces it, after which the dead one's withdrawal leaves the
/// new record alone.
#[test]
fn test_a_killed_instances_stale_record_is_replaced_by_the_next_instance() {
    let (files, _fs) = files();
    let dead = sample();
    files.publish(&dead).unwrap();
    assert_eq!(
        files.record::<Demo>().unwrap(),
        Some(dead.clone()),
        "still read: nothing here can tell it is stale"
    );
    assert_eq!(
        files.silent_holder::<Demo>(|_| false),
        None,
        "the lock is free: nobody holds it"
    );
    let next = files
        .take_instance(Duration::ZERO)
        .expect("the lock is free to take");
    assert_eq!(
        files.record::<Demo>().unwrap(),
        Some(dead.clone()),
        "taking the lock removes nothing"
    );
    files.publish(&another()).unwrap();
    assert_eq!(files.record::<Demo>().unwrap(), Some(another()));
    files.withdraw_own(&dead);
    assert_eq!(
        files.record::<Demo>().unwrap(),
        Some(another()),
        "the dead one's withdrawal leaves the new alone"
    );
    drop(next);
}

// An instance that holds the lock and advertises itself but does not answer is
// the silent holder; one that answers, one whose lock is free (a stale file
// left by a killed instance) and one that advertises nothing are not.
#[test]
fn test_a_silent_holder_is_an_advertised_instance_that_holds_the_lock_and_does_not_answer() {
    let (files, _fs) = files();
    assert_eq!(
        files.silent_holder::<Demo>(|_| false),
        None,
        "nothing advertised"
    );
    files.publish(&sample()).unwrap();
    assert_eq!(
        files.silent_holder::<Demo>(|_| false),
        None,
        "its lock is free: a stale file"
    );
    let held = files.take_instance(Duration::ZERO).expect("held");
    assert_eq!(files.silent_holder::<Demo>(|_| true), None, "it answers");
    assert_eq!(files.silent_holder::<Demo>(|_| false), Some(sample()));
    drop(held);
    assert!(
        files.take_instance(Duration::ZERO).is_ok(),
        "looking for a silent holder keeps no lock"
    );
}

#[test]
fn test_the_answer_is_asked_of_the_record_that_is_there() {
    let (files, _fs) = files();
    files.publish(&another()).unwrap();
    let _held = files.take_instance(Duration::ZERO).unwrap();
    let asked = std::cell::RefCell::new(Vec::new());
    let silent = files.silent_holder(|record: &Record<Demo>| {
        asked.borrow_mut().push(record.clone());
        false
    });
    assert_eq!(silent, Some(another()));
    assert_eq!(asked.into_inner(), vec![another()]);
}
