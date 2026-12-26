#!/usr/bin/env bash
# Runs the production images (api, web), Postgres and Caddy in one Podman pod
# with the VPS budget (2 CPUs, 2 GiB), for the end-to-end, Lighthouse and k6
# gates. Everything it creates is named pranata-e2e*; it touches nothing else.
#
#   infra/dev/stack.sh up [--no-init]    start (--no-init: no Village, one Admin, "siap")
#   infra/dev/stack.sh down [--no-init]  remove the pod and its media directory
#   infra/dev/stack.sh logs <dir> [--no-init]  write `podman ps -a --pod` (<pod>.ps.txt) and each
#                                        container's log (timestamps) into <dir>
#   infra/dev/stack.sh swap <version>    replace the running pod's api and web with a released
#                                        version's images (ghcr.io), on the same database
#
# Env: PRANATA_IMAGE_TAG (default local), PRANATA_E2E_PORT (default 8443;
# 8444 with --no-init), PRANATA_RESIDENT_DATA (default demo; off with --no-init,
# as on an Installation that holds no residents, D-65).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cmd="${1:-}"
variant="main"
# `logs` and `swap` take an argument first; the variant flag is then the third.
flag="${2:-}"
case "$cmd" in logs | swap) flag="${3:-}" ;; esac
[ "$flag" = "--no-init" ] && variant="noinit"

tag="${PRANATA_IMAGE_TAG:-local}"
if [ "$variant" = "noinit" ]; then
    pod="pranata-e2e-noinit"
    port="${PRANATA_E2E_NOINIT_PORT:-8444}"
    resident_data="${PRANATA_RESIDENT_DATA:-off}"
else
    pod="pranata-e2e"
    port="${PRANATA_E2E_PORT:-8443}"
    resident_data="${PRANATA_RESIDENT_DATA:-demo}"
fi
origin="https://localhost:$port"
out_dir="$root/target/e2e"
media_dir="$out_dir/media-$variant"
postgres_image="docker.io/library/postgres:19.0"
caddy_image="docker.io/library/caddy:2.11.9"
release_registry="ghcr.io/dodoarmando"
village_code="14.05.03.2002"
purge_token="e2e-purge-token"
db="postgres://%s:%s@127.0.0.1:5432/pranata"
# shellcheck disable=SC2059
owner_url="$(printf "$db" pranata_owner pranata_owner_dev)"
# shellcheck disable=SC2059
app_url="$(printf "$db" pranata_app pranata_app_dev)"

# Everything this script creates carries this label, and `down` removes only
# what carries it. A pod or container with our name prefix but without the
# label belongs to someone else: `up` refuses to touch it.
owner_label="pranata.e2e.owner=stack.sh"

# As on an Installation, the server never sees the owner role's URL; only the
# one-shot commands (migrate, village init, user create-admin) get it.
api_env=(
    -e "PRANATA_DATABASE_URL=$app_url"
    -e "PRANATA_PUBLIC_ORIGIN=$origin"
    -e "PRANATA_WEB_INTERNAL_URL=http://127.0.0.1:3000"
    -e "PRANATA_PURGE_TOKEN=$purge_token"
    -e "PRANATA_MEDIA_DIR=/media"
    -e "PRANATA_LISTEN=0.0.0.0:8080"
    -e "PRANATA_RESIDENT_DATA=$resident_data"
)

owned_pod() {
    podman pod ps --quiet --filter "name=^$pod\$" --filter "label=$owner_label"
}

