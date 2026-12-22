#!/usr/bin/env bash
# Offline test of the image identity check of `stack.sh swap`: sources
# infra/dev/stack.sh and runs its assert_runs_release with a podman shim.
# FAKE_RUNNING_ID is the image ID both containers run; FAKE_OWN_ID is the ID of
# this change's localhost/pranata-*:local, or "none" when it is not in podman.
#
#   tools/ci/stack-swap.test.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"

cat >"$work/bin/podman" <<'SHIM'
#!/usr/bin/env bash
case "$1 $2 $3" in
    "inspect --format {{.ImageName}}") echo "localhost/${4/pranata-e2e-/pranata-}:${FAKE_NAME_TAG:-0.5.0}" ;;
    "inspect --format {{.Image}}") echo "$FAKE_RUNNING_ID" ;;
    "image inspect --format")
        if [ "$FAKE_OWN_ID" = none ]; then echo "Error: $5: image not known" >&2; exit 125; fi
        echo "$FAKE_OWN_ID"
        ;;
    *) echo "podman shim: unexpected $*" >&2; exit 2 ;;
esac
SHIM
chmod +x "$work/bin/podman"

run() {
    PATH="$work/bin:$PATH" PRANATA_IMAGE_TAG=local bash -c 'source "$1"; assert_runs_release 0.5.0' \
        stack-swap-test "$root/infra/dev/stack.sh" 2>&1
}
fail() { echo "FAIL: $*" >&2; exit 1; }

out="$(FAKE_RUNNING_ID=aaa FAKE_OWN_ID=bbb run)" || fail "release images: exited non-zero: $out"
[ -z "$out" ] || fail "release images: printed: $out"
echo "ok: the containers run the release's images -> passes"

if out="$(FAKE_RUNNING_ID=bbb FAKE_OWN_ID=bbb run)"; then fail "own image ID: exited 0: $out"; fi
grep -q "swap: pranata-e2e-api runs image bbb, which is this change's localhost/pranata-api:local, not release 0.5.0's" <<<"$out" ||
    fail "own image ID: message: $out"
echo "ok: a container runs this change's image -> fails, naming it"

if out="$(FAKE_RUNNING_ID=aaa FAKE_OWN_ID=none run)"; then fail "own image missing: exited 0: $out"; fi
grep -q "swap: this change's localhost/pranata-api:local is not in podman" <<<"$out" ||
    fail "own image missing: message: $out"
echo "ok: this change's image is missing -> fails instead of passing on an empty ID"

if out="$(FAKE_NAME_TAG=local FAKE_RUNNING_ID=aaa FAKE_OWN_ID=bbb run)"; then fail "wrong image name: exited 0: $out"; fi
grep -q "swap: pranata-e2e-api runs localhost/pranata-api:local, not localhost/pranata-api:0.5.0" <<<"$out" ||
    fail "wrong image name: message: $out"
echo "ok: a container runs another tag -> fails, naming it"

echo "stack-swap.test: PASS"
