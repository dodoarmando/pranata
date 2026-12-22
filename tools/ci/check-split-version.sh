#!/usr/bin/env bash
# Fails when the release that pranata_split_migrate_since names was cut
# without the split migrate step. The role renders api.env and the migrate
# unit in the split form for that release and later; if release v<split> was
# cut from code that still migrates inside `serve` (no MigrationConfig), a
# deploy of it, or a rollback to it, starts an api with no owner URL and a
# migrate unit it cannot run. While the tag does not exist yet, it checks this
# tree instead when apps/api/Cargo.toml already has that version (the release
# pull request), so the release about to be cut cannot lack the step; with any
# other version it passes.
#
#   tools/ci/check-split-version.sh
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

defaults="infra/roles/pranata/defaults/main.yml"
split="$(sed -n 's/^pranata_split_migrate_since: "\(.*\)"$/\1/p' "$defaults")"
if [[ ! "$split" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "check-split-version: no pranata_split_migrate_since: \"X.Y.Z\" in $defaults" >&2
    exit 1
fi

config_path="apps/api/src/config.rs"

# A file that moved says nothing about the split, so it gets its own message.
missing_config() {
    echo "check-split-version: $config_path does not exist $1; this check looks for MigrationConfig there. If the file moved or was renamed, update the path in tools/ci/check-split-version.sh." >&2
    exit 1
}

tag="v$split"
if ! git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null; then
    version="$(sed -n '/^\[package\]/,/^\[dependencies/s/^version = "\(.*\)"$/\1/p' apps/api/Cargo.toml)"
    if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        echo "check-split-version: no version in apps/api/Cargo.toml" >&2
        exit 1
    fi
    if [ "$version" = "$split" ]; then
        [ -f "$config_path" ] || missing_config "in this tree"
        if ! grep -q 'MigrationConfig' "$config_path"; then
            echo "check-split-version: the release about to be cut ($tag) lacks MigrationConfig in $config_path, yet $defaults sets pranata_split_migrate_since: \"$split\". Land the split migrate step first, or move the gate (docs/release.md, \"Version gates\")." >&2
            exit 1
        fi
    fi
    echo "check-split-version: $tag is not cut yet; pranata_split_migrate_since $split holds"
    exit 0
fi

if ! git cat-file -e "$tag:$config_path" 2>/dev/null; then
    missing_config "at $tag"
fi
config="$(git show "$tag:$config_path")"
if grep -q 'MigrationConfig' <<<"$config"; then
    echo "check-split-version: $tag has the split migrate step; pranata_split_migrate_since $split holds"
    exit 0
fi

cat >&2 <<MSG
check-split-version: release $tag was cut without the split migrate step
($config_path at $tag has no MigrationConfig), yet $defaults sets
pranata_split_migrate_since: "$split". The role would render the split
api.env and migrate unit for $tag, which still migrates inside serve: a
deploy of $tag, or a rollback to it, would start it without the owner URL.
Set pranata_split_migrate_since to the first release that has
MigrationConfig, and never cut a release that separates a version-gated
template change from the code it gates (docs/release.md, "Version gates").
MSG
exit 1
