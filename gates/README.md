# The gates

`gates.just` is the kit's recipes, imported by the repository's justfile (its
header lists the variables the justfile defines); `lefthook.yml` the hooks.
Copy the directory, then see `../templates/README.md` for the files a consumer
adds beside it. Changing the gates: `MIGRATING.md`.

## Mutation testing

Without a mutation gate, tests that execute code and never check it pass. The
gate (`just mutants-staged`, in `gates/gates.just`) changes the code a commit
touches, one mutation at a time, and fails when too many survive. It runs
[cherenkov](https://github.com/benjaminabbitt/cherenkov), which applies each
mutant to a running test program under GDB instead of rebuilding the crate for
every mutant: on `tidemark-files` (400 mutants) the gate took 4 minutes cold where
cargo-mutants took 12; on a small crate, where building the tests is most of the
run, the two are close.

What a run does, in the staged tree (`_staged-tree`):

1. `git diff --cached -U0` of the staged `*.rs` files, without `*.test.rs` and
   `tests/` files (cherenkov plans every function of a package whose tests a
   diff changes, which is not the commit's code).
2. `cherenkov plan --in-diff`, checked by `gates/mutants-judge.sh guard`: every
   planned mutant must be in a file of the diff and span an added line. One
   that does not fails the gate, naming it, before anything runs.
3. `cherenkov run --in-diff --format json --ephemeral`, without
   `CARGO_TARGET_DIR` (cherenkov skips its viability check when it is set; the
   staged tree's `target/` links to the shared build directory instead). The
   event stream, the plan and the deficiency log are kept in
   `target/logs/mutants-staged/`.
4. `gates/mutants-judge.sh judge` computes the kill rate by tier from the
   stream, against `mutation_thresholds` (longest path prefix wins; a file under
   no tier fails).

Killed is `killed` or `timeout`. Unkilled is `survived`, `not-called` (no test
calls the function) or `not-reached` (no test reaches the site). `unviable`
mutants (rustc rejects them) and `unsupported` ones (cherenkov cannot run
them: inlined code, a return value it cannot build, and so on) are outside the
rate. A pass prints how many were unsupported and by which reason; `deficiencies.jsonl`
has each one. Unsupported is not covered: a high count is a reason to read it.
A run that did not finish, a planned mutant with no verdict, or a mutant that
`error`ed fails the gate rather than passing on the rest.

### A whole tree, and the scheduled run

`just mutants-paths <dir>...` runs every mutant of the Rust sources under the
directories, over the committed tree (HEAD in the same throwaway worktree), and
judges them the same way; its logs are in `target/logs/mutants-paths/`. It has
no diff, so there is no guard. `templates/ci.yml` runs `just mutants-paths
crates` on a schedule (weekly by default; the cron line and `MUTATION_PATHS`
are at the top of the file) and on dispatch, so code no commit has touched
lately is still measured. `mutants-staged` stays the commit-time tool.

`CHERENKOV_JOBS` (default 3) is how many mutants run at once; a run that writes
nothing for 25 minutes is stopped. `unevaluable` and `evaluator-raised` mutants
are reported as unjudged and counted neither way. Each run keeps cherenkov's
`verdicts.jsonl` in its log directory.

### Adopting it

- Copy `gates/gates.just` and `gates/mutants-judge.sh` (keep the mode; the
  recipe runs it), and `scripts/mutants-judge.selftest.sh` if the repository
  runs its kit's self-tests. `.cargo/mutants.toml` stays: cherenkov reads it.
- Install `cherenkov` and GDB 14 or later on every machine that runs the gate
  (Linux x86-64; ptrace must be allowed, so a container needs
  `--cap-add=SYS_PTRACE` and `--security-opt seccomp=unconfined`). Cherenkov
  has no published release or install script: build it from its repository
  (`cargo build --release -p cherenkov`, which needs `protoc`) and put the
  binary on `PATH`. A missing cherenkov or GDB fails the gate.
- `mutants.workspace = true` and `#[cfg_attr(test, mutants::skip)]` keep working:
  cherenkov skips annotated functions.
- Replace the ltk rules for `cargo mutants` with the ones in `ltk-rules.yaml`
  (they block raw `cherenkov` runs).
- Nothing is committed by the gate. Cherenkov's own `--verdicts` file and run
  store are not used: a staged-diff run would write a partial file.
