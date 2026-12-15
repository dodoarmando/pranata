#!/usr/bin/env bash
# Fails unless both images run as 65532:65532, expose their port and carry the
# OCI labels: the version label equal to the release in
# .release-please-manifest.json, the revision label equal to the current commit,
# and the source label equal to PRANATA_IMAGE_SOURCE (the justfile sets it).
#
#   tools/ci/check-images.sh [tag]     (default: local)
set -euo pipefail

tag="${1:-local}"
revision="$(git rev-parse HEAD)"
version="$(jq -er '."."' "$(git rev-parse --show-toplevel)/.release-please-manifest.json")"
source="${PRANATA_IMAGE_SOURCE:?set PRANATA_IMAGE_SOURCE to the repository URL (just check-images sets it)}"
status=0

fail() {
    echo "check-images: $*" >&2
    status=1
}

check() {
    local name="$1" port="$2" image json value key
    image="localhost/pranata-$name:$tag"
    if ! json="$(podman image inspect "$image" 2>/dev/null)"; then
        fail "$image: no such image (run 'just images $tag')"
        return
    fi
    value="$(jq -r '.[0].Config.User // ""' <<<"$json")"
    [ "$value" = "65532:65532" ] || fail "$image: User is '$value', want 65532:65532"
    if [ "$(jq -r --arg p "$port/tcp" '.[0].Config.ExposedPorts // {} | has($p)' <<<"$json")" != "true" ]; then
        fail "$image: port $port is not exposed"
    fi
    for key in title version revision licenses source; do
        value="$(jq -r --arg k "org.opencontainers.image.$key" '.[0].Config.Labels[$k] // ""' <<<"$json")"
        if [ -z "$value" ]; then
            fail "$image: label org.opencontainers.image.$key is missing"
            continue
        fi
        case "$key" in
            source) [ "$value" = "$source" ] || fail "$image: source is '$value', want $source" ;;
            title) [ "$value" = "pranata-$name" ] || fail "$image: title is '$value', want pranata-$name" ;;
            version) [ "$value" = "$version" ] || fail "$image: version is '$value', want $version (.release-please-manifest.json)" ;;
            revision) [ "$value" = "$revision" ] || fail "$image: revision is '$value', want $revision" ;;
            licenses) [ "$value" = "AGPL-3.0-or-later" ] || fail "$image: licenses is '$value', want AGPL-3.0-or-later" ;;
        esac
    done
}

check api 8080
check web 3000
[ "$status" -eq 0 ] && echo "check-images: both images ok"
exit "$status"
