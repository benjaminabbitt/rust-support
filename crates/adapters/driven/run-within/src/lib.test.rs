//! A run is over when its program is, however it ends; none of it by
//! sleeping in a test: a deadline is a tiny one, a program that must still
//! be running is `sleep 30`, and "promptly" is an assertion that a run did
//! not take as long as that.

use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::time::{Duration, Instant};

use file_system::{Fs, Perms, Rooted};
use os::{Flavor, Mode};

use super::*;

/// Far longer than anything here takes, far shorter than a `sleep 30`.
const PROMPT: Duration = Duration::from_secs(10);
const TINY: Duration = Duration::from_millis(30);
const LONG: Duration = Duration::from_secs(60);

fn runs_scripts() -> bool {
    os::host().flavor() == Flavor::Unix
}

/// A directory of the test's own, and a script in it.
struct Machine {
    fs: Rooted,
    dir: PathBuf,
}

impl Machine {
    fn new() -> Machine {
        let fs = Rooted::temp().unwrap();
        let dir = os::fixture("/bin");
        fs.create_dir_all(&dir, Mode::DIR).unwrap();
        Machine { fs, dir }
    }

    fn spec(&self, body: &str) -> Spec {
        let path =
            install_script(&self.fs, &self.dir, "prog", &format!("#!/bin/sh\n{body}\n")).unwrap();
        // Run by the interpreter, never exec'd: see `install_script`.
        Spec::new("/bin/sh").args([path])
    }

    fn real_dir(&self) -> PathBuf {
        self.fs.real_path(&self.dir).unwrap()
    }
}

fn run(body: &str, within: &Within) -> Outcome {
    run_within(&Machine::new().spec(body), within).unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn code(status: Option<ExitStatus>) -> Option<i32> {
    status.and_then(|s| s.code())
}

#[test]
fn output_and_exit_status_come_back_with_the_streams_apart() {
    if !runs_scripts() {
        return;
    }
    let out = run("echo out; echo err >&2; exit 3", &Within::new(LONG));
    assert_eq!(code(out.status), Some(3));
    assert_eq!(text(&out.stdout), "out\n");
    assert_eq!(text(&out.stderr), "err\n");
    assert!(!out.timed_out && !out.truncated && !out.drain_incomplete);
    let out = run("exit 0", &Within::new(LONG));
    assert_eq!(code(out.status), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty());
}

#[test]
fn output_larger_than_a_pipe_is_all_kept() {
    if !runs_scripts() {
        return;
    }
    let out = run(
        "head -c 300000 /dev/zero | tr '\\0' x; head -c 200000 /dev/zero | tr '\\0' y >&2",
        &Within::new(LONG),
    );
    assert_eq!(out.stdout.len(), 300_000);
    assert_eq!(out.stderr.len(), 200_000);
    assert!(!out.truncated);
}

#[test]
fn the_cap_is_per_stream_and_says_it_cut() {
    if !runs_scripts() {
        return;
    }
    let within = Within::new(LONG).max_bytes(10);
    let out = run("printf 0123456789; printf abcdefghij >&2", &within);
    assert_eq!(
        (text(&out.stdout), text(&out.stderr)),
        ("0123456789".into(), "abcdefghij".into())
    );
    assert!(!out.truncated, "exactly the cap is not over it");
    let out = run("printf 0123456789A; printf abc >&2", &within);
    assert_eq!(text(&out.stdout), "0123456789");
    assert_eq!(text(&out.stderr), "abc");
    assert!(out.truncated);
    let out = run("printf abc; printf 0123456789A >&2", &within);
    assert_eq!(text(&out.stdout), "abc");
    assert_eq!(text(&out.stderr), "0123456789");
    assert!(out.truncated, "either stream's cut counts");
}

#[test]
fn a_flood_over_the_cap_does_not_block_the_program() {
    if !runs_scripts() {
        return;
    }
    let within = Within::new(LONG).max_bytes(100);
    let out = run("head -c 1000000 /dev/zero | tr '\\0' x", &within);
    assert_eq!(out.stdout.len(), 100);
    assert!(out.truncated && !out.timed_out);
    assert_eq!(code(out.status), Some(0));
}

#[test]
fn the_environment_is_exactly_the_specs() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let spec = machine
        .spec("echo \"a=${A-unset} b=${B-unset} home=${HOME-unset}\"")
        .envs([("A", "1"), ("B", "x")])
        .envs([("B", "2")]);
    let out = run_within(&spec, &Within::new(LONG)).unwrap();
    assert_eq!(text(&out.stdout), "a=1 b=2 home=unset\n");
}

