//! The files of a local transport's instance: the single-instance lock and the
//! record, in a directory and under names the CONSUMER supplies. Every file
//! goes through the file-system seam ([`Fs`]), so a test's temporary
//! directory is the only place touched.
//!
//! - **The lock.** One serving process holds the lock for its life, an
//!   advisory lock on a file ([`file_lock`]): [`InstanceFiles::take_instance`]
//!   waits for it up to a time, and says whether another holds it
//!   ([`Unheld::Held`]) or it cannot be taken at all ([`Unheld::Failed`]). It
//!   is released when its holder is dropped, or dies: the next taker has it.
//!   The lock file is made once and never removed or replaced here: one
//!   removed or replaced under a holder excludes nobody, so
//!   [`InstanceFiles::still_holds`] tells a holder when that happened.
//! - **The record.** The instance publishes a [`local_record::Record`] for
//!   clients ([`InstanceFiles::publish`]): written whole and atomically
//!   (`Fs::write_atomic`, so a reader sees all of the old file or all of the
//!   new), the file `0600` in a directory held to `0700` however it came to be
//!   and however wide the file it replaces was. A client reads it
//!   ([`InstanceFiles::record`]); bytes that are not a record read as none.
//!   Publishing and withdrawing take turns on a guard lock, a sidecar file
//!   `<record name>.guard` beside the record that is made once and never
//!   removed. The
//!   instance withdraws it as it ends, but only while it is still its own:
//!   another instance's, written over it, is left ([`InstanceFiles::withdraw_own`]).
//! - **Stale records.** A killed instance leaves its record, and the lock free:
//!   the record is still READ (nothing here can tell it is stale: a client
//!   learns that by dialing, and by the lock, [`InstanceFiles::silent_holder`]),
//!   and the next instance to take the lock replaces it by publishing its own.
//!
//! # Windows
//!
//! The same API, and no mode bits: the record's confidentiality there is the
//! profile directory's ACL it inherits, and nothing more. No owner-only DACL
//! is made or claimed. The record holds the bearer, so on Windows whoever the
//! directory's ACL lets read the record may talk to the instance.

mod error;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use file_lock::Locked;
use file_system::Fs;
use local_record::{Record, RecordExtra};

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{InstanceError, Unheld, DOCS, EN_US};

/// The names of the instance's two files in its directory: plain file names,
/// no separator, not `.` or `..`, and not the same (nor the lock named for
/// the record's guard, `<record>.guard`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileNames {
    /// The lock file, e.g. `instance.lock`.
    pub lock: String,
    /// The record file, e.g. `instance.record`.
    pub record: String,
}

/// The single-instance lock, held: released when dropped. It keeps a second
/// handle on the file it locked, to tell whether that is still the file at
/// the lock's path ([`InstanceFiles::still_holds`]).
pub struct Instance {
    _locked: Option<Locked>,
    held: File,
}

/// The files of one instance.
#[derive(Clone)]
pub struct InstanceFiles {
    fs: Arc<dyn Fs>,
    dir: PathBuf,
    lock: PathBuf,
    record: PathBuf,
    guard: PathBuf,
    guard_wait: Duration,
}

/// How long publishing or withdrawing a record waits for the other.
const GUARD_WAIT: Duration = Duration::from_secs(5);

impl InstanceFiles {
    /// The files `names` in `dir`, an absolute path, made on `fs`. The
    /// directory need not exist yet: the first lock taken or record published
    /// makes it. [`InstanceError::RelativeDir`], [`InstanceError::BadName`]
    /// and [`InstanceError::SameName`] otherwise.
    pub fn new(
        fs: Arc<dyn Fs>,
        dir: &Path,
        names: &FileNames,
    ) -> Result<InstanceFiles, InstanceError> {
        if !dir.is_absolute() {
            return Err(InstanceError::RelativeDir {
                dir: dir.display().to_string(),
            });
        }
        for name in [&names.lock, &names.record] {
            let plain = !name.is_empty()
                && name != "."
                && name != ".."
                && !name.contains(['/', '\\', '\0']);
            if !plain {
                return Err(InstanceError::BadName { name: name.clone() });
            }
        }
        if names.lock == names.record || names.lock == format!("{}.guard", names.record) {
            return Err(InstanceError::SameName {
                name: names.lock.clone(),
            });
        }
        Ok(InstanceFiles {
            fs,
            dir: dir.to_path_buf(),
            lock: dir.join(&names.lock),
            record: dir.join(&names.record),
            guard: dir.join(format!("{}.guard", names.record)),
            guard_wait: GUARD_WAIT,
        })
    }

