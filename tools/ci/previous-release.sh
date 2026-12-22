#!/usr/bin/env bash
# Prints the version of the previous release (N-1), without the `v`: the newest
# `vX.Y.Z` tag reachable from HEAD~1 whose api and web images are both on the
# registry. HEAD~1, so that on a release commit, which already carries its own
# tag, N-1 is still the release before it. Needs the tags in the clone (CI
# checks out with fetch-depth: 0).
#
# A tag whose images are missing is skipped, with the reason on stderr:
# release-please pushes the tag before the release workflow publishes its
# images, and a release whose CI failed is never published at all. Only a
# missing image (HTTP 404 on the manifest) skips a tag; any other registry
# answer is an error, so a network failure never silently picks an older
# release. 401 and 403 mean the package is private or does not exist.
#
#   tools/ci/previous-release.sh   ->   0.5.0
#
# Env: PRANATA_RELEASE_REGISTRY (default ghcr.io/dodoarmando), queried
# anonymously through the registry's token endpoint.
set -euo pipefail

registry="${PRANATA_RELEASE_REGISTRY:-ghcr.io/dodoarmando}"
host="${registry%%/*}"
namespace="${registry#*/}"
accept="application/vnd.oci.image.index.v1+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.docker.distribution.manifest.v2+json"

die() {
    echo "previous-release: $*" >&2
    exit 1
}

# The answer of a registry that refuses anonymous access to pranata-$1.
die_private() {
    die "$registry/pranata-$1 is private or missing; this lookup is anonymous, so the package must be public"
}

# Prints the HTTP status of the manifest of $registry/pranata-$1:$2. ghcr
# refuses the token request itself for a package that does not exist.
manifest_status() {
    local app="$1" version="$2" repo="$namespace/pranata-$1" body status token code
    body="$(mktemp)"
    status="$(curl -sS --retry 3 -o "$body" -w '%{http_code}' "https://$host/token?scope=repository:$repo:pull")" || {
        rm -f "$body"
        die "cannot get an anonymous pull token for $host/$repo"
    }
    token="$(jq -er .token "$body" 2>/dev/null)" || token=""
    rm -f "$body"
    case "$status" in
        200) [ -n "$token" ] || die "cannot get an anonymous pull token for $host/$repo: no token in the answer" ;;
        401 | 403) die_private "$app" ;;
        *) die "cannot get an anonymous pull token for $host/$repo: HTTP $status" ;;
    esac
    code="$(curl -sS --retry 3 -o /dev/null -w '%{http_code}' --head \
        -H "Authorization: Bearer $token" -H "Accept: $accept" \
        "https://$host/v2/$repo/manifests/$version")" ||
        die "cannot reach $host to look up $repo:$version"
    case "$code" in
        401 | 403) die_private "$app" ;;
    esac
    printf '%s' "$code"
}

# Succeeds when both images of $1 are published; returns 1 when one is
# missing, after saying which; dies on any other answer.
published() {
    local version="$1" app code
    for app in api web; do
        # manifest_status has said why when it fails.
        code="$(manifest_status "$app" "$version")" || exit 1
        case "$code" in
            200) ;;
            404)
                echo "previous-release: skipping v$version: $registry/pranata-$app:$version is not published" >&2
                return 1
                ;;
            *) die "looking up $registry/pranata-$app:$version returned HTTP $code" ;;
        esac
    done
}

cd "$(git rev-parse --show-toplevel)"

if ! git rev-parse --verify --quiet 'HEAD~1^{commit}' >/dev/null; then
    die "HEAD has no parent; a shallow clone? Fetch with fetch-depth: 0"
fi
mapfile -t tags < <(git tag --merged 'HEAD~1' --list 'v*' --sort=-version:refname |
    grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' || true)
[ "${#tags[@]}" -gt 0 ] ||
    die "no vX.Y.Z tag is reachable from HEAD~1; fetch the tags (fetch-depth: 0)"

for tag in "${tags[@]}"; do
    if published "${tag#v}"; then
        echo "${tag#v}"
        exit 0
    fi
done
die "none of the ${#tags[@]} vX.Y.Z tags reachable from HEAD~1 has both images on $registry"
