#!/usr/bin/env bash
# Publishes the images CI built and tested for a commit; never rebuilds them
# (D-46). Used by the release workflow through `just publish-images <version>`.
#
#   GH_TOKEN=... GITHUB_SHA=... GHCR_USER=... GHCR_TOKEN=... \
#     tools/ci/publish-images.sh <version>
#
# Steps: find the ci.yml push run of GITHUB_SHA, wait for it to pass, download
# its `images` artifact, load it, check both images carry GITHUB_SHA as their
# revision label and <version> as their version label, then tag and push them
# as <version> and latest.
#
# PRANATA_PUBLISH_DRY_RUN=1 stops after the label checks and prints the push
# plan; it needs no GHCR_USER or GHCR_TOKEN and never logs in. The secret
# GHCR_TOKEN is read from the environment and goes to podman on stdin only.
set -euo pipefail

REGISTRY="${PRANATA_REGISTRY:-ghcr.io/dodoarmando}"
APPS=(api web)

die() {
    echo "publish-images: $*" >&2
    exit 1
}

# Prints the id of the ci.yml push run of $1, retrying for up to 2 minutes.
find_run() {
    local sha="$1" id attempt
    for attempt in $(seq 1 24); do
        id="$(gh run list --workflow ci.yml --branch main --commit "$sha" --event push \
            --json databaseId,status,conclusion --jq '.[0].databaseId // empty')"
        if [ -n "$id" ]; then
            echo "$id"
            return 0
        fi
        echo "publish-images: no ci.yml push run for $sha yet (attempt $attempt/24)" >&2
        sleep 5
    done
    return 1
}

# Prints label org.opencontainers.image.$2 of localhost/pranata-$1:local.
label() {
    podman image inspect "localhost/pranata-$1:local" \
        --format "{{ index .Config.Labels \"org.opencontainers.image.$2\" }}" 2>/dev/null ||
        echo "<no such image>"
}

# Fails unless localhost/pranata-<app>:local carries revision label $1, for
# every app. Testable without the network against locally built images.
check_revision() {
    local sha="$1" app value status=0
    for app in "${APPS[@]}"; do
        value="$(label "$app" revision)"
        if [ "$value" != "$sha" ]; then
            echo "publish-images: pranata-$app revision label is '$value', want $sha" >&2
            status=1
        fi
    done
    return "$status"
}

# Fails unless localhost/pranata-<app>:local carries version label $1, for
# every app: the images were built from a commit whose manifest names the
# version they are published as (the release commit).
check_version() {
    local version="$1" app value status=0
    for app in "${APPS[@]}"; do
        value="$(label "$app" version)"
        if [ "$value" != "$version" ]; then
            echo "publish-images: pranata-$app version label is '$value', want $version" >&2
            status=1
        fi
    done
    return "$status"
}

main() {
    local version="${1:-}"
    [ -n "$version" ] || die "usage: $0 <version>"
    [ -n "${GITHUB_SHA:-}" ] || die "GITHUB_SHA is not set"
    [ -n "${GH_TOKEN:-}" ] || gh auth status >/dev/null 2>&1 || die "GH_TOKEN is not set"
    local dry="${PRANATA_PUBLISH_DRY_RUN:-}"
    if [ "$dry" != "1" ]; then
        # Never push `latest` for a pre-release or a dry-run version.
        [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "version '$version' is not X.Y.Z; nothing published"
        [ -n "${GHCR_USER:-}" ] || die "GHCR_USER is not set"
        [ -n "${GHCR_TOKEN:-}" ] || die "GHCR_TOKEN is not set"
    fi

    local run
    run="$(find_run "$GITHUB_SHA")" || die "no ci.yml push run found for $GITHUB_SHA after 2 minutes; nothing published"
    echo "publish-images: waiting for ci.yml run $run"
    gh run watch "$run" --exit-status >/dev/null ||
        die "CI did not pass for $GITHUB_SHA; nothing published"

    local dir
    dir="$(mktemp -d)"
    # Expanded now: the trap runs after main returns, when dir is out of scope.
    trap "rm -rf '$dir'" EXIT
    gh run download "$run" -n images -D "$dir" ||
        die "cannot download the images artifact of run $run (expired?); nothing published"
    podman load --quiet --input "$dir/images.tar.gz" >/dev/null
    check_revision "$GITHUB_SHA" ||
        die "the images of run $run were not built from $GITHUB_SHA; nothing published"
    check_version "$version" ||
        die "the images of run $run are not labelled $version; nothing published"

    local app tag
    if [ "$dry" = "1" ]; then
        echo "publish-images: dry run, would push (revision $GITHUB_SHA):"
        for app in "${APPS[@]}"; do
            for tag in "$version" latest; do
                echo "  localhost/pranata-$app:local -> $REGISTRY/pranata-$app:$tag"
            done
        done
        return 0
    fi

    printf '%s' "$GHCR_TOKEN" | podman login ghcr.io --username "$GHCR_USER" --password-stdin
    for app in "${APPS[@]}"; do
        for tag in "$version" latest; do
            podman tag "localhost/pranata-$app:local" "$REGISTRY/pranata-$app:$tag"
            podman push "$REGISTRY/pranata-$app:$tag"
        done
    done
}

# Run only when executed, so tests can source the file and call its functions.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
    main "$@"
fi
