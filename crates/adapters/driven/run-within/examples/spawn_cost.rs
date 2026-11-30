//! What a spawn costs from a parent with a large resident set. Not a gate:
//! run it by hand, `cargo run --release -p run-within --example spawn_cost
//! [MiB]` (default 1024).
//!
//! std spawns with `posix_spawn`, which does not copy the parent's page
//! tables, unless a bare program name must be searched in a changed
//! environment, when it forks the whole parent. `run_within` resolves the
//! name first, so it takes the cheap path; the raw `Command` rows show the
//! cost it avoids.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use run_within::{run_within, Spec, Within};

fn time(name: &str, n: u32, mut each: impl FnMut()) {
    let start = Instant::now();
    for _ in 0..n {
        each();
    }
    let micros = start.elapsed().as_secs_f64() * 1e6 / f64::from(n);
    println!("{name:44} {micros:9.1} us/spawn");
}

fn raw(program: &str, path: bool) -> Command {
    let mut command = Command::new(program);
    command
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if path {
        command.env("PATH", "/usr/bin:/bin");
    }
    command
}

fn main() {
    let mib: usize = std::env::args()
        .nth(1)
        .map_or(1024, |text| text.parse().expect("MiB as a number"));
    let mut held = vec![0u8; mib << 20];
    for page in (0..held.len()).step_by(4096) {
        held[page] = 1;
    }
    let n = 100;
    println!("resident: about {mib} MiB, {n} spawns of `true` each");
    time("raw Command, bare name, env_clear + PATH", n, || {
        raw("true", true).spawn().unwrap().wait().unwrap();
    });
    time("raw Command, absolute path, env_clear", n, || {
        raw("/bin/true", false).spawn().unwrap().wait().unwrap();
    });
    let spec = Spec::new("true").envs([("PATH", "/usr/bin:/bin")]);
    let within = Within::new(Duration::from_secs(30));
    time("run_within, bare name, PATH in its env", n, || {
        run_within(&spec, &within).unwrap();
    });
    std::hint::black_box(&held);
}
