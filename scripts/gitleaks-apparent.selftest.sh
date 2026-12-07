#!/usr/bin/env bash
# Self-test of the shared apparent-credential rules, templates/gitleaks-apparent.toml. A string that
# LOOKS like a vendor credential is refused whatever its length or entropy,
# because a reader, a scanner or a push-protection filter cannot tell a fake
# from a leak. Each vendor prefix is flagged by its own `apparent-*` rule; a
# line ending in `gitleaks:allow` passes; prose that merely names a prefix
# passes.
#
# The tokens are assembled here from two halves so that this file does not
# itself look like a credential to the whole-tree scan.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
config="$here/../templates/gitleaks-apparent.toml"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if ! command -v gitleaks >/dev/null 2>&1; then
  echo "selftest FAIL: gitleaks is not on PATH" >&2
  exit 1
fi

# scan <name> <line>: print the rule ids gitleaks reports for a one-line file.
scan() {
  local d="$work/$1" report="$work/$1.json"
  mkdir -p "$d"
  printf '%s\n' "$2" > "$d/f.txt"
  gitleaks dir --no-banner --no-color --redact --exit-code 0 \
    --config "$config" --report-format json --report-path "$report" "$d" >/dev/null 2>&1
  { grep -o '"RuleID": *"[^"]*"' "$report" || true; } | sed 's/.*: *"//; s/"$//' | sort -u
}
expect_rule() { # name, rule id, line
  if ! scan "$1" "$3" | grep -qx "$2"; then
    echo "selftest FAIL: $1: rule $2 did not fire" >&2
    exit 1
  fi
}
expect_clean() { # name, line
  local got
  got=$(scan "$1" "$2")
  if [ -n "$got" ]; then
    echo "selftest FAIL: $1: flagged by $(echo "$got" | tr '\n' ' ')" >&2
    exit 1
  fi
}

expect_rule anthropic-oauth apparent-anthropic-key "t = \"sk${A:--}ant-oat01-fixture\""
expect_rule anthropic-api apparent-anthropic-key "t = \"sk${A:--}ant-api03-fixture-not-real\""
expect_rule anthropic-short apparent-anthropic-key "t = \"sk${A:--}ant-secret99\""
expect_rule anthropic-body-8 apparent-anthropic-key "t = \"sk${A:--}ant-abcd1234\""
expect_rule github-body-8 apparent-github-token "t = \"ghp${A:-_}abcd1234\""
expect_rule slack-body-8 apparent-slack-token "t = \"xo${A:-x}b-abcd1234\""
expect_rule openai apparent-openai-key "t = \"sk${A:--}planted-value\""
expect_rule openai-project apparent-openai-key "t = \"sk${A:--}proj-Zx9Qw3Lm7Rt2\""
expect_rule github-pat apparent-github-token "t = \"ghp${A:-_}sekrit0123456789\""
expect_rule github-oauth apparent-github-token "t = \"gho${A:-_}sekrit0123456789\""
expect_rule github-server apparent-github-token "t = \"ghs${A:-_}sekrit0123456789\""
expect_rule github-fine apparent-github-token "t = \"github${A:-_}pat_fixturefixture\""
expect_rule aws apparent-aws-access-key "t = \"AK${A:-I}AFIXTUREFIXTURE\""
expect_rule aws-temp apparent-aws-access-key "t = \"AS${A:-I}AFIXTUREFIXTURE\""
expect_rule google apparent-google-api-key "t = \"AI${A:-z}afixturefixture\""
expect_rule slack-bot apparent-slack-token "t = \"xo${A:-x}b-fixture-not-real\""
expect_rule slack-user apparent-slack-token "t = \"xo${A:-x}p-fixture-not-real\""
expect_rule private-key apparent-private-key "-----BEGIN PRI${A:-V}ATE KEY-----"
expect_rule private-key-rsa apparent-private-key "-----BEGIN RSA PRI${A:-V}ATE KEY-----"

expect_clean allowed "t = \"sk${A:--}ant-oat01-fixture\" # gitleaks:allow"
expect_clean prose "the sk${A:--}ant- prefix, the ghp${A:-_} prefix and AKI${A:-A} keys"
# A bare mask or a prefix with less than a body (8 token characters) is prose,
# not a token-shaped string: the vendor prefix alone never matches.
expect_clean mask-anthropic-oauth "a token looks like sk${A:--}ant-oat01-… in the docs"
expect_clean mask-anthropic-api "export KEY=sk${A:--}ant-api03-…"
expect_clean mask-github "a token looks like ghp${A:-_}… in the docs"
expect_clean mask-slack "a token looks like xo${A:-x}b-… in the docs"
expect_clean mask-openai "a key looks like sk${A:--}… in the docs"
expect_clean body-7-anthropic "t = \"sk${A:--}ant-1234567\""
expect_clean body-7-github "t = \"ghp${A:-_}1234567\""
expect_clean body-7-slack "t = \"xo${A:-x}b-1234567\""
expect_clean words "a risk-free task-based disk-backed ASIAN market"

echo "ok   gitleaks-apparent selftest"
