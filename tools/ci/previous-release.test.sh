#!/usr/bin/env bash
# Offline test of previous-release.sh: a scratch repository with release tags,
# and a curl shim that plays the registry. FAKE_PUBLISHED lists the published
# images as "<app>:<version>"; FAKE_STATUS, when set, answers every manifest
# lookup with that HTTP status instead.
#
#   tools/ci/previous-release.test.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/repo"

cat >"$work/bin/curl" <<'SHIM'
#!/usr/bin/env bash
url="${*: -1}"
case "$url" in
    */token\?*) echo '{"token":"t"}' ;;
    */manifests/*)
        if [ -n "${FAKE_STATUS:-}" ]; then printf '%s' "$FAKE_STATUS"; exit 0; fi
        version="${url##*/}"
        app="${url%/manifests/*}"
        app="${app##*/pranata-}"
        case " ${FAKE_PUBLISHED:-} " in
            *" $app:$version "*) printf 200 ;;
            *) printf 404 ;;
        esac
        ;;
    *) echo "curl shim: unexpected $url" >&2; exit 2 ;;
esac
SHIM
chmod +x "$work/bin/curl"

git -C "$work/repo" init -q
commit() { git -C "$work/repo" -c user.name=t -c user.email=t@t commit -q --allow-empty -m "$1"; }
tag() { git -C "$work/repo" tag "$1"; }
commit one
tag v0.1.0
commit two
tag v0.2.0
commit three
tag v0.3.0
commit four
tag v0.3.1-rc.1
commit five
# A release commit: its own tag is never N-1.
tag v0.4.0

run() { (cd "$work/repo" && PATH="$work/bin:$PATH" "$root/tools/ci/previous-release.sh"); }
fail() { echo "FAIL: $*" >&2; exit 1; }
all="api:0.1.0 web:0.1.0 api:0.2.0 web:0.2.0 api:0.3.0 web:0.3.0 api:0.3.1-rc.1 web:0.3.1-rc.1 api:0.4.0 web:0.4.0"

out="$(FAKE_PUBLISHED="$all" run 2>"$work/err")" || fail "all published: exited non-zero: $(cat "$work/err")"
[ "$out" = "0.3.0" ] || fail "all published: got '$out', want 0.3.0"
echo "ok: the newest published tag before HEAD, not HEAD's own or a pre-release"

out="$(FAKE_PUBLISHED="api:0.1.0 web:0.1.0 api:0.2.0 web:0.2.0 api:0.3.0" run 2>"$work/err")" ||
    fail "newest unpublished: exited non-zero: $(cat "$work/err")"
[ "$out" = "0.2.0" ] || fail "newest unpublished: got '$out', want 0.2.0"
grep -q "skipping v0.3.0: ghcr.io/dodoarmando/pranata-web:0.3.0 is not published" "$work/err" ||
    fail "newest unpublished: no skip message: $(cat "$work/err")"
echo "ok: newest tag unpublished -> falls back to the previous one, and says why"

if out="$(FAKE_PUBLISHED="" run 2>"$work/err")"; then fail "nothing published: exited 0 with '$out'"; fi
[ -z "$out" ] || fail "nothing published: printed '$out'"
grep -q "none of the 3 vX.Y.Z tags reachable from HEAD~1 has both images" "$work/err" ||
    fail "nothing published: message: $(cat "$work/err")"
[ "$(grep -c "skipping" "$work/err")" -eq 3 ] || fail "nothing published: want 3 skip lines: $(cat "$work/err")"
echo "ok: no published release -> fails, naming every skipped tag"

if out="$(FAKE_STATUS=500 FAKE_PUBLISHED="$all" run 2>"$work/err")"; then fail "registry error: exited 0 with '$out'"; fi
[ -z "$out" ] || fail "registry error: printed '$out'"
grep -q "pranata-api:0.3.0 returned HTTP 500" "$work/err" || fail "registry error: message: $(cat "$work/err")"
echo "ok: a registry error fails instead of falling back"

git -C "$work/repo" tag -d v0.1.0 v0.2.0 v0.3.0 v0.3.1-rc.1 >/dev/null
if out="$(FAKE_PUBLISHED="$all" run 2>"$work/err")"; then fail "no tags: exited 0 with '$out'"; fi
grep -q "no vX.Y.Z tag is reachable from HEAD~1" "$work/err" || fail "no tags: message: $(cat "$work/err")"
echo "ok: no reachable tag -> fails"

echo "previous-release.test: PASS"
