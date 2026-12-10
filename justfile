# The pre-commit gates and their recipes (fmt, fmt-check, fmt-staged, test,
# test-staged, mutants-staged, lint-deps, secrets-scan-staged and the `_run`
# machinery and extractors) are gates/gates.just, imported below; this file
# gives them rust-support's parameters and keeps its own recipes (`build`,
# `lint`, `lint-vocab`, `selftest-gate-kit`, `test-pkg`); the OS gates (`lint-os`, `lint-clippy-sync`,
# `check-windows`) are templates/os-gates.just, which consumers copy.
# cargo-deny's duplicate-version warnings stay in target/logs/lint-deps.log,
# not silenced in deny.toml.

TOP := `git rev-parse --show-toplevel`

# Cross-project dependency automation (tools/dev); .dev is a gitignored link
# made by `tools/dev/install.sh`, absent in a fresh clone and CI.
mod? dev '.dev'

import 'gates/gates.just'
import 'templates/os-gates.just'
import 'templates/fixture-gates.just'
import 'templates/arch-gates.just'

# What templates/os-gates.just takes from this justfile.
windows_packages := "-p os -p file-system -p file-lock -p project-dir -p run-within -p process-env -p ply -p fixture-program -p bearer-token -p local-record -p local-instance"
clippy_template := TOP / "templates/clippy-disallowed.toml"
# What templates/arch-gates.just takes from this justfile.
arch_lint := "cargo run -q -p arch-lint --"

# `cargo run` builds it on demand.
_arch-lint-ready:
    @true

# The staged tree is a sibling of the checkout, not under target/: cargo
# reads .cargo/config.toml from every parent directory, so under the checkout
# it would pick up a local-deps override (.cargo/local-deps.toml) and gate the
# sibling checkouts instead of the commit's pinned dependencies.
staged_tree := "../.{name}.staged"

# No feature is turned on by what a commit changes.
feature_rules := ""
features_prepare := ""

# Mutation kill-rate thresholds, percent, by crate path: the one place they
# are stated. A mutant is judged by the longest prefix its file matches; one
# matching none fails the gate, so a new tier gets a threshold before it gets
# code. This repository has no domain, so its hand-written tiers are the
# core (pure computation), the adapters and the root's helper libraries, all
# at 90.
mutation_thresholds := "crates/core=90 crates/adapters=90 crates/root/lib=90 crates/root/bin=90"

# Staged paths outside any crate that can change what every crate builds or
# tests (bash globs, `*` crossing `/`): one of these staged tests the whole
# workspace.
workspace_wide := "Cargo.toml Cargo.lock rust-toolchain.toml clippy.toml .cargo/config.toml .cargo/config"

# Build every crate.
[no-exit-message]
build:
    #!/usr/bin/env bash
    set -euo pipefail
    terse=(-q --message-format=short)
    [ "${VERBOSE:-}" = 1 ] && terse=()
    exec just --justfile {{TOP}}/justfile _run build workspace cargo \
        cargo build "${terse[@]}" --manifest-path {{TOP}}/Cargo.toml --workspace

# Write each crate's diagnostics page, docs/diagnostics/<crate>.md, from its
# catalog (`locales/en-US/messages.ftl`): what each crate's staleness test
# holds the page to. A crate's name is its directory's.
[no-exit-message]
regen-diagnostic-pages:
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p {{TOP}}/docs/diagnostics
    cargo build -q --manifest-path {{TOP}}/Cargo.toml -p coded-diagnostic --example page
    page="${CARGO_TARGET_DIR:-{{TOP}}/target}/debug/examples/page"
    for ftl in {{TOP}}/crates/*/*/*/locales/en-US/messages.ftl; do
        krate="$(basename "$(dirname "$(dirname "$(dirname "$ftl")")")")"
        { echo "$krate"; cat "$ftl"; } | "$page" > "{{TOP}}/docs/diagnostics/$krate.md"
        echo "wrote docs/diagnostics/$krate.md"
    done

