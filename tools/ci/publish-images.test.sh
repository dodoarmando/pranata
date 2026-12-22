#!/usr/bin/env bash
# Offline test of publish-images.sh in dry-run mode: a gh shim answers
# `run list`, `run watch` and `run download`; the images are tiny stand-ins
# labelled with a fake revision, built and loaded in an isolated podman store
# so the developer's own images are never touched.
#
#   tools/ci/publish-images.test.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
sha="0123456789abcdef0123456789abcdef01234567"

mkdir -p "$work/bin" "$work/store" "$work/tmp"
cat >"$work/storage.conf" <<CONF
[storage]
driver = "vfs"
graphroot = "$work/store/root"
runroot = "$work/store/run"
CONF
export CONTAINERS_STORAGE_CONF="$work/storage.conf"

# A remote podman ignores CONTAINERS_STORAGE_CONF: this test would then build
# into, and remove images from, the developer's own store.
graph_root="$(podman info --format '{{.Store.GraphRoot}}')"
if [ "$graph_root" != "$work/store/root" ]; then
    echo "publish-images.test: podman uses the store $graph_root, not the temporary $work/store/root; a remote podman ignores CONTAINERS_STORAGE_CONF, so this test would build and remove images in that store. Run it with a local podman." >&2
    exit 1
fi

# Stand-in images carrying the revision and version labels.
printf 'FROM scratch\n' >"$work/Containerfile"
for app in api web; do
    podman build -q --label "org.opencontainers.image.revision=$sha" --label "org.opencontainers.image.version=0.0.0-dryrun" \
        -f "$work/Containerfile" -t "localhost/pranata-$app:local" "$work" >/dev/null
done
podman save --multi-image-archive localhost/pranata-api:local localhost/pranata-web:local | gzip -1 >"$work/images.tar.gz"
podman rmi -f localhost/pranata-api:local localhost/pranata-web:local >/dev/null

cat >"$work/bin/gh" <<SHIM
#!/usr/bin/env bash
case "\$1 \$2" in
    "run list") echo 4242 ;;
    "run watch") exit \${FAKE_WATCH_STATUS:-0} ;;
    "run download")
        while [ \$# -gt 0 ]; do [ "\$1" = "-D" ] && dir="\$2"; shift; done
        cp "$work/images.tar.gz" "\$dir/images.tar.gz" ;;
    *) exit 1 ;;
esac
SHIM
chmod +x "$work/bin/gh"

run() { PATH="$work/bin:$PATH" TMPDIR="$work/tmp" GH_TOKEN=x GITHUB_SHA="$1" "${@:2}" "$root/tools/ci/publish-images.sh" "${VERSION:-0.0.0-dryrun}"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

out="$(PRANATA_PUBLISH_DRY_RUN=1 run "$sha" env 2>&1)" || fail "dry run exited non-zero: $out"
echo "$out"
grep -q "pranata-api:0.0.0-dryrun" <<<"$out" || fail "push plan is missing"
[ -z "$(ls -A "$work/tmp")" ] || fail "temp dir was not removed"

if out="$(PRANATA_PUBLISH_DRY_RUN=1 run 0000 env 2>&1)"; then fail "a wrong revision was accepted"; fi
grep -q "not built from 0000" <<<"$out" || fail "wrong revision message: $out"

if out="$(VERSION=0.0.1 PRANATA_PUBLISH_DRY_RUN=1 run "$sha" env 2>&1)"; then fail "a wrong version label was accepted"; fi
grep -q "pranata-api version label is '0.0.0-dryrun', want 0.0.1" <<<"$out" || fail "wrong version label message: $out"
grep -q "are not labelled 0.0.1; nothing published" <<<"$out" || fail "wrong version message: $out"

if out="$(GHCR_USER=u GHCR_TOKEN=t run "$sha" env 2>&1)"; then fail "a non X.Y.Z version was accepted"; fi
grep -q "is not X.Y.Z" <<<"$out" || fail "version message: $out"

if out="$(FAKE_WATCH_STATUS=1 PRANATA_PUBLISH_DRY_RUN=1 run "$sha" env 2>&1)"; then fail "a failed CI run was accepted"; fi
grep -q "CI did not pass for $sha; nothing published" <<<"$out" || fail "CI message: $out"
echo "publish-images.test: PASS"
