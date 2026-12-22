#!/usr/bin/env bash
# Offline test of check-workflows.sh with one small workflow per case.
#
#   tools/ci/check-workflows.test.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
file="$work/ci.yml"

fail() { echo "FAIL: $*" >&2; exit 1; }
# Each argument is one line of the file.
accepts() {
    local out
    printf '%s\n' "$@" >"$file"
    out="$("$root/tools/ci/check-workflows.sh" "$file" 2>&1)" || fail "rejected '$*': $out"
}
rejects() {
    local want="$1" out
    shift
    printf '%s\n' "$@" >"$file"
    if out="$("$root/tools/ci/check-workflows.sh" "$file" 2>&1)"; then fail "accepted '$*'"; fi
    grep -q "$want" <<<"$out" || fail "'$*': message: $out"
}
one_line="must be a single line 'just <recipe>'"
chains="chains or substitutes shell commands"

accepts '      - run: just lint'
accepts '        run: "just images v1"'
accepts "      - run: 'just lint'"
rejects "$one_line" '      - run: make lint'
rejects "$one_line" '      - run: |' '          just lint'
rejects "continues on a second line" '      - run: just lint' '          --fast'
rejects "flow form" '      - {run: just lint}'
for command in 'just a; b' 'just a && b' 'just a | b' 'just a > b' 'just a < b' 'just a `b`' 'just a $(b)'; do
    rejects "$chains" "      - run: $command"
done
echo "ok: one-line just recipes pass; other commands, blocks, flow form and chaining fail"

accepts '      # - run: a; b | c' '      - run: just lint'
accepts '      - run: just lint # a; b & c | d <e> `f` $(g)'
accepts "      - run: just lint	# after a tab; fine"
accepts '      - run: "just lint" # a; b'
accepts "      - run: 'just lint' # a; b"
accepts '      - run: just images "v1" # a; b'
echo "ok: metacharacters in a comment pass"

rejects "$chains" '      - run: just a; b # comment'
rejects "$chains" '      - run: just x#y;z'
rejects "$chains" '      - run: just a "b # c"; d'
rejects "$chains" "      - run: just a 'b # c'; d"
rejects "$chains" '      - run: "just a # b; c"'
rejects "$chains" '      - run: "just a \" # b; c"'
rejects "$one_line" '      - run: # just lint'
rejects "$one_line" '      - run: just # lint'
echo "ok: a # inside quotes or a word starts no comment; what precedes a comment is still checked"

# U+2003 is a space to a UTF-8 locale, but not to YAML or the shell.
em_space=$'\xe2\x80\x83'
LC_ALL=C.UTF-8 rejects "$chains" "      - run: just x${em_space}#;id"
echo "ok: a # after a Unicode space starts no comment"

echo "check-workflows.test: PASS"