#[test]
fn arguments_and_the_working_directory_are_the_specs() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let spec = machine
        .spec("echo \"$# $1 $2\"; pwd -P")
        .args(["one"])
        .args(["two words"])
        .current_dir(machine.real_dir());
    let out = run_within(&spec, &Within::new(LONG)).unwrap();
    let real = machine.real_dir();
    assert_eq!(
        text(&out.stdout),
        format!("2 one two words\n{}\n", real.display())
    );
}

#[test]
fn input_is_fed_and_closed() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let big = vec![b'z'; 300_000];
    let out = run_within(&machine.spec("cat").stdin(big.clone()), &Within::new(LONG)).unwrap();
    assert_eq!(out.stdout, big);
    let out = run_within(
        &machine.spec("cat").stdin(b"fed".to_vec()),
        &Within::new(LONG),
    )
    .unwrap();
    assert_eq!(text(&out.stdout), "fed");
}

#[test]
fn without_input_stdin_is_closed_at_once() {
    if !runs_scripts() {
        return;
    }
    let out = run("cat; echo after", &Within::new(LONG));
    assert_eq!(text(&out.stdout), "after\n");
}

#[test]
fn a_program_that_never_reads_its_input_does_not_hold_the_run() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let spec = machine.spec("exec sleep 30").stdin(vec![b'q'; 1_000_000]);
    let started = Instant::now();
    let out = run_within(&spec, &Within::new(TINY)).unwrap();
    assert!(out.timed_out);
    assert!(started.elapsed() < PROMPT);
    let spec = machine.spec("exit 0").stdin(vec![b'q'; 1_000_000]);
    let out = run_within(&spec, &Within::new(LONG)).unwrap();
    assert_eq!(code(out.status), Some(0));
}

#[test]
fn a_program_past_its_deadline_is_killed_and_the_run_returns_promptly() {
    if !runs_scripts() {
        return;
    }
    let started = Instant::now();
    let out = run("exec sleep 30", &Within::new(TINY));
    assert!(started.elapsed() < PROMPT, "{:?}", started.elapsed());
    assert!(out.timed_out);
    assert_eq!(out.status, None);
    assert!(!out.drain_incomplete);
}

#[test]
fn the_whole_tree_dies_at_the_deadline_and_so_do_the_pipes() {
    if !runs_scripts() {
        return;
    }
    // A background sleep holds both pipes, as a helper a program started
    // would. The pipes end only if it was killed with its parent. The
    // deadline is long enough for the script to have started it.
    let started = Instant::now();
    let out = run(
        "sleep 30 &\necho $!\nwait",
        &Within::new(Duration::from_millis(500)).drain_grace(PROMPT),
    );
    assert!(started.elapsed() < PROMPT, "{:?}", started.elapsed());
    assert!(out.timed_out);
    assert!(
        text(&out.stdout).trim().parse::<u32>().is_ok(),
        "the descendant started: {:?}",
        text(&out.stdout)
    );
    assert!(
        !out.drain_incomplete,
        "a surviving descendant holds the pipes"
    );
}

