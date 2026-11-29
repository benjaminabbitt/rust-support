#!/usr/bin/env bash
# Self-test of gates/mutants-judge.sh on canned cherenkov event streams: the
# over-reach guard (a planned mutant outside the diff's added lines fails) and
# the judgement (kill rate by tier from decided verdicts; unsupported and
# unviable mutants outside the denominator but reported; an undecided plan, an
# errored mutant or an unfinished run fails).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
judge=$here/../gates/mutants-judge.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fail() { echo "FAIL mutants-judge.selftest: $*" >&2; exit 1; }

# A -U0 diff adding lines 10-12 and 40 of a/x.rs and line 5 of b/y.rs, and
# only deleting in c/z.rs.
cat > "$tmp/patch" <<'P'
diff --git a/crates/a/src/x.rs b/crates/a/src/x.rs
--- a/crates/a/src/x.rs
+++ b/crates/a/src/x.rs
@@ -9,0 +10,3 @@ fn f
+a
+b
+c
@@ -39 +40 @@ fn g
-old
+new
diff --git a/crates/b/src/y.rs b/crates/b/src/y.rs
--- a/crates/b/src/y.rs
+++ b/crates/b/src/y.rs
@@ -4,0 +5 @@
+one
diff --git a/crates/c/src/z.rs b/crates/c/src/z.rs
--- a/crates/c/src/z.rs
+++ b/crates/c/src/z.rs
@@ -7,2 +6,0 @@
-gone
-gone
P

planned() { # id file line end_line
  printf '{"event":"mutant.planned","id":"%s","file":"%s","line":%s,"end_line":%s,"function":"f"}\n' "$1" "$2" "$3" "$4"
}
decided() { # id file verdict [reason_code]
  printf '{"event":"mutant.decided","id":"%s","file":"%s","line":1,"column":1,"end_line":1,"end_column":2,"function":"f","description":"d %s","verdict":"%s","reason_code":"%s"}\n' \
    "$1" "$2" "$1" "$3" "${4:-}"
}
finished() { printf '{"event":"run.finished","status":"%s","exit":0,"counts":{}}\n' "${1:-complete}"; }

# --- guard ---------------------------------------------------------------
{ planned m1 crates/a/src/x.rs 8 10; planned m2 crates/a/src/x.rs 40 41
  planned m3 crates/b/src/y.rs 1 9; } > "$tmp/plan-ok"
"$judge" guard "$tmp/patch" "$tmp/plan-ok" > "$tmp/out" 2>&1 \
  || fail "a plan whose spans touch added lines failed the guard: $(cat "$tmp/out")"

{ planned m1 crates/a/src/x.rs 8 10; planned m4 crates/a/src/x.rs 20 25; } > "$tmp/plan-line"
rc=0; "$judge" guard "$tmp/patch" "$tmp/plan-line" > "$tmp/out" 2>&1 || rc=$?
[ "$rc" = 1 ] || fail "a mutant in an unchanged part of a changed file: exit $rc"
grep -q 'crates/a/src/x.rs:20-25' "$tmp/out" && ! grep -q 'x.rs:8-10' "$tmp/out" \
  || fail "the guard names exactly the over-reaching mutant: $(cat "$tmp/out")"

{ planned m5 crates/q/src/other.rs 1 2; } > "$tmp/plan-file"
rc=0; "$judge" guard "$tmp/patch" "$tmp/plan-file" > "$tmp/out" 2>&1 || rc=$?
[ "$rc" = 1 ] && grep -q 'crates/q/src/other.rs' "$tmp/out" || fail "a mutant in a file outside the diff: exit $rc: $(cat "$tmp/out")"

{ planned m6 crates/c/src/z.rs 1 20; } > "$tmp/plan-del"
rc=0; "$judge" guard "$tmp/patch" "$tmp/plan-del" > "$tmp/out" 2>&1 || rc=$?
[ "$rc" = 1 ] || fail "a diff that only deletes lines plans no mutant: exit $rc"

# --- judge ---------------------------------------------------------------
tiers='crates/a=90 crates/b=50'
run_judge() { "$judge" judge "$tiers" "$tmp/events" "$tmp/outdir" > "$tmp/out" 2>&1; }

# 9 of 10 killed in tier a (pass at 90), unsupported and unviable excluded.
{ for i in 1 2 3 4 5 6 7 8; do planned a$i crates/a/src/x.rs 1 2; decided a$i crates/a/src/x.rs killed; done
  planned a9 crates/a/src/x.rs 1 2; decided a9 crates/a/src/x.rs timeout
  planned a10 crates/a/src/x.rs 1 2; decided a10 crates/a/src/x.rs survived
  planned au crates/a/src/x.rs 1 2; decided au crates/a/src/x.rs unsupported inlined
  planned av crates/a/src/x.rs 1 2; decided av crates/a/src/x.rs unviable does-not-compile
  planned b1 crates/b/src/y.rs 1 2; decided b1 crates/b/src/y.rs killed
  finished; } > "$tmp/events"
