#!/usr/bin/env bash
# Offline test of previous-release.sh: a scratch repository with release tags,
# and a curl shim that plays the registry. FAKE_PUBLISHED lists the published
# images as "<app>:<version>"; FAKE_STATUS, when set, answers every manifest
# lookup with that HTTP status instead, and FAKE_TOKEN_STATUS every token
# request (FAKE_TOKEN_BODY replaces the body of a 200).
#
#   tools/ci/previous-release.test.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/repo"

cat >"$work/bin/curl" <<'SHIM'
#!/usr/bin/env bash
# As curl does: -o takes the body, -w prints the status, -f turns a 4xx or 5xx into exit 22.
url="${*: -1}"
out=/dev/stdout write="" fail=""
while [ $# -gt 0 ]; do
    case "$1" in
        -o) out="$2"; shift ;;
        -w) write=1; shift ;;
        -f*) fail=1 ;;
    esac
    shift
done
case "$url" in
    */token\?*)
        status="${FAKE_TOKEN_STATUS:-200}"
        if [ -n "$fail" ] && [ "$status" -ge 400 ]; then exit 22; fi
        if [ "$status" = 200 ]; then
            echo "${FAKE_TOKEN_BODY:-{\"token\":\"t\"\}}" >"$out"
        else
            echo '{"errors":[{"code":"DENIED"}]}' >"$out"
        fi
        ;;
    */manifests/*)
        version="${url##*/}"
        app="${url%/manifests/*}"
        app="${app##*/pranata-}"
        if [ -n "${FAKE_STATUS:-}" ]; then
            status="$FAKE_STATUS"
        else
            case " ${FAKE_PUBLISHED:-} " in
                *" $app:$version "*) status=200 ;;
                *) status=404 ;;
            esac
        fi
        ;;
    *) echo "curl shim: unexpected $url" >&2; exit 2 ;;
esac
[ -z "$write" ] || printf '%s' "$status"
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

# Refused access, at either request: a private or missing package.
private="is private or missing; this lookup is anonymous, so the package must be public"
for code in 401 403; do
    for request in FAKE_TOKEN_STATUS FAKE_STATUS; do
        if out="$(export "$request=$code"; FAKE_PUBLISHED="$all" run 2>"$work/err")"; then
            fail "$request=$code: exited 0 with '$out'"
        fi
        [ -z "$out" ] || fail "$request=$code: printed '$out'"
        grep -q "previous-release: ghcr.io/dodoarmando/pranata-api $private" "$work/err" ||
            fail "$request=$code: message: $(cat "$work/err")"
        if grep -q "skipping" "$work/err"; then fail "$request=$code: skipped a tag: $(cat "$work/err")"; fi
    done
done
echo "ok: 401 or 403, at the token or the manifest -> says the package is private or missing"

if out="$(FAKE_TOKEN_STATUS=403 PRANATA_RELEASE_REGISTRY=registry.example/acme run 2>"$work/err")"; then
    fail "other registry: exited 0 with '$out'"
fi
grep -q "registry.example/acme/pranata-api $private" "$work/err" || fail "other registry: message: $(cat "$work/err")"
echo "ok: the message names the configured registry"

# Only a 404 on the manifest skips a tag: any other token answer is an error.
for code in 404 500; do
    if out="$(FAKE_TOKEN_STATUS=$code FAKE_PUBLISHED="$all" run 2>"$work/err")"; then fail "token $code: exited 0 with '$out'"; fi
    grep -q "pull token for ghcr.io/dodoarmando/pranata-api: HTTP $code" "$work/err" || fail "token $code: message: $(cat "$work/err")"
    if grep -q "skipping" "$work/err"; then fail "token $code: skipped a tag: $(cat "$work/err")"; fi
done
if out="$(FAKE_TOKEN_BODY='{}' FAKE_PUBLISHED="$all" run 2>"$work/err")"; then fail "no token: exited 0 with '$out'"; fi
grep -q "no token in the answer" "$work/err" || fail "no token: message: $(cat "$work/err")"
echo "ok: a failed token request fails instead of falling back"

git -C "$work/repo" tag -d v0.1.0 v0.2.0 v0.3.0 v0.3.1-rc.1 >/dev/null
if out="$(FAKE_PUBLISHED="$all" run 2>"$work/err")"; then fail "no tags: exited 0 with '$out'"; fi
grep -q "no vX.Y.Z tag is reachable from HEAD~1" "$work/err" || fail "no tags: message: $(cat "$work/err")"
echo "ok: no reachable tag -> fails"

echo "previous-release.test: PASS"
