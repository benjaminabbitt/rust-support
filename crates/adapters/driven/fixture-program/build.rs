//! Compiles `shim/main.rs`, the program every Windows fixture program is
//! (`install_program`), to `OUT_DIR/fixture-shim.bin` for the crate to embed.
//! It is built for the host whatever the host is: only a Windows host runs
//! it, and an executable there is what a `Command` finds by name where a
//! batch file is not, and what takes an argument holding a line break.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    let env = process_env::EnvSnapshot::from_process();
    let rustc = env.var("RUSTC").expect("cargo names its rustc").to_owned();
    let out = PathBuf::from(env.var("OUT_DIR").expect("cargo names OUT_DIR"));
    let status = Command::new(rustc)
        .args([
            "--edition",
            "2021",
            "--crate-name",
            "fixture_shim",
            "--crate-type",
            "bin",
            "-C",
            "opt-level=s",
            "-C",
            "panic=abort",
            "-o",
        ])
        .arg(out.join("fixture-shim.bin"))
        .arg("shim/main.rs")
        .status()
        .expect("rustc runs");
    assert!(status.success(), "the fixture shim compiles");
    println!("cargo:rerun-if-changed=shim/main.rs");
}
