#!/usr/bin/env bash
# Prints the version of the previous release (N-1), without the `v`: the newest
# `vX.Y.Z` tag reachable from HEAD~1. HEAD~1, so that on a release commit, which
# already carries its own tag, N-1 is still the release before it. Needs the
# tags in the clone (CI checks out with fetch-depth: 0).
#
#   tools/ci/previous-release.sh   ->   0.5.0
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

if ! git rev-parse --verify --quiet 'HEAD~1^{commit}' >/dev/null; then
    echo "previous-release: HEAD has no parent; a shallow clone? Fetch with fetch-depth: 0" >&2
    exit 1
fi
if ! tag="$(git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' HEAD~1 2>/dev/null)"; then
    echo "previous-release: no vX.Y.Z tag is reachable from HEAD~1; fetch the tags (fetch-depth: 0)" >&2
    exit 1
fi
echo "${tag#v}"