run_judge || fail "9/10 against 90% should pass: $(cat "$tmp/out")"
grep -q '^pass  crates/a: 9/10 killed (90%), threshold 90%' "$tmp/out" || fail "tier a line: $(cat "$tmp/out")"
grep -q '1 unsupported, not counted' "$tmp/out" && grep -q '1 unviable, not counted' "$tmp/out" \
  || fail "unsupported and unviable are reported: $(cat "$tmp/out")"
grep -q '^pass  crates/b: 1/1 killed (100%)' "$tmp/out" || fail "tier b line: $(cat "$tmp/out")"
grep -q 'inlined' "$tmp/outdir/summary.txt" || fail "the summary names unsupported by reason: $(cat "$tmp/outdir/summary.txt")"
[ "$(grep -c . "$tmp/outdir/missed.txt")" = 1 ] || fail "missed.txt lists the one survivor"

# One more survivor: 9/11 is under 90.
{ cat "$tmp/events"; } | sed '$d' > "$tmp/events2"
{ planned a11 crates/a/src/x.rs 1 2; decided a11 crates/a/src/x.rs survived; finished; } >> "$tmp/events2"
mv "$tmp/events2" "$tmp/events"
rc=0; run_judge || rc=$?
[ "$rc" = 1 ] && grep -q '^FAIL  crates/a: 9/11 killed (81%), threshold 90%' "$tmp/out" || fail "below threshold: exit $rc: $(cat "$tmp/out")"

# A mutant no test calls, or whose site no test reaches, is unkilled: it
# counts against the rate.
{ planned n1 crates/b/src/y.rs 1 2; decided n1 crates/b/src/y.rs not-called
  planned n2 crates/b/src/y.rs 1 2; decided n2 crates/b/src/y.rs not-reached
  finished; } > "$tmp/events"
rc=0; run_judge || rc=$?
[ "$rc" = 1 ] && grep -q '^FAIL  crates/b: 0/2 killed (0%)' "$tmp/out" || fail "not-called and not-reached count as unkilled: exit $rc: $(cat "$tmp/out")"

# Nothing viable to judge passes, loudly.
{ planned u1 crates/b/src/y.rs 1 2; decided u1 crates/b/src/y.rs unsupported inlined; finished; } > "$tmp/events"
run_judge || fail "only unsupported mutants: $(cat "$tmp/out")"
grep -q '0 judged' "$tmp/out" || fail "a tier with nothing judged says so: $(cat "$tmp/out")"

# unevaluable and evaluator-raised mutants are no verdict on the tests: reported, not counted.
{ planned x1 crates/b/src/y.rs 1 2; decided x1 crates/b/src/y.rs killed
  planned x2 crates/b/src/y.rs 1 2; decided x2 crates/b/src/y.rs unevaluable
  planned x3 crates/b/src/y.rs 1 2; decided x3 crates/b/src/y.rs evaluator-raised
  finished; } > "$tmp/events"
run_judge || fail "unjudged mutants alone fail nothing: $(cat "$tmp/out")"
grep -q '^pass  crates/b: 1/1 killed (100%).*2 unjudged, not counted' "$tmp/out" || fail "unjudged are reported: $(cat "$tmp/out")"

# A planned mutant never decided.
{ planned p1 crates/b/src/y.rs 1 2; planned p2 crates/b/src/y.rs 1 2; decided p1 crates/b/src/y.rs killed; finished; } > "$tmp/events"
rc=0; run_judge || rc=$?
[ "$rc" = 2 ] && grep -q '1 of 2 planned mutants undecided' "$tmp/out" || fail "an undecided plan: exit $rc: $(cat "$tmp/out")"

# An errored mutant is no verdict on the tests.
{ planned e1 crates/b/src/y.rs 1 2; decided e1 crates/b/src/y.rs error other; finished; } > "$tmp/events"
rc=0; run_judge || rc=$?
[ "$rc" = 2 ] && grep -q '1 mutants errored' "$tmp/out" || fail "an errored mutant: exit $rc: $(cat "$tmp/out")"

# A run that did not finish, or never reported finishing.
{ planned f1 crates/b/src/y.rs 1 2; decided f1 crates/b/src/y.rs killed; finished failed; } > "$tmp/events"
rc=0; run_judge || rc=$?
[ "$rc" = 2 ] && grep -q 'did not finish' "$tmp/out" || fail "a failed run: exit $rc: $(cat "$tmp/out")"
{ planned f1 crates/b/src/y.rs 1 2; decided f1 crates/b/src/y.rs killed; } > "$tmp/events"
rc=0; run_judge || rc=$?
[ "$rc" = 2 ] && grep -q 'did not finish' "$tmp/out" || fail "a stream with no run.finished: exit $rc"

# A mutant under no tier.
{ planned t1 crates/z/src/w.rs 1 2; decided t1 crates/z/src/w.rs killed; finished; } > "$tmp/events"
rc=0; run_judge || rc=$?
[ "$rc" = 2 ] && grep -q 'no threshold in mutation_thresholds.*crates/z/src/w.rs' "$tmp/out" || fail "an untiered file: exit $rc: $(cat "$tmp/out")"

echo "ok   mutants-judge selftest"
