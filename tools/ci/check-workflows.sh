#!/usr/bin/env bash
# Fails when a `run:` step in the given workflow or composite action files is
# not exactly one line `just <recipe> [args]` (D-43: CI calls only just
# recipes). Rejected: a block scalar (`run: |`, `run: >`), a continuation line,
# the flow form (`- {run: ...}`), and any shell chaining or substitution
# (`;`, `&`, `|`, a backtick, `$(`, `<`, `>`). A trailing comment is not part
# of the command: as in YAML, a `#` starts one only after whitespace and outside
# quotes.
#
#   tools/ci/check-workflows.sh .github/workflows/ci.yml .github/actions/*/action.yml
#
# Exemptions: a step that must run before `just` exists may be listed in
# ALLOWED below as "<file>:<run value>", each with a comment saying why. There
# are none today: just and Bun are installed by `uses:` steps, and every `run:`
# after them is a recipe. Never add a blanket skip.
set -euo pipefail

ALLOWED=()

if [ $# -eq 0 ]; then
    echo "usage: $0 <file>..." >&2
    exit 2
fi

allowed() {
    local entry
    for entry in "${ALLOWED[@]}"; do
        [ "$entry" = "$1" ] && return 0
    done
    return 1
}

# Prints $1 without its trailing comment. A quote anywhere keeps what it
# encloses, which can only leave more text to check.
without_comment() {
    local text="$1" quote="" previous=" " c i
    # Space and tab only, as in YAML; [[:space:]] also matches Unicode spaces.
    local blank=$' \t'
    for ((i = 0; i < ${#text}; i++)); do
        c="${text:i:1}"
        if [ -n "$quote" ]; then
            if [ "$quote" = '"' ] && [ "$c" = '\' ]; then
                i=$((i + 1))
            elif [ "$c" = "$quote" ]; then
                quote=""
            fi
        elif [[ "$c" == [\"\'] ]]; then
            quote="$c"
        elif [ "$c" = "#" ] && [[ "$previous" == [$blank] ]]; then
            text="${text:0:i}"
            break
        fi
        previous="$c"
    done
    printf '%s' "${text%"${text##*[!$blank]}"}"
}

status=0
for file in "$@"; do
    if [ ! -f "$file" ]; then
        echo "check-workflows: $file: no such file" >&2
        status=1
        continue
    fi
    n=0
    run_indent=-1
    while IFS= read -r line || [ -n "$line" ]; do
        n=$((n + 1))
        stripped="${line#"${line%%[![:space:]]*}"}"
        indent=$(( ${#line} - ${#stripped} ))
        # A deeper, non-blank line right after a run: line continues its scalar.
        if [ "$run_indent" -ge 0 ] && [ -n "$stripped" ] && [ "$indent" -gt "$run_indent" ]; then
            echo "check-workflows: $file:$n: run step continues on a second line; it must be one 'just <recipe>' line" >&2
            status=1
        fi
        [ -n "$stripped" ] && run_indent=-1
        if [[ "$stripped" =~ ^(-[[:space:]]+)?\{(.*[,[:space:]])?run[[:space:]]*: ]]; then
            echo "check-workflows: $file:$n: run in flow form is not allowed; write 'run: just <recipe>'" >&2
            status=1
        elif [[ "$stripped" =~ ^(-[[:space:]]+)?run:[[:space:]]*(.*)$ ]]; then
            value="${BASH_REMATCH[2]}"
            # The run key's own column, to detect a continuation below it.
            run_indent=$(( indent + ${#BASH_REMATCH[1]} ))
            command="$(without_comment "$value")"
            plain="${command#[\"\']}"
            plain="${plain%[\"\']}"
            if allowed "$file:$command"; then
                continue
            fi
            if [[ ! "$plain" =~ ^just[[:space:]]+[^[:space:]] ]]; then
                echo "check-workflows: $file:$n: run step must be a single line 'just <recipe>', got: ${value:-<empty>}" >&2
                status=1
            elif [[ "$plain" =~ [\;\&\|\`\<\>] || "$plain" == *'$('* ]]; then
                echo "check-workflows: $file:$n: run step chains or substitutes shell commands, got: $value" >&2
                status=1
            fi
        fi
    done <"$file"
done
exit "$status"
