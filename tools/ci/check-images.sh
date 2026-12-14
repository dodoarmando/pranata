#!/usr/bin/env bash
# Fails unless both images run as 65532:65532, expose their port and carry the
# OCI labels, with the revision label equal to the current commit.
#
#   tools/ci/check-images.sh [tag]     (default: local)
set -euo pipefail

tag="${1:-local}"
revision="$(git rev-parse HEAD)"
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
            # source is only set when PRANATA_IMAGE_SOURCE is, as in the release build.
            if [ "$key" = source ] && [ -z "${PRANATA_IMAGE_SOURCE:-}" ]; then continue; fi
            fail "$image: label org.opencontainers.image.$key is missing"
            continue
        fi
        case "$key" in
            source) [ "$value" = "$PRANATA_IMAGE_SOURCE" ] || fail "$image: source is '$value', want $PRANATA_IMAGE_SOURCE" ;;
            title) [ "$value" = "pranata-$name" ] || fail "$image: title is '$value', want pranata-$name" ;;
            version) [ "$value" = "$tag" ] || fail "$image: version is '$value', want $tag" ;;
            revision) [ "$value" = "$revision" ] || fail "$image: revision is '$value', want $revision" ;;
            licenses) [ "$value" = "AGPL-3.0-or-later" ] || fail "$image: licenses is '$value', want AGPL-3.0-or-later" ;;
        esac
    done
}

check api 8080
check web 3000
[ "$status" -eq 0 ] && echo "check-images: both images ok"
exit "$status"
