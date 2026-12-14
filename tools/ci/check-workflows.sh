#!/usr/bin/env bash
# Fails when a `run:` step in the given workflow files is not one line that
# starts with `just ` (D-43: CI calls only just recipes). A block scalar
# (`run: |` or `run: >`) never passes.
#
#   tools/ci/check-workflows.sh .github/workflows/ci.yml
set -euo pipefail

if [ $# -eq 0 ]; then
    echo "usage: $0 <workflow-file>..." >&2
    exit 2
fi

status=0
for file in "$@"; do
    if [ ! -f "$file" ]; then
        echo "check-workflows: $file: no such file" >&2
        status=1
        continue
    fi
    n=0
    while IFS= read -r line || [ -n "$line" ]; do
        n=$((n + 1))
        if [[ "$line" =~ ^[[:space:]]*(-[[:space:]]+)?run:[[:space:]]*(.*)$ ]]; then
            value="${BASH_REMATCH[2]}"
            if [[ ! "$value" =~ ^just[[:space:]]+[^[:space:]] ]]; then
                echo "check-workflows: $file:$n: run step must be a single line 'just <recipe>', got: ${value:-<empty>}" >&2
                status=1
            fi
        fi
    done <"$file"
done
exit "$status"