#[test]
fn a_descendant_that_outlives_a_normal_exit_does_not_hang_the_run() {
    if !runs_scripts() {
        return;
    }
    let started = Instant::now();
    let out = run("sleep 5 &\necho done", &Within::new(LONG).drain_grace(TINY));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(code(out.status), Some(0));
    assert!(!out.timed_out);
    assert_eq!(text(&out.stdout), "done\n", "what was read is kept");
    assert!(out.drain_incomplete);
}

#[test]
fn a_descendant_that_outlives_a_kill_by_escaping_the_tree_does_not_hang_the_run() {
    if !runs_scripts() {
        return;
    }
    // setsid is the documented way out of the tree.
    let machine = Machine::new();
    let spec = machine.spec("setsid sleep 5 &\nexec sleep 30");
    let started = Instant::now();
    let out = run_within(
        &spec,
        &Within::new(Duration::from_millis(300)).drain_grace(TINY),
    );
    let out = out.unwrap();
    assert!(started.elapsed() < Duration::from_secs(4));
    assert!(out.timed_out);
}

#[test]
fn an_unbounded_pause_is_not_one_the_deadline_waits_out() {
    if !runs_scripts() {
        return;
    }
    let started = Instant::now();
    let out = run("exec sleep 30", &Within::new(Duration::ZERO));
    assert!(out.timed_out);
    assert!(started.elapsed() < PROMPT);
}

#[test]
fn a_program_that_is_not_there_is_not_found() {
    let error = run_within(&Spec::new("/no/such/program"), &Within::new(LONG)).unwrap_err();
    assert!(matches!(error, RunError::NotFound { .. }), "{error}");
    assert_eq!(error.program(), "/no/such/program");
    assert_eq!(error.io().kind(), io::ErrorKind::NotFound);
}

#[test]
fn a_missing_working_directory_is_not_found_too() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let spec = machine.spec("exit 0").current_dir("/no/such/dir");
    let error = run_within(&spec, &Within::new(LONG)).unwrap_err();
    assert!(matches!(error, RunError::NotFound { .. }), "{error}");
}

#[test]
fn a_program_that_is_not_executable_is_unrunnable_not_missing() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let path = machine.dir.join("plain");
    machine
        .fs
        .write_atomic(&path, b"#!/bin/sh\n", Perms::Exact(Mode::FILE))
        .unwrap();
    let spec = Spec::new(machine.fs.real_path(&path).unwrap());
    let error = run_within(&spec, &Within::new(LONG)).unwrap_err();
    assert!(matches!(error, RunError::Unrunnable { .. }), "{error}");
    assert_eq!(error.io().kind(), io::ErrorKind::PermissionDenied);
    // A directory is found and cannot be run.
    let error = run_within(&Spec::new(machine.real_dir()), &Within::new(LONG)).unwrap_err();
    assert!(matches!(error, RunError::Unrunnable { .. }), "{error}");
}

#[test]
fn the_defaults_and_their_overrides() {
    let within = Within::new(Duration::from_secs(7));
    assert_eq!(within.deadline, Duration::from_secs(7));
    assert_eq!(within.drain_grace, Duration::from_secs(2));
    assert_eq!(within.max_bytes, 64 * 1024 * 1024);
    assert_eq!(within.stop_grace, Duration::from_secs(5));
    let within = within.drain_grace(TINY).max_bytes(5).stop_grace(LONG);
    assert_eq!(
        (within.drain_grace, within.max_bytes, within.stop_grace),
        (TINY, 5, LONG)
    );
    assert_eq!(within.deadline, Duration::from_secs(7));
}

// --- a stop