# Clippy, warnings denied: lefthook's `clippy` step. First the vocabulary rule
# (`lint-vocab`), and a check that the OS and filesystem rule consumers copy
# (templates/clippy-disallowed.toml) is the one this repository's own
# clippy.toml applies to itself.
[no-exit-message]
lint: lint-vocab lint-os lint-fixtures selftest-gate-kit lint-arch check-wasm-coded-diagnostic
    #!/usr/bin/env bash
    set -euo pipefail
    {{TOP}}/scripts/clippy-sync-check.sh --exact {{TOP}}/clippy.toml {{TOP}}/templates/clippy-disallowed.toml
    {{TOP}}/scripts/drop-worktree.selftest.sh
    {{TOP}}/scripts/output-budget.selftest.sh
    {{TOP}}/scripts/arch-gates.selftest.sh
    {{TOP}}/scripts/mutants-judge.selftest.sh
    {{TOP}}/scripts/gitleaks-apparent.selftest.sh
    # Clippy reads only the nearest clippy.toml, so the core's repeats the
    # root's nesting threshold and every entry of the OS and filesystem rule.
    {{TOP}}/scripts/clippy-sync-check.sh {{TOP}}/crates/core/clippy.toml {{TOP}}/templates/clippy-disallowed.toml
    root=$(grep '^excessive-nesting-threshold' {{TOP}}/clippy.toml)
    core=$(grep '^excessive-nesting-threshold' {{TOP}}/crates/core/clippy.toml)
    if [ "$root" != "$core" ]; then
        echo "FAIL lint: clippy.toml ($root) and crates/core/clippy.toml ($core) disagree on nesting" >&2
        exit 1
    fi
    terse=(-q --message-format=short)
    [ "${VERBOSE:-}" = 1 ] && terse=()
    exec just --justfile {{TOP}}/justfile _run lint workspace cargo \
        cargo clippy "${terse[@]}" --manifest-path {{TOP}}/Cargo.toml --workspace --all-targets -- -D warnings

# coded-diagnostic stays a dependency leaf that builds for the browser: the crate
# built for wasm32-unknown-unknown. Part of `lint`. The target is rustup's
# (`rustup target add wasm32-unknown-unknown`); without it this fails, saying
# so.
[no-exit-message]
check-wasm-coded-diagnostic:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
        echo "FAIL check-wasm-coded-diagnostic: the wasm32-unknown-unknown target is not installed: rustup target add wasm32-unknown-unknown" >&2
        exit 1
    fi
    terse=(-q --message-format=short)
    [ "${VERBOSE:-}" = 1 ] && terse=()
    exec just --justfile {{TOP}}/justfile _run check-wasm-coded-diagnostic coded-diagnostic cargo \
        cargo build "${terse[@]}" --manifest-path {{TOP}}/Cargo.toml -p coded-diagnostic --target wasm32-unknown-unknown

# The vocabulary rule: no consumer's word (task, session, bundle, plan, harp,
# taskloom, ctxloom) in the crates' sources, catalogs, manifests or docs; its
# own self-test first.
[no-exit-message]
lint-vocab:
    @{{TOP}}/scripts/vocabulary-check.selftest.sh
    @{{TOP}}/scripts/vocabulary-check.sh

# Wire lefthook's git hooks into the repository's .git/hooks. Worktrees share
# .git/hooks, so this is once per clone, and again whenever lefthook.yml or
# gates/lefthook.yml names a hook not installed yet. Needs lefthook (1.13.6)
# and gitleaks (v8), both by `go install`; cargo-nextest and
# cargo-deny by `cargo install <name> --locked`; jq, flock, setsid, ps
# and pkill; cherenkov (not published: see gates/README.md) and GDB 14 or
# later for `just mutants-staged`.
hooks-install:
    lefthook install

# The tests of the named crates only, by cargo-nextest (the gates' `_tests`):
# the quick loop on one crate. `just test` runs every crate's.
[no-exit-message]
test-pkg +packages: (_require-nextest "test-pkg")
    @just --justfile '{{TOP}}/justfile' _run test-pkg "{{packages}}" tests just --justfile '{{TOP}}/justfile' _tests {{packages}}

# The self-tests of the gate-kit's scripts against fixture trees; part of `lint`. A
# consumer copies the scripts, not these.
[no-exit-message]
selftest-gate-kit:
    @{{TOP}}/scripts/os-cfg-check.selftest.sh
    @{{TOP}}/scripts/clippy-sync-check.selftest.sh
    @{{TOP}}/scripts/clippy-disallowed.selftest.sh
    @{{TOP}}/scripts/exec-mode-check.selftest.sh

# The ltk rules template (templates/ltk-rules.yaml) against sample commands:
# needs ltk on PATH (`go install`), so it is not part of `lint`, which CI runs.
[no-exit-message]
selftest-ltk:
    @{{TOP}}/scripts/ltk-rules.selftest.sh
