//! Test support: a fake program a test can run by path.
//!
//! A test that needs a program (an editor, a `git`, a container runtime) on a
//! path writes a script and runs it. Run as written, that is racy in a
//! multithreaded test process: a thread that forks while the script is open
//! for writing hands its child a copy of the descriptor, held until that
//! child execs; until then exec'ing the script fails with "text file busy"
//! (ETXTBSY), though the script is closed. Guarding against it (a retry, a
//! sleep) hides the race; this crate removes it.
//!
//! [`install_program`] makes the program a symlink to a shim that is committed
//! in this crate ([`SHIM`], `interpret.sh`) with the script beside it as
//! `<program>.body`. Running the program execs the shim and the shim runs the
//! body with `sh`, which only reads it. Neither file is ever exec'd after being
//! written by the process: the shim is not written by any test at all (it is
//! read from the crate's own directory, which is a stable file the build put
//! there before any test started), and the body is read, not exec'd, and a
//! reader never conflicts with a writer. That is why it is race-free where
//! "install the shim once per process" is not: any write in a process whose
//! test threads fork is exposed until its writers' copies are gone.
//!
//! On Windows there is no symlink privilege to rely on, so the program is a
//! `<program>.cmd` the process writes whole ([`WINDOWS_SHIM`]): a batch file
//! found by a PATHEXT search, which runs `<program>.body` with Git for
//! Windows' `sh`. A `.cmd` is run by `cmd.exe`, which reads it; no executable
//! is ever written, so ETXTBSY (a unix error) has no Windows counterpart.
//! Both forms need `sh`: where none is found the program fails when run.

use std::io;
use std::path::{Path, PathBuf};

use file_system::{Fs, Os, Perms};
use os::{Flavor, Mode};

/// The committed shim every program links to.
pub const SHIM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/interpret.sh");

/// Install a program at `path` of `fs` that runs `body`, a script for `sh`
/// (its `#!` line, if any, is a comment): the script written beside it as
/// `<path>.body`, the program a link to [`SHIM`]. A program already at `path`
/// is replaced. Returns the program's path on the host, to run (or to put in
/// an environment variable or on a `PATH`).
///
/// In the body `$0` is `<program>.body`, so `dirname "$0"` is the program's
/// directory. The parent directory must exist (`NotFound`).
///
/// On Windows the program is `<path>.cmd` (the returned path; a PATH search
/// by name finds it through PATHEXT) and the body `<path>.body`; in the body
/// `$0` is that body path with forward slashes.
pub fn install_program(fs: &dyn Fs, path: &Path, body: &str) -> io::Result<PathBuf> {
    if fs.os().flavor() == Flavor::Windows {
        return install_windows(fs, path, body);
    }
    let host = host_fs()?;
    shim_ready(&host, Path::new(SHIM))?;
    fs.write_atomic(&beside(path), body.as_bytes(), Perms::Exact(Mode::FILE))?;
    let real = fs.real_path(path)?;
    link(&host, Path::new(SHIM), &real)?;
    Ok(real)
}

/// Whether this host can run a fixture program: unix always, Windows when
/// `sh` runs (Git for Windows' on the PATH). The one answer every test that
/// installs a program asks before it does, so a host without `sh` skips
/// instead of failing.
pub fn runs_scripts() -> bool {
    if os::host().flavor() == Flavor::Unix {
        return true;
    }
    static SH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SH.get_or_init(|| {
        std::process::Command::new("sh")
            .args(["-c", "exit 0"])
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// The batch file every Windows fixture program is: it runs the body that
/// sits beside it, named like it with the extension `.body`, with `sh` (on
/// the PATH, else Git for Windows' default install), passing every argument
/// and returning the body's status.
pub const WINDOWS_SHIM: &str = "@echo off\r\n\
setlocal\r\n\
set \"BODY=%~dpn0.body\"\r\n\
set \"BODY=%BODY:\\=/%\"\r\n\
where sh >nul 2>nul\r\n\
if not errorlevel 1 (\r\n\
sh \"%BODY%\" %*\r\n\
exit /b %ERRORLEVEL%\r\n\
)\r\n\
for %%S in (\"%ProgramFiles%\\Git\\bin\\sh.exe\" \"C:\\Program Files\\Git\\bin\\sh.exe\") do (\r\n\
if exist %%S (\r\n\
%%S \"%BODY%\" %*\r\n\
exit /b %ERRORLEVEL%\r\n\
)\r\n\
)\r\n\
echo fixture program: no sh found 1>&2\r\n\
exit /b 127\r\n";

/// The Windows form of [`install_program`]: `<path>.cmd` and `<path>.body`.
fn install_windows(fs: &dyn Fs, path: &Path, body: &str) -> io::Result<PathBuf> {
    let mut name = path.as_os_str().to_owned();
    name.push(".cmd");
    let program = PathBuf::from(name);
    fs.write_atomic(&beside(path), body.as_bytes(), Perms::Exact(Mode::FILE))?;
    fs.write_atomic(&program, WINDOWS_SHIM.as_bytes(), Perms::Exact(Mode::FILE))?;
    fs.real_path(&program)
}

/// `<program>.body`.
fn beside(program: &Path) -> PathBuf {
    let mut body = program.as_os_str().to_owned();
    body.push(".body");
    PathBuf::from(body)
}

/// The host's own filesystem: a link's target is a real path, which a
/// re-rooted filesystem would re-root.
fn host_fs() -> io::Result<Os> {
    let host = os::host();
    let top = host.flavor().top();
    Os::new(host, Path::new(top))
}

/// The shim is there and executable; its mode is the one thing a checkout
/// that does not keep modes loses.
fn shim_ready(host: &dyn Fs, shim: &Path) -> io::Result<()> {
    if host.metadata(shim)?.executable {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("{} lost its execute bit", shim.display()),
    ))
}

/// A link at `at` to `shim`, replacing what is there.
fn link(host: &dyn Fs, shim: &Path, at: &Path) -> io::Result<()> {
    if host.symlink_metadata(at).is_ok() {
        host.remove_file(at)?;
    }
    host.symlink_dir(shim, at)
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