/// `body` run until it is over, with a stop requested once it says it is
/// ready (`ready` in the body is a command that says so: it touches a file
/// the test watches), so its traps are set before the ask.
fn stopped(body: &str, within: &Within) -> (Outcome, Duration) {
    let machine = Machine::new();
    let ready = machine.dir.join("ready");
    let real = machine.real_dir().join("ready");
    let spec = machine.spec(&body.replace("ready", &format!(": > '{}'", real.display())));
    let stop = Stop::new();
    let began = Instant::now();
    let run = {
        let (stop, within) = (stop.clone(), *within);
        std::thread::spawn(move || run_within_stopped_by(&spec, &within, &stop, |_| {}).unwrap())
    };
    let deadline = Instant::now() + PROMPT;
    while !machine.fs.exists(&ready).unwrap() && Instant::now() < deadline {
        std::thread::yield_now();
    }
    stop.request();
    let out = run.join().unwrap();
    (out, began.elapsed())
}

#[test]
fn a_stop_asks_the_tree_to_stop_and_the_grace_lets_it_finish() {
    if !runs_scripts() {
        return;
    }
    // The program hears the ask and exits on its own terms, inside the grace.
    let (out, took) = stopped(
        "trap 'echo asked; exit 7' TERM; ready; sleep 30 & wait",
        &Within::new(LONG).stop_grace(LONG),
    );
    assert!(out.stopped && !out.timed_out);
    assert_eq!(code(out.status), Some(7), "the ask, not a kill, ended it");
    assert_eq!(text(&out.stdout), "asked\n");
    assert!(took < PROMPT, "the stop took {took:?}");
}

#[test]
fn a_tree_that_ignores_the_ask_is_killed_once_the_grace_is_over() {
    if !runs_scripts() {
        return;
    }
    let grace = Duration::from_millis(300);
    let (out, took) = stopped(
        "trap '' TERM; ready; sleep 30",
        &Within::new(LONG).stop_grace(grace),
    );
    assert!(out.stopped && !out.timed_out);
    assert_eq!(code(out.status), None, "a kill ended it");
    assert!(took >= grace, "killed before the grace was over: {took:?}");
    assert!(took < PROMPT, "the stop took {took:?}");
}

#[test]
fn a_program_that_exits_by_itself_is_not_stopped() {
    if !runs_scripts() {
        return;
    }
    let out = run("exit 0", &Within::new(LONG));
    assert!(!out.stopped && !out.timed_out);
    let stop = Stop::new();
    let out = run_within_stopped_by(
        &Machine::new().spec("exit 4"),
        &Within::new(LONG),
        &stop,
        |_| {},
    )
    .unwrap();
    assert!(!out.stopped);
    assert_eq!(code(out.status), Some(4));
}

// --- the system's calls failing, which a real program does not make them do.

/// A started program whose calls are scripted.
struct Fake {
    waits: Vec<io::Result<Option<ExitStatus>>>,
    asks: usize,
    kill: Option<io::Error>,
    killed: bool,
    /// The grace each ask to stop was given.
    terminated: Vec<Duration>,
}

impl Fake {
    fn new(waits: Vec<io::Result<Option<ExitStatus>>>, kill: Option<io::Error>) -> Fake {
        Fake {
            waits,
            asks: 0,
            kill,
            killed: false,
            terminated: Vec::new(),
        }
    }
}

impl Running for Fake {
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.asks += 1;
        if self.waits.is_empty() {
            Ok(None)
        } else {
            self.waits.remove(0)
        }
    }

    fn kill_tree(&mut self) -> io::Result<()> {
        self.killed = true;
        self.kill.take().map_or(Ok(()), Err)
    }

    fn terminate_tree(&mut self, grace: Duration) -> io::Result<()> {
        self.terminated.push(grace);
        self.kill.take().map_or(Ok(()), Err)
    }
}

fn waited_until(fake: &mut Fake, deadline: Duration, stop: &Stop) -> Result<Over, RunError> {
    let (tx, rx) = mpsc::channel();
    let _keep = tx;
    let until = Until {
        deadline,
        stop,
        stop_grace: TINY,
    };
    wait(fake, &Spec::new("demo"), &until, &rx, &mut Ended::default())
}

