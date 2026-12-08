#!/usr/bin/env bash
# Self-test of os-cfg-check.sh against fixture trees: each OS-naming form is
# flagged outside an allowed crate (so a gate that passes everything goes
# red), a clean tree and a listed adapter crate pass, and a stale, malformed
# or widened entry fails.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
check="$here/os-cfg-check.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fixture() { # name, content, [allow]
  local d="$work/$1"
  mkdir -p "$d/crates/a/b/x/src" "$d/scripts"
  printf '%s\n' "$2" > "$d/crates/a/b/x/src/lib.rs"
  [ -n "${3:-}" ] && printf '%s\n' "$3" > "$d/scripts/os-cfg-allow.txt"
  echo "$d"
}
expect() { # code, dir, label
  local got=0
  "$check" "$2" >/dev/null 2>&1 || got=$?
  if [ "$got" != "$1" ]; then echo "selftest FAIL: $3 (exit $got, wanted $1)" >&2; exit 1; fi
}

expect 0 "$(fixture clean 'pub fn open() {}')" clean
expect 1 "$(fixture cfg-macro 'pub fn f() -> bool { cfg!(windows) }')" "cfg!(windows)"
expect 1 "$(fixture cfg-attr '#[cfg(unix)]
pub fn f() {}')" "#[cfg(unix)]"
expect 1 "$(fixture cfg-nested '#[cfg(all(test, not(target_os = "linux")))]
pub fn f() {}')" "nested target_os"
expect 1 "$(fixture cfg-attr-attr '#[cfg_attr(windows, allow(dead_code))]
pub fn f() {}')" "cfg_attr(windows)"
expect 1 "$(fixture std-os 'use std::os::unix::fs::PermissionsExt;')" "std::os::"
expect 0 "$(fixture feature-os-word '#[cfg(feature = "pty-unix")]
pub fn f() {}')" 'cfg(feature = "pty-unix"): an OS word in a string'
expect 1 "$(fixture target-os-string '#[cfg(target_os = "linux")]
pub fn f() {}')" 'cfg(target_os = "linux") still fails'
expect 1 "$(fixture split 'let p = std::env::split_paths(&v);')" split_paths
expect 0 "$(fixture feature '#[cfg(feature = "x")]
pub fn f() {}')" "a non-OS cfg"
# An allowlist entry names one crate; the fixture's crate is
# crates/a/b/x, and an allowed one must sit under an adapters/ ring.
adapter() { # name, content, allow: the same, under crates/adapters/driven/x
  local d="$work/$1"
  mkdir -p "$d/crates/adapters/driven/x/src" "$d/scripts"
  printf '%s\n' "$2" > "$d/crates/adapters/driven/x/src/lib.rs"
  printf '[package]\nname = "x"\n' > "$d/crates/adapters/driven/x/Cargo.toml"
  [ -n "${3:-}" ] && printf '%s\n' "$3" > "$d/scripts/os-cfg-allow.txt"
  echo "$d"
}
A=crates/adapters/driven/x
expect 0 "$(adapter allowed 'pub fn f() -> bool { cfg!(windows) }' "$A | the pty adapter")" "OS code in an allowed adapter crate"
expect 1 "$(adapter unlisted 'pub fn f() -> bool { cfg!(windows) }')" "OS code in an adapter crate nobody listed"
expect 1 "$(adapter stale 'pub fn f() {}' "$A | gone")" "stale: the listed crate holds no OS code"
expect 1 "$(adapter no-reason 'pub fn f() -> bool { cfg!(windows) }' "$A")" "an entry without a reason"
expect 1 "$(adapter no-reason2 'pub fn f() -> bool { cfg!(windows) }' "$A | ")" "an entry with an empty reason"
expect 1 "$(adapter glob 'pub fn f() -> bool { cfg!(windows) }' "crates/adapters/driven/* | all adapters")" "a pattern entry"
expect 1 "$(adapter parent 'pub fn f() -> bool { cfg!(windows) }' "crates/adapters/driven | the whole ring")" "a parent directory entry"
expect 1 "$(adapter file 'pub fn f() -> bool { cfg!(windows) }' "$A/src/lib.rs | one file")" "a file entry"
expect 1 "$(adapter dup 'pub fn f() -> bool { cfg!(windows) }' "$A | one
$A | two")" "a crate listed twice"
d=$(fixture not-adapter 'pub fn f() -> bool { cfg!(windows) }' 'crates/a/b/x | not an adapter')
printf '[package]\nname = "x"\n' > "$d/crates/a/b/x/Cargo.toml"
expect 1 "$d" "an allowed crate outside an adapters/ ring"

# A crate that holds OS code is not excused by its neighbour being listed.
d=$(adapter neighbour 'pub fn f() -> bool { cfg!(windows) }' "$A | the pty adapter")
mkdir -p "$d/crates/adapters/driven/y/src"
printf '[package]\nname = "y"\n' > "$d/crates/adapters/driven/y/Cargo.toml"
printf '#[cfg(unix)]\npub fn g() {}\n' > "$d/crates/adapters/driven/y/src/lib.rs"
expect 1 "$d" "an unlisted neighbour of a listed crate"
# A crate nested inside a listed one is its own crate.
d=$(adapter nested 'pub fn f() -> bool { cfg!(windows) }' "$A | the pty adapter")
mkdir -p "$d/$A/inner/src"
printf '[package]\nname = "inner"\n' > "$d/$A/inner/Cargo.toml"
printf '#[cfg(unix)]\npub fn g() {}\n' > "$d/$A/inner/src/lib.rs"
expect 1 "$d" "a crate nested in a listed crate"
# A test file is part of its crate, so an unlisted crate's test is flagged
# and a listed crate's is not.
d=$(adapter test-file 'pub fn f() {}')
printf '#[cfg(unix)]\n#[test]\nfn t() {}\n' > "$d/$A/src/lib.test.rs"
expect 1 "$d" "OS code in an unlisted crate's test file"
printf '%s\n' "$A | the pty adapter" > "$d/scripts/os-cfg-allow.txt"
expect 0 "$d" "OS code in a listed crate's test file"

# The three kinds, each in an unlisted crate and each allowed by its listing.
d=$(fixture target-dep 'pub fn f() {}')
printf '[package]\nname = "x"\n\n[target.'"'"'cfg(windows)'"'"'.dependencies]\nw = "1"\n' > "$d/crates/a/b/x/Cargo.toml"
expect 1 "$d" "target-specific dependency"
d=$(adapter target-dep-ok 'pub fn f() {}' "$A | the windows adapter")
printf '[package]\nname = "x"\n\n[target.'"'"'cfg(windows)'"'"'.dependencies]\nw = "1"\n' > "$d/$A/Cargo.toml"
expect 0 "$d" "target-specific dependency in a listed crate"
d=$(fixture deep-target-dep 'pub fn f() {}')
mkdir -p "$d/crates/a/b/x/y"
printf '[target.x.dependencies]\n' > "$d/crates/a/b/x/y/Cargo.toml"
expect 1 "$d" "target-specific dependency, deeper manifest"
echo "ok   lint-os selftest"