    #[cfg(test)]
    fn with_guard_wait(mut self, wait: Duration) -> InstanceFiles {
        self.guard_wait = wait;
        self
    }

    /// The directory of both files.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The lock file's path.
    pub fn lock_path(&self) -> PathBuf {
        self.lock.clone()
    }

    /// The record file's path.
    pub fn record_path(&self) -> PathBuf {
        self.record.clone()
    }

    /// The single-instance lock: the lock whoever serves holds for its life,
    /// waited for up to `wait`, or why it was not taken
    /// ([`Unheld::Held`]: another held it for the whole wait;
    /// [`Unheld::Failed`]: it could not be taken at all). The directory is made
    /// `0700` if missing. It says only that one instance serves: whether it
    /// answers is for its client to find out.
    pub fn take_instance(&self, wait: Duration) -> Result<Instance, Unheld> {
        use file_lock::{take_current, take_once, until, LockError};
        let fs = self.fs.as_ref();
        let path = self.lock.as_path();
        let failed = |e: String| Unheld::Failed {
            lock: path.display().to_string(),
            ext_err_txt: e,
        };
        fs.create_dir_all(&self.dir, os::Mode::from_bits(0o700))
            .map_err(|e| failed(e.to_string()))?;
        let mut pause = until(path, wait);
        let mut held = None;
        let locked = take_current(fs, path, || {
            let file = take_once(fs, path, &mut pause)?;
            held = Some(file.try_clone().map_err(|e| LockError::Io {
                path: path.display().to_string(),
                detail: e.to_string(),
            })?);
            Ok(file)
        })
        .map_err(|e| match e {
            LockError::Timeout { .. } => Unheld::Held {
                lock: path.display().to_string(),
            },
            other => failed(other.to_string()),
        })?;
        let held = held.ok_or_else(|| failed("the lock was not kept".to_string()))?;
        Ok(Instance {
            _locked: Some(locked),
            held,
        })
    }

    /// The lock an instance under a supervisor serves under: the supervisor
    /// holds it, so this takes none. It keeps a handle on the lock file, to
    /// tell, as any holder does ([`InstanceFiles::still_holds`]), when the
    /// file was replaced or removed. The file is the supervisor's to have
    /// made: none there is [`Unheld::Failed`].
    pub fn attend_instance(&self) -> Result<Instance, Unheld> {
        let held = self
            .fs
            .open(&self.lock, file_system::Open::Read)
            .map_err(|e| Unheld::Failed {
                lock: self.lock.display().to_string(),
                ext_err_txt: e.to_string(),
            })?;
        Ok(Instance {
            _locked: None,
            held,
        })
    }

    /// Whether `instance` is still the lock at the lock's path: the file it
    /// locked is the file there now (the platform's identity). A lock file
    /// removed or replaced under a serving instance excludes nobody, so the
    /// instance ends once it is not. What cannot be told is held.
    pub fn still_holds(&self, instance: &Instance) -> bool {
        match self.fs.same_file(&instance.held, &self.lock) {
            Ok(same) => same,
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        }
    }