/// The status a wait without a stop gave: `None` at the deadline.
fn waited(fake: &mut Fake, deadline: Duration) -> Result<Option<ExitStatus>, RunError> {
    waited_until(fake, deadline, &Stop::new()).map(|over| match over {
        Over::Exited(status) => Some(status),
        Over::TimedOut => None,
        Over::Stopped(_) => panic!("stopped with no stop requested"),
    })
}

#[test]
fn a_requested_stop_asks_the_tree_with_its_grace_and_gives_the_status_after() {
    if !runs_scripts() {
        return;
    }
    let status = run("exit 9", &Within::new(LONG)).status.unwrap();
    let stop = Stop::new();
    stop.request();
    let mut fake = Fake::new(vec![Ok(None), Ok(Some(status))], None);
    let over = waited_until(&mut fake, LONG, &stop).unwrap();
    assert_eq!(over, Over::Stopped(Some(status)));
    assert_eq!(fake.terminated, [TINY]);
    assert!(!fake.killed, "asked, not killed outright");
}

#[test]
fn a_program_over_when_the_stop_is_requested_is_not_stopped() {
    if !runs_scripts() {
        return;
    }
    let status = run("exit 0", &Within::new(LONG)).status.unwrap();
    let stop = Stop::new();
    stop.request();
    let mut fake = Fake::new(vec![Ok(Some(status))], None);
    assert_eq!(
        waited_until(&mut fake, LONG, &stop).unwrap(),
        Over::Exited(status)
    );
    assert!(fake.terminated.is_empty());
}

#[test]
fn a_stop_whose_ask_fails_is_a_kill_error() {
    let stop = Stop::new();
    stop.request();
    let mut fake = Fake::new(vec![Ok(None)], Some(io::Error::other("denied")));
    let error = waited_until(&mut fake, LONG, &stop).unwrap_err();
    assert!(matches!(error, RunError::Kill { .. }), "{error}");
    assert_eq!(error.io().to_string(), "denied");
}

#[test]
fn a_wait_that_fails_kills_the_tree_and_says_so() {
    let mut fake = Fake::new(vec![Err(io::Error::other("lost"))], None);
    let error = waited(&mut fake, LONG).unwrap_err();
    assert!(matches!(error, RunError::Wait { .. }), "{error}");
    assert_eq!(error.io().to_string(), "lost");
    assert!(fake.killed);
}

#[test]
fn a_kill_that_fails_at_the_deadline_is_an_error_not_a_timeout() {
    let mut fake = Fake::new(vec![Ok(None)], Some(io::Error::other("denied")));
    let error = waited(&mut fake, Duration::ZERO).unwrap_err();
    assert!(matches!(error, RunError::Kill { .. }), "{error}");
    assert_eq!(error.program(), "demo");
}

#[test]
fn a_program_still_running_is_asked_again_until_it_is_over() {
    if !runs_scripts() {
        return;
    }
    let status = run("exit 0", &Within::new(LONG)).status.unwrap();
    let mut fake = Fake::new(vec![Ok(None), Ok(None), Ok(Some(status))], None);
    assert_eq!(waited(&mut fake, LONG).unwrap(), Some(status));
    assert_eq!(fake.asks, 3);
    assert!(!fake.killed);
}

#[test]
fn a_program_still_running_at_the_deadline_is_killed_without_a_status() {
    let mut fake = Fake::new(vec![], None);
    assert_eq!(waited(&mut fake, TINY).unwrap(), None);
    assert!(fake.killed);
    assert!(fake.asks >= 1);
}

// --- ETXTBSY

