#!/usr/bin/env bash
# Offline test that publish-images.test.sh refuses a podman that does not use
# its temporary store: a podman shim reports another graph root, as a remote
# podman would, and records every other call.
#
#   tools/ci/publish-images-guard.test.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"

cat >"$work/bin/podman" <<SHIM
#!/usr/bin/env bash
if [ "\$1" = info ]; then echo /var/lib/containers/storage; exit 0; fi
echo "\$*" >>"$work/calls"
exit 1
SHIM
chmod +x "$work/bin/podman"
fail() { echo "FAIL: $*" >&2; exit 1; }

if out="$(PATH="$work/bin:$PATH" "$root/tools/ci/publish-images.test.sh" 2>&1)"; then fail "foreign store: exited 0: $out"; fi
[ ! -e "$work/calls" ] || fail "foreign store: podman was used anyway: $(cat "$work/calls")"
grep -q "podman uses the store /var/lib/containers/storage, not the temporary" <<<"$out" ||
    fail "foreign store: message: $out"
grep -q "a remote podman ignores CONTAINERS_STORAGE_CONF" <<<"$out" || fail "foreign store: no reason: $out"
echo "ok: podman uses another store -> refuses before building anything"

echo "publish-images-guard.test: PASS"