    /// Advertise `record`: the directory made and held to `0700`, the file
    /// written atomically, `0600`, whatever the file it replaces was. Taken
    /// in turns with [`InstanceFiles::withdraw_own`] (the record's guard
    /// lock), so a publish never lands between a withdrawal's compare and its
    /// remove; [`InstanceError::Publish`] when the guard is not had in time.
    pub fn publish<X: RecordExtra>(&self, record: &Record<X>) -> Result<(), InstanceError> {
        let private = os::Mode::from_bits(0o700);
        let published = |e: String| InstanceError::Publish {
            path: self.record.display().to_string(),
            ext_err_txt: e,
        };
        self.fs
            .create_dir_all(&self.dir, private)
            .and_then(|()| self.fs.set_permissions(&self.dir, private))
            .map_err(|e| published(e.to_string()))?;
        let _guard = self.take_guard().map_err(|e| published(e.to_string()))?;
        self.fs
            .write_atomic(
                &self.record,
                &record.encode(),
                file_system::Perms::Exact(os::Mode::PRIVATE_FILE),
            )
            .map_err(|e| published(e.to_string()))
    }

    /// The guard of the record's changes: a lock on a sidecar file beside it
    /// (never the instance lock, which a supervisor holds for an attending
    /// instance), held for one change and released when dropped.
    fn take_guard(&self) -> Result<file_lock::Locked, file_lock::LockError> {
        file_lock::lock_within(self.fs.as_ref(), &self.guard, self.guard_wait)
    }

    /// What the record file says, if it says it: none for no file, an
    /// unreadable one and bytes that are not a record. The record holds the
    /// bearer, so a file this instance's owner alone could not have written
    /// is refused, not read: [`InstanceError::RecordFileMode`] for a file
    /// wider than `0600` and [`InstanceError::RecordDirMode`] for a directory
    /// wider than `0700`. Where there are no mode bits (Windows) nothing is
    /// refused here.
    pub fn record<X: RecordExtra>(&self) -> Result<Option<Record<X>>, InstanceError> {
        let file = match self.fs.metadata(&self.record) {
            Ok(file) if file.kind == file_system::Kind::File => file,
            _ => return Ok(None),
        };
        if let Some(mode) = self.fs.metadata(&self.dir).ok().and_then(|m| m.mode) {
            if mode.bits() & !0o700 != 0 {
                return Err(InstanceError::RecordDirMode {
                    path: self.dir.display().to_string(),
                    mode: format!("{:o}", mode.bits() & 0o777),
                });
            }
        }
        if let Some(mode) = file.mode {
            if mode.bits() & !0o600 != 0 {
                return Err(InstanceError::RecordFileMode {
                    path: self.record.display().to_string(),
                    mode: format!("{:o}", mode.bits() & 0o777),
                });
            }
        }
        Ok(self
            .fs
            .read(&self.record)
            .ok()
            .and_then(|bytes| Record::decode(&bytes)))
    }

    /// Withdraw the record only while it is still `own`: an instance whose
    /// file another instance's replaced leaves that one's alone. Nothing to
    /// withdraw is nothing done. The compare and the remove are one step
    /// under the record's guard, which every publish also takes, so no
    /// instance's record is removed for being another's: an instance under a
    /// supervisor holds no instance lock to ensure that. When the guard is
    /// not had in time the record is left (the next instance to publish
    /// replaces it).
    pub fn withdraw_own<X: RecordExtra + PartialEq>(&self, own: &Record<X>) {
        // Not under the guard, so that no guard file or directory is made for
        // a record that is not there.
        if !self.fs.exists(&self.record).unwrap_or(false) {
            return;
        }
        let Ok(_guard) = self.take_guard() else {
            return;
        };
        if self.record::<X>().ok().flatten().as_ref() == Some(own) {
            let _ = self.fs.remove_file(&self.record);
        }
    }

    /// The instance that holds the lock, advertises itself and does not answer
    /// (`answers`): the record names it, the lock is held by another, and
    /// `answers` says no. None for no record, a lock that is free (a record a
    /// killed instance left), or an instance that answers. The lock is taken
    /// and let go at once, to see whether it can be.
    pub fn silent_holder<X: RecordExtra + PartialEq>(
        &self,
        answers: impl Fn(&Record<X>) -> bool,
    ) -> Option<Record<X>> {
        let found = self.record::<X>().ok()??;
        if answers(&found) {
            return None;
        }
        match self.take_instance(Duration::ZERO) {
            Err(Unheld::Held { .. }) => Some(found),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
