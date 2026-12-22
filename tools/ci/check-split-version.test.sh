#!/usr/bin/env bash
# Offline test of check-split-version.sh against a scratch repository that
# holds only the two files it reads.
#
#   tools/ci/check-split-version.test.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
repo="$work/repo"
mkdir -p "$repo/infra/roles/pranata/defaults" "$repo/apps/api/src"
git -C "$repo" init -q

commit() { git -C "$repo" add -A && git -C "$repo" -c user.name=t -c user.email=t@t commit -q -m "$1"; }
run() { (cd "$repo" && "$root/tools/ci/check-split-version.sh"); }
fail() { echo "FAIL: $*" >&2; exit 1; }

printf 'pranata_split_migrate_since: "0.6.0"\n' >"$repo/infra/roles/pranata/defaults/main.yml"
printf 'pub struct Config;\n' >"$repo/apps/api/src/config.rs"
commit "before the split"
git -C "$repo" tag v0.5.0

out="$(run 2>&1)" || fail "tag not cut: exited non-zero: $out"
grep -q "v0.6.0 is not cut yet" <<<"$out" || fail "tag not cut: message: $out"
echo "ok: the gate's release is not cut yet -> passes"

# A release cut before the split landed: the hazard.
git -C "$repo" -c user.name=t -c user.email=t@t commit -q --allow-empty -m unrelated
git -C "$repo" tag v0.6.0
if out="$(run 2>&1)"; then fail "release without the split: exited 0: $out"; fi
grep -q "release v0.6.0 was cut without the split migrate step" <<<"$out" || fail "hazard: message: $out"
grep -q "rollback to it" <<<"$out" || fail "hazard: the message does not explain the rollback hazard: $out"
echo "ok: the gate's release lacks MigrationConfig -> fails, explaining the hazard"

# The split lands after v0.6.0 and the gate moves to the next release.
printf 'pub struct Config;\npub struct MigrationConfig;\n' >"$repo/apps/api/src/config.rs"
printf 'pranata_split_migrate_since: "0.7.0"\n' >"$repo/infra/roles/pranata/defaults/main.yml"
commit "split migrate"
git -C "$repo" tag v0.7.0
out="$(run 2>&1)" || fail "release with the split: exited non-zero: $out"
grep -q "v0.7.0 has the split migrate step" <<<"$out" || fail "release with the split: message: $out"
echo "ok: the gate's release has MigrationConfig -> passes"

# The file moved or was renamed: that is not "cut without the split".
printf 'pranata_split_migrate_since: "0.8.0"\n' >"$repo/infra/roles/pranata/defaults/main.yml"
git -C "$repo" mv apps/api/src/config.rs apps/api/src/settings.rs
commit "move the config"
git -C "$repo" tag v0.8.0
if out="$(run 2>&1)"; then fail "file missing at the tag: exited 0: $out"; fi
grep -q "apps/api/src/config.rs does not exist at v0.8.0" <<<"$out" || fail "file missing at the tag: message: $out"
grep -q "looks for MigrationConfig there" <<<"$out" || fail "file missing at the tag: no hint: $out"
grep -q "update the path in tools/ci/check-split-version.sh" <<<"$out" || fail "file missing at the tag: no fix: $out"
if grep -q "was cut without the split" <<<"$out"; then fail "file missing at the tag: claims the split is missing: $out"; fi
echo "ok: config.rs does not exist at the tag -> fails, saying the path needs updating"
git -C "$repo" mv apps/api/src/settings.rs apps/api/src/config.rs

printf 'pranata_split_migrate_since: 0.7.0\n' >"$repo/infra/roles/pranata/defaults/main.yml"
if out="$(run 2>&1)"; then fail "unreadable gate: exited 0: $out"; fi
grep -q 'no pranata_split_migrate_since: "X.Y.Z"' <<<"$out" || fail "unreadable gate: message: $out"
echo "ok: an unreadable gate -> fails"

echo "check-split-version.test: PASS"