# Refuse to start over resources that are not ours.
check_no_foreign() {
    local name foreign=()
    while read -r name; do
        [ -n "$name" ] || continue
        if [ -z "$(podman pod ps --quiet --filter "name=^$name\$" --filter "label=$owner_label")" ]; then
            foreign+=("pod $name")
        fi
    done < <(podman pod ps --format '{{.Name}}' --filter "name=^$pod\$")
    while read -r name; do
        [ -n "$name" ] || continue
        if [ -z "$(podman ps -a --quiet --filter "name=^$name\$" --filter "label=$owner_label")" ]; then
            foreign+=("container $name")
        fi
    done < <(podman ps -a --format '{{.Names}}' --filter "name=^$pod-")
    if [ ${#foreign[@]} -gt 0 ]; then
        echo "stack: refusing to start: ${foreign[*]} already exist with the prefix $pod" >&2
        echo "stack: but without the label $owner_label, so they are not ours." >&2
        echo "stack: remove or rename them yourself, then run this again." >&2
        exit 3
    fi
}

down() {
    local id
    id="$(owned_pod)"
    if [ -n "$id" ]; then
        podman pod rm -f "$id" >/dev/null 2>&1 || true
        echo "stack: $pod removed"
    fi
    # Files written by the api belong to a subordinate uid; remove them from
    # inside the user namespace.
    podman unshare rm -rf "$media_dir" >/dev/null 2>&1 || true
}

# One-shot CLI run inside the pod (shares the database on localhost).
api_cli() {
    podman run --rm --pod "$pod" --label "$owner_label" \
        -e "PRANATA_MIGRATION_DATABASE_URL=$owner_url" -e "PRANATA_PUBLIC_ORIGIN=$origin" \
        "localhost/pranata-api:$tag" "$@"
}

wait_for() {
    local what="$1" timeout="$2"
    shift 2
    for _ in $(seq 1 "$timeout"); do
        if "$@" >/dev/null 2>&1; then return 0; fi
        sleep 1
    done
    echo "stack: timed out waiting for $what" >&2
    return 1
}

# D-07 is only meaningful when the 2 CPU / 2 GiB budget is really enforced.
# A runner that silently ignores the limits must fail the gate, not pass it.
assert_limits_enforced() {
    local cgroup dir cpu mem pid
    cgroup="$(podman pod inspect "$pod" --format '{{.CgroupPath}}')"
    dir="/sys/fs/cgroup/$cgroup"
    if [ ! -r "$dir/cpu.max" ] || [ ! -r "$dir/memory.max" ]; then
        echo "stack: cannot read the pod cgroup limits at $dir; refusing to run an unbounded stack" >&2
        return 1
    fi
    cpu="$(cat "$dir/cpu.max")"
    mem="$(cat "$dir/memory.max")"
    if [ "$cpu" != "200000 100000" ] || [ "$mem" != "2147483648" ]; then
        echo "stack: limits not enforced: cpu.max='$cpu' (want '200000 100000'), memory.max='$mem' (want 2147483648)" >&2
        return 1
    fi
    # The containers must actually live inside that cgroup.
    pid="$(podman inspect "$pod-api" --format '{{.State.Pid}}')"
    if ! grep -q "$(basename "$cgroup")" "/proc/$pid/cgroup"; then
        echo "stack: the api container is not inside the limited pod cgroup" >&2
        return 1
    fi
    echo "stack: limits enforced (cpu.max='$cpu', memory.max=$mem)"
}

up() {
    check_no_foreign
    down >/dev/null
    mkdir -p "$out_dir"
    # Each pod owns its links, and the main one the record of its site seed: the
    # --no-init pod starts mid-run and must not delete what the main pod's specs
    # still need.
    if [ "$variant" = "main" ]; then
        rm -f "$out_dir/access-link.txt" "$out_dir/access-link-users.txt" "$out_dir/access-link-passkey.txt" \
            "$out_dir/access-link-village.txt" "$out_dir/access-link-website.txt" "$out_dir/access-link-website-2.txt" \
            "$out_dir/access-link-seed.txt" "$out_dir/site-seed.json"
    else
        rm -f "$out_dir/access-link-setup.txt"
    fi

    # The budget is D-07's: 2 CPUs and 2 GiB, and no restart policy. A crashed
    # container must fail the run visibly, so nothing restarts it here.
    podman pod create --name "$pod" --label "$owner_label" --cpus=2 --memory=2g \
        -p "127.0.0.1:$port:443" >/dev/null

    # The api runs as uid 65532 and must be able to write the media directory.
    # (A bind mount: podman re-chowns named volumes to each container's user.)
    mkdir -p "$media_dir"
    podman unshare chown 65532:65532 "$media_dir"

    podman run -d --pod "$pod" --label "$owner_label" --name "$pod-db" \
        -e POSTGRES_HOST_AUTH_METHOD=trust -e POSTGRES_DB=pranata \
        -v "$root/infra/dev/postgres-init.sql:/docker-entrypoint-initdb.d/00-init.sql:ro,z" \
        "$postgres_image" >/dev/null
    # The init scripts run on a temporary server first, so wait until the real
    # one answers over TCP and the roles exist.
    wait_for postgres 60 podman exec "$pod-db" \
        psql -h 127.0.0.1 -U pranata_owner -d pranata -tAc 'select 1'

    api_cli migrate >/dev/null
    if [ "$variant" = "main" ]; then
        api_cli village init --code "$village_code"
        api_cli user create-admin e2e --name "Admin E2E" >"$out_dir/access-link.txt"
        # A second Administrator for the Users spec, so that spec does not depend
        # on the profile spec having redeemed the first link.
        api_cli user create-admin akses --name "Admin Akses" >"$out_dir/access-link-users.txt"
        # A third one for the Passkey spec, for the same reason.
        api_cli user create-admin sandi --name "Admin Sandi" >"$out_dir/access-link-passkey.txt"
        # A fourth one for the Village spec, which every later R1-B task extends.
        api_cli user create-admin desa --name "Admin Desa" >"$out_dir/access-link-village.txt"
        # Two more for the website content specs (R1-C): the second keeps later
        # specs from adding sign-ins to the first one's burst.
        api_cli user create-admin situs --name "Admin Situs" >"$out_dir/access-link-website.txt"
        api_cli user create-admin situs2 --name "Admin Situs Dua" >"$out_dir/access-link-website-2.txt"
        # The seventh signs in once for the site seed (e2e/seed/run.ts), which
        # fills the pod with the public content the later specs assert.
        api_cli user create-admin isi --name "Admin Isi" >"$out_dir/access-link-seed.txt"
    else
        # The Setup Wizard spec signs in as this Administrator and creates the Village.
        api_cli user create-admin siap --name "Admin Siap" >"$out_dir/access-link-setup.txt"
    fi

    start_app "$tag"
    podman run -d --pod "$pod" --label "$owner_label" --name "$pod-caddy" \
        -v "$root/infra/dev/Caddyfile:/etc/caddy/Caddyfile:ro,z" \
        -v "$media_dir:/srv/media:ro,z" \
        "$caddy_image" >/dev/null

    wait_ready
    echo "stack: $pod ready at $origin"
}

# Start the api server and the web server from the images tagged $1. Further
# arguments go to the api container, before the image.
start_app() {
    local image_tag="$1"
    shift
    podman run -d --pod "$pod" --label "$owner_label" --name "$pod-api" "${api_env[@]}" "$@" \
        -v "$media_dir:/media:z" "localhost/pranata-api:$image_tag" serve >/dev/null
    podman run -d --pod "$pod" --label "$owner_label" --name "$pod-web" \
        -e "PRANATA_API_INTERNAL_URL=http://127.0.0.1:8080" \
        -e "PRANATA_PUBLIC_ORIGIN=$origin" \
        -e "PRANATA_PURGE_TOKEN=$purge_token" \
        "localhost/pranata-web:$image_tag" >/dev/null
}

wait_ready() {
    assert_limits_enforced
    wait_for "api health" 90 curl -fsk "$origin/api/healthz"
    if [ "$variant" = "main" ]; then
        wait_for "the public page" 60 curl -fsk "$origin/"
    else
        wait_for "the web server" 60 curl -sk -o /dev/null "$origin/"
    fi
}

# Roll the running pod back to a released version (D-50): its api and web
# replace this change's, on the database this change migrated and seeded.
# Postgres, Caddy and the media directory stay as they are, and so do the api's
# and the web's env values; the api also gains the owner role's URL (below).
swap() {
    local version="$1" name
    if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        echo "stack: swap wants a release version like 0.5.0, got '$version'" >&2
        exit 2
    fi
    if [ -z "$(owned_pod)" ]; then
        echo "stack: $pod is not running; run '$0 up' first" >&2
        exit 1
    fi
    for name in api web; do
        podman pull --quiet "$release_registry/pranata-$name:$version" >/dev/null
        podman tag "$release_registry/pranata-$name:$version" "localhost/pranata-$name:$version"
    done
    podman rm --force --time 10 "$pod-api" "$pod-web" >/dev/null
    # A release older than the split migrate step (R1-E) reads the whole
    # configuration in every command and still migrates inside `serve`, so its
    # commands and its server get the owner URL as well as the app one.
    local old_env=(-e "PRANATA_MIGRATION_DATABASE_URL=$owner_url")
    # Named and kept, so `logs` has its output when the migrate fails.
    local old
    old="$(podman ps -aq --filter "name=^$pod-migrate\$" --filter "label=$owner_label")"
    [ -z "$old" ] || podman rm --force "$old" >/dev/null
    podman run --pod "$pod" --label "$owner_label" --name "$pod-migrate" "${api_env[@]}" "${old_env[@]}" \
        "localhost/pranata-api:$version" migrate >/dev/null
    start_app "$version" "${old_env[@]}"
    wait_ready
    assert_runs_release "$version"
    echo "stack: $pod now runs $(curl -fsk "$origin/api/healthz" | jq -r .version) at $origin"
}

# Between two releases this change still reports N-1's version number (only
# the release pull request bumps it), so /api/healthz alone cannot tell N-1
# from N. Check that the api and web run N-1's images, and that those are not
# this change's.
assert_runs_release() {
    local version="$1" name want got own
    for name in api web; do
        want="localhost/pranata-$name:$version"
        got="$(podman inspect --format '{{.ImageName}}' "$pod-$name")"
        if [ "$got" != "$want" ]; then
            echo "stack: swap: $pod-$name runs $got, not $want" >&2
            return 1
        fi
        got="$(podman inspect --format '{{.Image}}' "$pod-$name")"
        if ! own="$(podman image inspect --format '{{.Id}}' "localhost/pranata-$name:$tag")" || [ -z "$own" ]; then
            echo "stack: swap: this change's localhost/pranata-$name:$tag is not in podman, so $pod-$name cannot be told apart from it" >&2
            return 1
        fi
        if [ "$got" = "$own" ]; then
            echo "stack: swap: $pod-$name runs image $got, which is this change's localhost/pranata-$name:$tag, not release $version's" >&2
            return 1
        fi
    done
}

# Keep what the pod's containers said, for a failed run. Called before `down`,
# which removes them. Writes nothing when the pod has no containers left.
logs() {
    local dir="$1" c names
    names="$(podman ps -a --format '{{.Names}}' --filter "label=$owner_label" --filter "name=^$pod-(db|migrate|api|web|caddy)\$")"
    if [ -z "$names" ]; then
        echo "stack: no containers of $pod to log"
        return 0
    fi
    mkdir -p "$dir"
    podman ps -a --pod >"$dir/$pod.ps.txt" 2>&1 || true
    while read -r c; do
        [ -n "$c" ] || continue
        podman logs --timestamps "$c" >"$dir/$c.log" 2>&1 || true
    done <<<"$names"
    echo "stack: logs of $pod written to $dir"
}

# Sourced (tools/ci/stack-swap.test.sh), the functions are defined and no
# command runs.
[ "${BASH_SOURCE[0]}" = "$0" ] || return 0

case "$cmd" in
    up)
        trap 'status=$?; if [ $status -ne 0 ] && [ $status -ne 3 ]; then
            for c in db api web caddy; do echo "--- $pod-$c" >&2; podman logs --tail 30 "$pod-$c" >&2 || true; done
            logs "$out_dir/logs"
            down; fi' EXIT
        up
        ;;
    down) down ;;
    swap)
        [ -n "${2:-}" ] || { echo "usage: $0 swap <version> [--no-init]" >&2; exit 2; }
        swap "$2"
        ;;
    logs)
        [ -n "${2:-}" ] || { echo "usage: $0 logs <dir> [--no-init]" >&2; exit 2; }
        logs "$2"
        ;;
    *)
        echo "usage: $0 up|down [--no-init] | logs <dir> [--no-init] | swap <version> [--no-init]" >&2
        exit 2
        ;;
esac