/// The race behind "text file busy", forced rather than waited for: a child
/// holds a copy of the descriptor a script was written through (here by being
/// given it as stdout, where a thread's fork holds it between fork and exec),
/// and the writer is long closed.
#[test]
fn a_script_a_child_still_holds_for_writing_cannot_be_exec_d_but_can_be_interpreted() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let path = install_script(&machine.fs, &machine.dir, "racy", "#!/bin/sh\necho ran\n").unwrap();
    let writer = machine
        .fs
        .open(
            &machine.dir.join("racy"),
            file_system::Open::Create(Mode::from_bits(0o755)),
        )
        .unwrap();
    let mut holder = std::process::Command::new("/bin/sh")
        .args(["-c", "read line"])
        .stdin(std::process::Stdio::piped())
        .stdout(writer)
        .spawn()
        .unwrap();
    // The parent's writer was moved into the child's stdout and is closed
    // here; only the child holds the file for writing.

    let error = run_within(&Spec::new(&path), &Within::new(PROMPT)).unwrap_err();
    assert_eq!(
        error.io().kind(),
        io::ErrorKind::ExecutableFileBusy,
        "{error}"
    );

    let out = run_within(&Spec::new("/bin/sh").args([&path]), &Within::new(PROMPT)).unwrap();
    assert_eq!(text(&out.stdout), "ran\n");

    drop(holder.stdin.take());
    holder.wait().unwrap();
    let out = run_within(&Spec::new(&path), &Within::new(PROMPT)).unwrap();
    assert_eq!(text(&out.stdout), "ran\n", "free once the holder is gone");
}

#[test]
fn draining_waits_for_the_readers_only_up_to_the_grace() {
    let (tx, rx) = mpsc::channel();
    let mut ended = Ended::default();
    assert!(
        !drain(&rx, &mut ended, TINY),
        "none ended, one grace passed"
    );
    tx.send(()).unwrap();
    assert!(!drain(&rx, &mut ended, TINY), "one of two");
    assert_eq!(ended.0, 1);
    tx.send(()).unwrap();
    assert!(drain(&rx, &mut ended, TINY));
    assert!(ended.both());
    assert!(
        drain(&rx, &mut ended, Duration::ZERO),
        "nothing left to wait for"
    );
    let mut none = Ended::default();
    assert!(!drain(&rx, &mut none, Duration::ZERO));
}

// --- started

#[test]
fn started_is_called_once_with_the_childs_pid_after_the_spawn() {
    if !runs_scripts() {
        return;
    }
    let machine = Machine::new();
    let spec = machine.spec(&format!("echo $$ > {}/pid", machine.real_dir().display()));
    let mut seen = Vec::new();
    let out = run_within_started(&spec, &Within::new(LONG), |pid| seen.push(pid)).unwrap();
    assert_eq!(code(out.status), Some(0));
    assert_eq!(seen.len(), 1);
    let written = machine.fs.read_to_string(&machine.dir.join("pid")).unwrap();
    assert_eq!(written.trim(), seen[0].to_string());
}

#[test]
fn started_is_not_called_when_the_spawn_fails() {
    let mut called = false;
    let error = run_within_started(&Spec::new("/no/such/program"), &Within::new(LONG), |_| {
        called = true
    })
    .unwrap_err();
    assert!(matches!(error, RunError::NotFound { .. }), "{error}");
    assert!(!called);
}

#[test]
fn started_sees_a_program_that_is_then_killed_at_its_deadline() {
    if !runs_scripts() {
        return;
    }
    let mut seen = None;
    let out = run_within_started(
        &Machine::new().spec("exec sleep 30"),
        &Within::new(TINY),
        |pid| seen = Some(pid),
    )
    .unwrap();
    assert!(out.timed_out);
    assert!(seen.is_some());
}

/// Ruling 84: a spec's `Debug` names its variables and gives its input's
/// length, never a value or the input itself; the rest renders as ever.
#[test]
fn a_specs_debug_names_its_variables_and_withholds_values_and_input() {
    let spec = Spec::new("prog")
        .args(["--flag"])
        .envs([("TOKEN", "secret-value")])
        .current_dir("/work")
        .stdin("secret-input");
    for shown in [format!("{spec:?}"), format!("{spec:#?}")] {
        assert!(!shown.contains("secret-value"), "{shown}");
        assert!(!shown.contains("secret-input"), "{shown}");
        // Nor as the derive would render it, a list of its bytes.
        assert!(!shown.contains("115"), "{shown}");
        assert!(shown.contains("TOKEN"), "{shown}");
        assert!(shown.contains("12 bytes"), "{shown}");
        assert!(shown.contains("prog"), "{shown}");
        assert!(shown.contains("--flag"), "{shown}");
        assert!(shown.contains("/work"), "{shown}");
    }
    let without = format!("{:?}", Spec::new("prog"));
    assert!(without.contains("stdin: None"), "{without}");
}

