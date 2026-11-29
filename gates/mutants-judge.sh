#!/usr/bin/env bash
# The data half of the mutation gate (`_mutants-judge` in gates.just), kept
# apart so a self-test can feed it cherenkov event streams
# (scripts/mutants-judge.selftest.sh).
#
#   mutants-judge.sh guard PATCH PLAN
#       PATCH is a `git diff -U0` and PLAN a `cherenkov plan --format json`
#       stream. Exit 1, naming each planned mutant whose file is not in the
#       diff or whose span touches none of the diff's added lines: the planner
#       judging code the commit did not change. Exit 0 when none.
#
#   mutants-judge.sh judge TIERS EVENTS OUTDIR
#       TIERS is `mutation_thresholds`; EVENTS a `cherenkov run --format json`
#       stream. Prints the kill rate by tier and exits 0 when every tier meets
#       its threshold, 1 when one does not, 2 when no verdict can be given
#       (the run did not finish, a planned mutant was never decided, a mutant
#       errored, a file is under no tier). Writes OUTDIR/missed.txt,
#       timeout.txt and summary.txt.
#
# Killed = killed or timeout (a mutant the tests could not finish under
# changed behaviour). Unkilled = survived, not-called (no test calls its
# function) or not-reached (no test reaches its site). Unviable and
# unsupported mutants are outside the rate and always reported: an unsupported
# mutant is one cherenkov cannot run, which says nothing about the tests.
set -euo pipefail

added_ranges() { # a -U0 diff: "<file> <first> <last>" for each hunk that adds lines
  awk '/^\+\+\+ / { f = $2; sub(/^b\//, "", f); next }
       /^@@ / { match($0, /\+[0-9]+(,[0-9]+)?/); s = substr($0, RSTART + 1, RLENGTH - 1)
                n = split(s, p, ","); c = (n > 1) ? p[2] : 1
                if (c > 0) printf "%s\t%d\t%d\n", f, p[1], p[1] + c - 1 }' "$1"
}

guard() {
  local patch=$1 plan=$2 over
  over=$(jq -rs --rawfile ranges <(added_ranges "$patch") '
    ($ranges | split("\n") | map(select(length > 0) | split("\t")
      | {file: .[0], first: (.[1] | tonumber), last: (.[2] | tonumber)})) as $added
    | .[] | select(.event == "mutant.planned") | . as $m
    | select([$added[] | select(.file == $m.file and .first <= $m.end_line and .last >= $m.line)] | length == 0)
    | "\(.file):\(.line)-\(.end_line) \(.function) [\(.id)]"' "$plan")
  if [ -n "$over" ]; then
    echo "$over"
    return 1
  fi
}

# Lines of `jq` input for the mutants of a verdict, as `file:line:col: description in function`.
names() { # verdict... ; reads the decided events on stdin
  jq -rs --argjson want "$(printf '%s\n' "$@" | jq -R . | jq -s .)" '
    .[] | select(.event == "mutant.decided" and (.verdict as $v | $want | index($v)))
    | "\(.file):\(.line):\(.column): \(.description) in \(.function)"'
}

judge() {
  local tiers=$1 events=$2 out=$3 finished planned decided errored untiered tiered
  mkdir -p "$out"
  : > "$out/summary.txt"
  finished=$(jq -rs '[.[] | select(.event == "run.finished" and .status == "complete")] | length' "$events")
  if [ "$finished" -ne 1 ]; then
    echo "the run did not finish (no complete run.finished event)"
    return 2
  fi
  planned=$(jq -rs '[.[] | select(.event == "mutant.planned") | .id] | unique | length' "$events")
  decided=$(jq -rs '[.[] | select(.event == "mutant.planned") | .id] as $p
    | [.[] | select(.event == "mutant.decided") | .id] as $d | [$p[] | select(. as $i | $d | index($i) | not)] | unique | length' "$events")
  if [ "$decided" -gt 0 ]; then
    echo "$decided of $planned planned mutants undecided; nothing is judged until every one is"
    return 2
  fi
  errored=$(jq -rs '[.[] | select(.event == "mutant.decided" and .verdict == "error")] | length' "$events")
  if [ "$errored" -gt 0 ]; then
    echo "$errored mutants errored (no verdict on the tests); nothing is judged until none does"
    return 2
  fi
  names survived not-called not-reached < "$events" > "$out/missed.txt"
  names timeout < "$events" > "$out/timeout.txt"

  tiered=$(jq -cs --arg tiers "$tiers" '
    ($tiers | split(" ") | map(select(length > 0) | split("=") | {prefix: .[0], min: (.[1] | tonumber)})) as $t
    | [.[] | select(.event == "mutant.decided") | . as $m
       | . + {tier: ([$t[] | select(. as $x | $m.file | startswith($x.prefix + "/"))] | max_by(.prefix | length))}]' "$events")
  untiered=$(jq -r '[.[] | select(.tier == null) | .file] | unique | join(" ")' <<< "$tiered")
  if [ -n "$untiered" ]; then
    echo "no threshold in mutation_thresholds (justfile) for: $untiered"
    return 2
  fi

  jq -r '
    group_by(.tier.prefix)[] | .[0].tier as $tier
    | (map(select(.verdict == "killed" or .verdict == "timeout")) | length) as $killed
    | (map(select(.verdict == "survived" or .verdict == "not-called" or .verdict == "not-reached")) | length) as $missed
    | ($killed + $missed) as $viable
    | (map(select(.verdict == "unsupported")) | length) as $unsupported
    | (map(select(.verdict == "unviable")) | length) as $unviable
    | (map(select(.verdict == "unevaluable" or .verdict == "evaluator-raised")) | length) as $unjudged
    | (map(select(.verdict == "timeout")) | length) as $timeout
    | (if $viable == 0 then true else $killed * 100 >= $tier.min * $viable end) as $ok
    | (if $viable == 0 then "0 judged, threshold \($tier.min)%"
       else "\($killed)/\($viable) killed (\($killed * 100 / $viable | floor)%), threshold \($tier.min)%" end) as $rate
    | "\(if $ok then "pass" else "FAIL" end)  \($tier.prefix): \($rate)"
      + (if $unsupported > 0 then "; \($unsupported) unsupported, not counted" else "" end)
      + (if $unviable > 0 then "; \($unviable) unviable, not counted" else "" end)
      + (if $unjudged > 0 then "; \($unjudged) unjudged, not counted" else "" end)
      + (if $timeout > 0 then "; \($timeout) timed out, counted killed" else "" end)' <<< "$tiered" | tee "$out/report.txt"

  jq -rs '[.[] | select(.event == "mutant.decided" and .verdict == "unsupported")]
    | if length == 0 then empty else
      "\(length) mutants unsupported by cherenkov, outside the kill rate: "
      + (group_by(.reason_code) | map("\(.[0].reason_code) \(length)") | join(", "))
      end' "$events" > "$out/summary.txt"
  ! grep -q '^FAIL' "$out/report.txt" || return 1
}

case "${1:-}" in
  guard) guard "${2:?patch}" "${3:?plan}" ;;
  judge) judge "${2:?tiers}" "${3:?events}" "${4:?outdir}" ;;
  *) echo "usage: mutants-judge.sh guard PATCH PLAN | judge TIERS EVENTS OUTDIR" >&2; exit 64 ;;
esac
