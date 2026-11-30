//! The program every Windows fixture program is: it runs the script beside
//! it, named like it with the extension `.body`, with `sh`, handing on every
//! argument and returning the script's status. Standard library only: it is
//! compiled by the crate's build script, not linked into anything.

use std::path::PathBuf;
use std::process::{exit, Command};

/// The first `sh.exe` of the PATH, else Git for Windows' own.
fn sh() -> PathBuf {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in path
            .to_string_lossy()
            .split(';')
            .filter(|dir| !dir.is_empty())
        {
            let candidate = PathBuf::from(dir).join("sh.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    let mut roots: Vec<PathBuf> = ["ProgramFiles", "ProgramW6432"]
        .iter()
        .filter_map(|name| std::env::var_os(name))
        .map(PathBuf::from)
        .collect();
    roots.push(PathBuf::from("C:\\Program Files"));
    for root in roots {
        for relative in ["Git\\bin\\sh.exe", "Git\\usr\\bin\\sh.exe"] {
            let candidate = root.join(relative);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("sh")
}

fn main() {
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("fixture program: its own path is unknown");
        exit(127);
    };
    // Forward slashes: `sh` reads the script's path, and `dirname "$0"` in
    // the script then answers its directory.
    let body = exe
        .with_extension("body")
        .to_string_lossy()
        .replace('\\', "/");
    // The arguments reach the script as they were given: Git Bash's `sh`
    // would otherwise rewrite one that looks like a path (`/x`, `a:b`,
    // `refs/heads/main`) when the script starts a native program.
    match Command::new(sh())
        .env("MSYS_NO_PATHCONV", "1")
        .env("MSYS2_ARG_CONV_EXCL", "*")
        .arg(body)
        .args(std::env::args_os().skip(1))
        .status()
    {
        Ok(status) => exit(status.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("fixture program: no sh to run its script: {e}");
            exit(127);
        }
    }
}