/// A program called `name` in a directory of its own, which only a `PATH`
/// naming that directory finds.
fn on_a_path_of_its_own(name: &str, body: &str) -> (Rooted, PathBuf) {
    let fs = Rooted::temp().unwrap();
    let dir = os::fixture("/tools");
    fs.create_dir_all(&dir, Mode::DIR).unwrap();
    fixture_program::install_program(&fs, &dir.join(name), body).unwrap();
    let real = fs.real_path(&dir).unwrap();
    (fs, real)
}

#[test]
fn a_bare_name_is_found_on_the_specs_path_not_the_callers() {
    if !runs_scripts() {
        return;
    }
    let (_fs, dir) = on_a_path_of_its_own("demo-tool", "echo found");
    let on_path = Spec::new("demo-tool").envs([("PATH", dir.as_os_str())]);
    let out = run_within(&on_path, &Within::new(LONG)).unwrap();
    assert_eq!(text(&out.stdout), "found\n");
    let no_path = Spec::new("demo-tool");
    let error = run_within(&no_path, &Within::new(LONG)).unwrap_err();
    assert!(matches!(error, RunError::NotFound { .. }), "{error}");
}

#[test]
fn a_bare_name_on_a_cleared_environment_still_runs_and_its_tree_is_still_killed() {
    if !runs_scripts() {
        return;
    }
    let (_fs, dir) = on_a_path_of_its_own("demo-tree", "sleep 30 &\necho $!\nwait");
    let path = format!("{}:/bin:/usr/bin", dir.display());
    let spec = Spec::new("demo-tree").envs([("PATH", path)]);
    let started = Instant::now();
    let out = run_within(
        &spec,
        &Within::new(Duration::from_millis(500)).drain_grace(PROMPT),
    )
    .unwrap();
    assert!(started.elapsed() < PROMPT, "{:?}", started.elapsed());
    assert!(out.timed_out);
    assert!(text(&out.stdout).trim().parse::<u32>().is_ok());
    assert!(!out.drain_incomplete, "the descendant was killed with it");
}

#[test]
fn a_relative_path_entry_is_searched_in_the_specs_working_directory() {
    if !runs_scripts() {
        return;
    }
    let (_fs, dir) = on_a_path_of_its_own("demo-rel", "echo relative");
    let parent = dir.parent().unwrap().to_path_buf();
    let spec = Spec::new("demo-rel")
        .envs([("PATH", "tools")])
        .current_dir(parent);
    let out = run_within(&spec, &Within::new(LONG)).unwrap();
    assert_eq!(text(&out.stdout), "relative\n");
}

#[test]
fn the_program_to_spawn_is_searched_on_the_specs_own_path_and_a_miss_stays_bare() {
    if !runs_scripts() {
        return;
    }
    let (_fs, dir) = on_a_path_of_its_own("demo-pick", "true");
    let found = Spec::new("demo-pick").envs([("PATH", dir.as_os_str())]);
    assert_eq!(PathBuf::from(found.program_path()), dir.join("demo-pick"));
    let missed = Spec::new("demo-pick").envs([("PATH", "/nowhere")]);
    assert_eq!(missed.program_path(), OsString::from("demo-pick"));
    let slashed = Spec::new("./demo-pick").envs([("PATH", dir.as_os_str())]);
    assert_eq!(slashed.program_path(), OsString::from("./demo-pick"));
}
